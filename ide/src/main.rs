#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use draftroom::app::DraftroomApp;
use draftroom::builder::Engine;
use draftroom::git::ProjectGit;
use draftroom::outline::extract_outline;
use draftroom::pdf::PdfDocument;
use draftroom::starter::{ensure_example_project, write_starter_project};
use draftroom::theme::{Appearance, load_appearance, save_appearance};
use draftroom::workspace::{TexOptions, ToolchainSource, Workspace, toolchain};

const ICON_PNG: &[u8] = include_bytes!("../assets/tex-draftroom.png");

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    if let Some(flag) = args.get(1).map(|s| s.as_str()) {
        match flag {
            "--version" | "-V" => {
                println!(
                    "tex-draftroom {} ({}/{})",
                    draftroom::version(),
                    env::consts::OS,
                    env::consts::ARCH
                );
                return ExitCode::SUCCESS;
            }
            "--bench" => {
                let repo = args
                    .get(2)
                    .map(PathBuf::from)
                    .unwrap_or_else(|| env::current_dir().unwrap());
                return run_bench(&repo);
            }
            "--verify-bundled-tex" => {
                let Some(dir) = args.get(2) else {
                    eprintln!("Usage: tex-draftroom --verify-bundled-tex <texlive-dir>");
                    return ExitCode::FAILURE;
                };
                return verify_bundled_tex(Path::new(dir));
            }
            "--smoke-test" => {
                let evidence = args.get(2).map(PathBuf::from);
                return run_smoke_test(evidence.as_deref());
            }
            _ => {}
        }
    }

    let bundle_dir = detect_bundled_tex();
    let icon = load_window_icon();
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title("TeX Draftroom")
        .with_inner_size([1440.0, 960.0])
        .with_min_inner_size([760.0, 550.0]);
    if let Some(icon_data) = icon {
        viewport = viewport.with_icon(icon_data);
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    match eframe::run_native(
        "TeX Draftroom",
        native_options,
        Box::new(move |cc| Ok(Box::new(DraftroomApp::new(cc, bundle_dir)))),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("TeX Draftroom failed to start: {e}");
            ExitCode::FAILURE
        }
    }
}

fn detect_bundled_tex() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    let exe_dir = exe.parent()?;
    // Linux/Windows layout: <app>/resources/texlive
    let direct = exe_dir.join("resources").join("texlive");
    if direct.is_dir() {
        return Some(direct);
    }
    // macOS .app bundle layout: Contents/MacOS/tex-draftroom -> Contents/Resources/texlive
    let mac = exe_dir.parent()?.join("Resources").join("texlive");
    if mac.is_dir() {
        return Some(mac);
    }
    None
}

fn load_window_icon() -> Option<eframe::egui::IconData> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(ICON_PNG));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let bytes = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => bytes.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity(bytes.len() / 3 * 4);
            for rgb in bytes.chunks_exact(3) {
                out.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
            out
        }
        _ => return None,
    };
    Some(eframe::egui::IconData {
        rgba,
        width: info.width,
        height: info.height,
    })
}

