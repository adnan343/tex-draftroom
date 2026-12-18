use std::fs;

use draftroom::builder::Engine;
use draftroom::pdf::PdfDocument;
use draftroom::starter::write_starter_project;
use draftroom::workspace::{TexOptions, Workspace, toolchain};

#[test]
fn opens_standalone_document_before_included_files_or_nested_examples() {
    let dir = tempfile::Builder::new()
        .prefix("Draftroom Roots ")
        .tempdir()
        .unwrap();
    let doc = "\\documentclass{article}\n\\begin{document}\nStandalone document\n\\end{document}\n";
    fs::create_dir_all(dir.path().join("examples")).unwrap();
    fs::write(dir.path().join("examples").join("main.tex"), doc).unwrap();
    fs::write(dir.path().join("lecture.tex"), doc).unwrap();
    fs::write(
        dir.path().join("main.tex"),
        format!(
            "% \\begin{{document}}\n\\verb|\\begin{{document}}|\n\\begin{{verbatim}}\n{doc}\\end{{verbatim}}\n"
        ),
    )
    .unwrap();
    fs::write(dir.path().join(".latexmkrc"), "$pdf_mode = 5;\n").unwrap();

    let ws = Workspace::open(dir.path(), TexOptions::default()).unwrap();
    let desc = ws.describe().unwrap();
    assert_eq!(desc.main.as_deref(), Some("lecture.tex"));
    assert_eq!(desc.default_engine, Engine::Project);
}

#[test]
fn build_synctex_diagnostics_pdf_render_and_last_successful_pdf_with_spaces() {
    let tools = toolchain(&TexOptions::default());
    if !tools.can_build() {
        eprintln!("Skipping TeX build test: no system TeX toolchain found.");
        return;
    }

    let tmp = tempfile::Builder::new()
        .prefix("Draftroom Test ")
        .tempdir()
        .unwrap();
    let folder = tmp.path().join("Field Notes");
    write_starter_project(&folder).unwrap();

    let mut ws = Workspace::open(&folder, TexOptions::default()).unwrap();
    let desc = ws.describe().unwrap();
    assert_eq!(desc.main.as_deref(), Some("main.tex"));
    assert_eq!(desc.default_engine, Engine::Pdf);
    assert!(desc.files.iter().any(|f| f.path == "sections/observations.tex"));
    assert!(
        ws.save("../not-a-project.tex", "outside", None)
            .unwrap_err()
            .contains("outside the project")
    );

    // 1. Cold build
    let result = ws.build("main.tex", Engine::Pdf).unwrap();
    assert!(result.ok, "Cold build failed:\n{}", result.log);
    assert!(result.sync);
    let pdf_bytes = result.pdf.unwrap();
    assert_eq!(&pdf_bytes[..5], b"%PDF-");

    // Verify pure-Rust hayro PDF rendering!
    let doc = PdfDocument::from_bytes(pdf_bytes).unwrap();
    assert_eq!(doc.num_pages(), 2);
    let page1 = doc.render_page(0, 1.5).unwrap();
    assert!(page1.width > 100 && page1.height > 100);
    assert_eq!(page1.rgba.len(), page1.width * page1.height * 4);
    // Verify non-blank pixels exist (text actually rendered!)
    assert!(
        page1.rgba.chunks_exact(4).any(|px| px[0] < 200 || px[1] < 200 || px[2] < 200),
        "Rendered PDF page 1 should contain non-white text pixels"
    );

    // Verify pure-Rust in-memory SyncTeX forward & inverse!
    let source = "sections/observations.tex";
    let pos = ws.forward(source, 4, 7).unwrap();
    assert_eq!(pos.page, 2);
    let inv = ws.inverse(pos.page, pos.x, pos.y - 1.0).unwrap();
    assert_eq!(inv.file, source);
    assert!((4..=5).contains(&inv.line), "Expected line 4..=5, got {}", inv.line);

    // 2. No-op cached build (must be instant!)
    let cached = ws.build("main.tex", Engine::Pdf).unwrap();
    assert!(cached.ok);
    assert!(cached.cached);
    assert!(cached.seconds < 0.05, "Cached no-op build took {}s", cached.seconds);

    // 3. Incremental edit using precompiled preamble .fmt!
    let original_obs = ws.read(source).unwrap();
    let edited_obs = format!("{original_obs}\n% fast incremental edit\n");
    ws.save(source, &edited_obs, Some(&original_obs)).unwrap();
    let incr = ws.build("main.tex", Engine::Pdf).unwrap();
    assert!(incr.ok, "Incremental build failed:\n{}", incr.log);
    assert!(incr.sync);
    assert!(!incr.cached);
    // SyncTeX still works accurately after .fmt incremental build!
    let pos2 = ws.forward(source, 4, 7).unwrap();
    assert_eq!(pos2.page, 2);
    let inv2 = ws.inverse(pos2.page, pos2.x, pos2.y - 1.0).unwrap();
    assert_eq!(inv2.file, source);
    assert!((4..=5).contains(&inv2.line));

    // 4. Failed build preserves last successful PDF & SyncTeX snapshot
    let preview_path = ws.snapshot.as_ref().unwrap().pdf.clone();
    let before = fs::read(&preview_path).unwrap();
    let broken = edited_obs.replace("The table", "\\unknownDraftroomCommand The table");
    ws.save(source, &broken, Some(&edited_obs)).unwrap();
    let failed = ws.build("main.tex", Engine::Pdf).unwrap();
    assert!(!failed.ok, "Expected build failure");
    assert!(
        failed.issues.iter().any(|i| i.file == source && i.line == 4),
        "Expected diagnostic at {source}:4, got {:?}\nlog:\n{}",
        failed.issues,
        failed.log
    );
    assert_eq!(fs::read(&preview_path).unwrap(), before);
    assert_eq!(ws.forward(source, 4, 7).unwrap().page, 2);
}