fn run_bench(git_repo: &Path) -> ExitCode {
    let tmp = tempfile::Builder::new()
        .prefix("draftroom-rust-bench-")
        .tempdir()
        .expect("tempdir");
    let proj = tmp.path().join("Field Notes");
    write_starter_project(&proj).expect("write starter");

    // 1. Workspace open + refresh
    let t0 = Instant::now();
    let mut ws = Workspace::open(&proj, TexOptions::default()).expect("open");
    let open_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let t0 = Instant::now();
    for _ in 0..50 {
        ws.refresh().expect("refresh");
    }
    let refresh_ms = t0.elapsed().as_secs_f64() * 1000.0 / 50.0;

    // 2. Cold build
    let t0 = Instant::now();
    let b1 = ws.build("main.tex", Engine::Pdf).expect("cold build");
    let cold_build_ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert!(b1.ok, "Cold build failed: {}", b1.log);
    let pdf_bytes = b1.pdf.unwrap();

    // 3. Pure-Rust PDF render (page 1 @ 1.5x)
    let t0 = Instant::now();
    let doc = PdfDocument::from_bytes(pdf_bytes.clone()).expect("parse pdf");
    let rendered = doc.render_page(0, 1.5).expect("render page 1");
    let pdf_render_ms = t0.elapsed().as_secs_f64() * 1000.0;

    // 4. Incremental build (using precompiled .fmt!)
    let obs = ws.read("sections/observations.tex").expect("read obs");
    ws.save(
        "sections/observations.tex",
        &format!("{obs}\n% benchmark edit\n"),
        Some(&obs),
    )
    .expect("save obs");
    let t0 = Instant::now();
    let b2 = ws.build("main.tex", Engine::Pdf).expect("incr build");
    let incr_build_ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert!(b2.ok, "Incremental build failed: {}", b2.log);

    // 5. No-op cached build
    let t0 = Instant::now();
    let b3 = ws.build("main.tex", Engine::Pdf).expect("noop build");
    let noop_build_ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert!(b3.ok && b3.cached);

    // 6. Pure-Rust in-memory SyncTeX forward & inverse (1000 iters!)
    let t0 = Instant::now();
    let mut pos = None;
    for _ in 0..1000 {
        pos = Some(ws.forward("sections/observations.tex", 4, 7).expect("fwd"));
    }
    let fwd_ms = t0.elapsed().as_secs_f64() * 1000.0 / 1000.0;
    let pos = pos.unwrap();

    let t0 = Instant::now();
    let mut inv = None;
    for _ in 0..1000 {
        inv = Some(ws.inverse(pos.page, pos.x, pos.y - 1.0).expect("inv"));
    }
    let inv_ms = t0.elapsed().as_secs_f64() * 1000.0 / 1000.0;
    let inv = inv.unwrap();

    // 7. Git status (in-process libgit2, 20 iters)
    let git = ProjectGit::new(git_repo);
    let t0 = Instant::now();
    for _ in 0..20 {
        let _ = git.status().expect("git status");
    }
    let git_status_ms = t0.elapsed().as_secs_f64() * 1000.0 / 20.0;

    // 8. Outline extraction on 5000-line doc (1000 iters)
    let mut big_doc = String::new();
    for i in 0..500 {
        big_doc.push_str(&format!(
            "\\section{{Section {i}}}\nLorem ipsum dolor sit amet, consectetur adipiscing elit.\n\\subsection{{Sub {i}}}\nMore text with $x^2 + y^2 = z^2$ and \\cite{{ref{i}}}.\n"
        ));
        for _ in 0..6 {
            big_doc.push_str("Body paragraph line with some LaTeX \\textbf{bold} and \\emph{italic} text.\n");
        }
    }
    let t0 = Instant::now();
    let mut outline_count = 0;
    for _ in 0..1000 {
        outline_count = extract_outline(&big_doc).len();
    }
    let outline_ms = t0.elapsed().as_secs_f64() * 1000.0 / 1000.0;

    // 9. Diagnostics parsing (1000 iters)
    let empty_alias = HashMap::new();
    let t0 = Instant::now();
    for _ in 0..1000 {
        let _ = ws.diagnostics(&b1.log, &proj, &empty_alias);
    }
    let diag_ms = t0.elapsed().as_secs_f64() * 1000.0 / 1000.0;

    let report = format!(
        "{{\n  \"coldBuildMs\": {},\n  \"diagnosticsMs\": {},\n  \"fwdResult\": {{\n    \"page\": {},\n    \"x\": {},\n    \"y\": {}\n  }},\n  \"gitStatusMs\": {},\n  \"incrBuildMs\": {},\n  \"incrUsedFmt\": {},\n  \"invResult\": {{\n    \"column\": {},\n    \"file\": {},\n    \"line\": {}\n  }},\n  \"noopBuildMs\": {},\n  \"openMs\": {},\n  \"outline5kLinesMs\": {},\n  \"outlineCount\": {},\n  \"pdfBytes\": {},\n  \"pdfRenderPage1Ms\": {},\n  \"pdfRenderPixels\": [\n    {},\n    {}\n  ],\n  \"refreshMs\": {},\n  \"synctexForwardMs\": {},\n  \"synctexInverseMs\": {}\n}}",
        (cold_build_ms * 10.0).round() / 10.0,
        (diag_ms * 10000.0).round() / 10000.0,
        pos.page,
        pos.x,
        pos.y,
        (git_status_ms * 1000.0).round() / 1000.0,
        (incr_build_ms * 10.0).round() / 10.0,
        b2.used_precompiled_fmt,
        inv.column,
        json_str(&inv.file),
        inv.line,
        (noop_build_ms * 1000.0).round() / 1000.0,
        (open_ms * 1000.0).round() / 1000.0,
        (outline_ms * 10000.0).round() / 10000.0,
        outline_count,
        pdf_bytes.len(),
        (pdf_render_ms * 100.0).round() / 100.0,
        rendered.width,
        rendered.height,
        (refresh_ms * 1000.0).round() / 1000.0,
        (fwd_ms * 10000.0).round() / 10000.0,
        (inv_ms * 10000.0).round() / 10000.0,
    );
    println!("{report}");
    ExitCode::SUCCESS
}

fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Pure-Rust replacement for `test/verify-bundled-tex.mjs` — verifies offline bundled
/// pdfLaTeX, BibTeX, Biber, XeLaTeX, LuaLaTeX, SyncTeX, and pure-Rust PDF rendering
/// without any system TeX on PATH.
fn verify_bundled_tex(bundle: &Path) -> ExitCode {
    let bundle = match draftroom::workspace::canonical_path(bundle) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Invalid texlive directory {}: {e}", bundle.display());
            return ExitCode::FAILURE;
        }
    };
    let home = tempfile::Builder::new()
        .prefix("Draftroom offline ")
        .tempdir()
        .expect("tempdir");
    // Strip system TeX from PATH to guarantee bundled TeX is used
    unsafe {
        let sys_path = if cfg!(windows) {
            format!(
                "{}\\System32",
                env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())
            )
        } else {
            "/usr/bin:/bin".into()
        };
        env::set_var("PATH", sys_path);
        env::set_var("HOME", home.path());
        env::set_var("USERPROFILE", home.path());
        env::set_var("XDG_DATA_HOME", home.path().join("data"));
        env::set_var("LOCALAPPDATA", home.path().join("local"));
    }

    let options = TexOptions {
        bundle: Some(bundle),
        cache: Some(home.path().join("TeX cache")),
        managed: None,
    };
    let tools = toolchain(&options);
    if tools.source != Some(ToolchainSource::Bundled) {
        eprintln!("Expected bundled TeX toolchain, got {:?}", tools.source);
        return ExitCode::FAILURE;
    }

    let proj = home.path().join("Field Notes");
    write_starter_project(&proj).expect("write starter");
    let mut ws = Workspace::open(&proj, options).expect("open workspace");

    let article = ws.build("main.tex", Engine::Pdf).expect("article build");
    if !article.ok || !article.log.contains("rule 'bibtex'") || !article.sync {
        eprintln!("Article build failed:\n{}", article.log);
        return ExitCode::FAILURE;
    }
    let pdf = article.pdf.unwrap();
    assert_eq!(&pdf[..5], b"%PDF-");
    let doc = PdfDocument::from_bytes(pdf).expect("parse article pdf");
    assert_eq!(doc.num_pages(), 2);
    let _ = doc.render_page(0, 1.0).expect("render article page 1");
    assert_eq!(ws.forward("sections/observations.tex", 4, 7).unwrap().page, 2);

    fs::write(
        proj.join("bibliography.tex"),
        "\\documentclass{article}\n\\usepackage[backend=biber]{biblatex}\n\\addbibresource{references.bib}\n\\begin{document}\n\\cite{oke1982}\n\\printbibliography\n\\end{document}\n",
    )
    .unwrap();
    let bib = ws.build("bibliography.tex", Engine::Pdf).expect("biber build");
    if !bib.ok || !bib.log.contains("rule 'biber'") {
        eprintln!("Biber build failed:\n{}", bib.log);
        return ExitCode::FAILURE;
    }

    fs::write(
        proj.join("slides.tex"),
        "\\documentclass{beamer}\n\\usepackage{fontspec,marvosym,pgfplots}\n\\pgfplotsset{compat=1.18}\n\\begin{document}\n\\begin{frame}{A portable build}\nSymbols: \\Smiley\n\\begin{tikzpicture}\n\\begin{axis}\n\\addplot coordinates {(0,0) (1,1)};\n\\end{axis}\n\\end{tikzpicture}\n\\end{frame}\n\\end{document}\n",
    )
    .unwrap();
    for eng in [Engine::Xe, Engine::Lua] {
        let slides = ws.build("slides.tex", eng).expect("slides build");
        if !slides.ok || !slides.sync {
            eprintln!("Slides {:?} build failed:\n{}", eng, slides.log);
            return ExitCode::FAILURE;
        }
        let spdf = slides.pdf.unwrap();
        assert_eq!(&spdf[..5], b"%PDF-");
    }

    println!(
        "Bundled pdfLaTeX, BibTeX, Biber, XeLaTeX, LuaLaTeX, SyncTeX and native PDF rendering passed without a system TeX installation."
    );
    ExitCode::SUCCESS
}

/// Headless first-launch smoke verification used by CI & Linux container checks.
fn run_smoke_test(evidence_dir: Option<&Path>) -> ExitCode {
    let t0 = Instant::now();
    let tmp = tempfile::Builder::new()
        .prefix("draftroom-smoke-")
        .tempdir()
        .expect("tempdir");
    let user_data = tmp.path().join("profile");
    fs::create_dir_all(&user_data).unwrap();

    // Verify theme persistence
    save_appearance(&user_data, Appearance::Dark).unwrap();
    assert_eq!(load_appearance(&user_data), Appearance::Dark);
    save_appearance(&user_data, Appearance::Light).unwrap();
    assert_eq!(load_appearance(&user_data), Appearance::Light);
    save_appearance(&user_data, Appearance::System).unwrap();

    let bundle = detect_bundled_tex();
    let options = TexOptions {
        bundle: bundle.clone(),
        cache: Some(user_data.join("texlive").join(draftroom::version())),
        managed: Some(user_data.join("managed-texlive").join("2026").join("texlive")),
    };
    let tools = toolchain(&options);
    let proj = ensure_example_project(&user_data).expect("starter project");
    let mut ws = Workspace::open(&proj, options).expect("open");
    let build = ws.build("main.tex", Engine::Pdf).expect("build");
    if !build.ok || !build.sync {
        eprintln!("Smoke test build failed:\n{}", build.log);
        return ExitCode::FAILURE;
    }
    let pdf = build.pdf.unwrap();
    let doc = PdfDocument::from_bytes(pdf.clone()).expect("parse pdf");
    let cache = doc.new_render_cache();
    let p1 = doc
        .render_page_with_cache(0, 1.5, &cache)
        .expect("render page 1");
    let p2 = doc
        .render_page_with_cache(1, 1.5, &cache)
        .expect("render page 2");
    assert!(p1.width > 100 && p2.width > 100);

    let fwd = ws.forward("sections/observations.tex", 4, 7).expect("forward");
    let inv = ws.inverse(fwd.page, fwd.x, fwd.y - 1.0).expect("inverse");
    assert_eq!(fwd.page, 2);
    assert_eq!(inv.file, "sections/observations.tex");

    let source_json = tools
        .source
        .map(|s| json_str(s.as_str()))
        .unwrap_or_else(|| "null".into());
    let elapsed = (t0.elapsed().as_secs_f64() * 1000.0).round();
    let result_compact = format!(
        "{{\"architecture\":{},\"elapsedMs\":{elapsed},\"firstLaunch\":true,\"platform\":{},\"previewPages\":{},\"source\":{source_json},\"syncTeX\":true,\"version\":{}}}",
        json_str(env::consts::ARCH),
        json_str(env::consts::OS),
        doc.num_pages(),
        json_str(draftroom::version()),
    );
    if let Some(dir) = evidence_dir {
        let result_pretty = format!(
            "{{\n  \"architecture\": {},\n  \"elapsedMs\": {elapsed},\n  \"firstLaunch\": true,\n  \"platform\": {},\n  \"previewPages\": {},\n  \"source\": {source_json},\n  \"syncTeX\": true,\n  \"version\": {}\n}}\n",
            json_str(env::consts::ARCH),
            json_str(env::consts::OS),
            doc.num_pages(),
            json_str(draftroom::version()),
        );
        let _ = fs::create_dir_all(dir);
        let _ = fs::write(dir.join("Field Notes.pdf"), &pdf);
        let _ = fs::write(dir.join("result.json"), result_pretty);
    }
    println!("PASS: {result_compact}");
    ExitCode::SUCCESS
}
