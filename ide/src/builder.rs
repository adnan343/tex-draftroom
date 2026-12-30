use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

use rustc_hash::{FxHashMap, FxHashSet};

use crate::synctex::SyncTexIndex;
use crate::workspace::{Diagnostic, Snapshot, Toolchain, Workspace, hide_window, is_tex_source};

static PREVIEW_SEQ: AtomicU64 = AtomicU64::new(1);
const WARM_MARKER: &[u8] = b"DRAFTROOM_WARM";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Engine {
    Pdf,
    Xe,
    Lua,
    Project,
}

impl Engine {
    pub fn label(self) -> &'static str {
        match self {
            Engine::Pdf => "pdfLaTeX",
            Engine::Xe => "XeLaTeX",
            Engine::Lua => "LuaLaTeX",
            Engine::Project => "Project latexmk defaults",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Engine::Pdf => "pdf",
            Engine::Xe => "xe",
            Engine::Lua => "lua",
            Engine::Project => "project",
        }
    }

    pub fn latexmk_flag(self) -> Option<&'static str> {
        match self {
            Engine::Pdf => Some("-pdf"),
            Engine::Xe => Some("-xelatex"),
            Engine::Lua => Some("-lualatex"),
            Engine::Project => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BuildResult {
    pub ok: bool,
    pub pdf: Option<Vec<u8>>,
    pub log: String,
    pub issues: Vec<Diagnostic>,
    pub seconds: f64,
    pub sync: bool,
    pub cached: bool,
    pub used_precompiled_fmt: bool,
}

#[derive(Debug, Clone)]
struct FileStamp {
    len: u64,
    mtime: Option<SystemTime>,
    hash: [u8; 32],
}

#[derive(Debug, Clone)]
struct CachedBuild {
    root: PathBuf,
    engine: Engine,
    cached_at: SystemTime,
    inputs: Vec<(PathBuf, FileStamp)>,
    last_log: String,
}

#[derive(Debug, Clone)]
struct PrecompiledFmt {
    preamble_hash: [u8; 32],
    fmt_name: String,
    fmt_file: PathBuf,
}

struct PendingFmt {
    root: PathBuf,
    handle: JoinHandle<Option<PrecompiledFmt>>,
}

/// Direct kpathsea directory hints learned from `.fls` so subsequent `pdflatex` passes
/// can bypass loading System TeX Live's 4.5 MB `texmf-dist/ls-R` while falling back
/// transparently to full `kpathsea` if a newly added font or package isn't listed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct FastKpseEnv {
    tex_dirs: Vec<String>,
    tfm_dirs: Vec<String>,
    vf_dirs: Vec<String>,
    t1_dirs: Vec<String>,
    enc_dirs: Vec<String>,
    has_pdf_fonts: bool,
}

impl FastKpseEnv {
    fn merge_from_fls(&mut self, fls_text: &str) {
        let mut tex: FxHashSet<String> = self.tex_dirs.iter().cloned().collect();
        let mut tfm: FxHashSet<String> = self.tfm_dirs.iter().cloned().collect();
        let mut vf: FxHashSet<String> = self.vf_dirs.iter().cloned().collect();
        let mut t1: FxHashSet<String> = self.t1_dirs.iter().cloned().collect();
        let mut enc: FxHashSet<String> = self.enc_dirs.iter().cloned().collect();

        for line in fls_text.lines() {
            let Some(raw) = line.strip_prefix("INPUT ") else {
                continue;
            };
            let p = Path::new(raw.trim());
            if !p.is_absolute() {
                continue;
            }
            let Some(parent) = p.parent().and_then(|d| d.to_str()) else {
                continue;
            };
            let Some(ext) = p.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if ext.eq_ignore_ascii_case("tfm") {
                tfm.insert(parent.to_string());
            } else if ext.eq_ignore_ascii_case("vf") {
                vf.insert(parent.to_string());
            } else if ext.eq_ignore_ascii_case("pfb") || ext.eq_ignore_ascii_case("pfa") {
                t1.insert(parent.to_string());
                self.has_pdf_fonts = true;
            } else if ext.eq_ignore_ascii_case("enc") {
                enc.insert(parent.to_string());
            } else if matches!(
                ext.to_ascii_lowercase().as_str(),
                "tex" | "sty" | "cls" | "fd" | "def" | "cfg" | "clo" | "ldf" | "mkii" | "bbx" | "cbx" | "lbx" | "dbx"
            ) {
                tex.insert(parent.to_string());
            }
        }

        self.tex_dirs = tex.into_iter().collect();
        self.tfm_dirs = tfm.into_iter().collect();
        self.vf_dirs = vf.into_iter().collect();
        self.t1_dirs = t1.into_iter().collect();
        self.enc_dirs = enc.into_iter().collect();
        self.tex_dirs.sort();
        self.tfm_dirs.sort();
        self.vf_dirs.sort();
        self.t1_dirs.sort();
        self.enc_dirs.sort();
    }

    fn usable_for_draft(&self) -> bool {
        !self.tfm_dirs.is_empty()
    }

    fn usable_for_pdf(&self) -> bool {
        !self.tfm_dirs.is_empty() && self.has_pdf_fonts
    }
}

/// Pre-warmed standby `pdflatex` process that has already started, initialized `kpathsea`,
/// and loaded the precompiled preamble `.fmt` while waiting on stdin for the body file.
struct WarmPdfLatex {
    key: WarmKey,
    child: Child,
    stdin: Option<std::process::ChildStdin>,
    ready_rx: Option<std::sync::mpsc::Receiver<(bool, Vec<u8>, std::process::ChildStdout)>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct WarmKey {
    tex_bin: PathBuf,
    fmt_name: String,
    stem: String,
    cwd: PathBuf,
    output_dir: PathBuf,
    draftmode: bool,
    has_mini_map: bool,
    uses_fast_kpse: bool,
}

impl Drop for WarmPdfLatex {
    fn drop(&mut self) {
        self.stdin.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl WarmPdfLatex {
    #[allow(clippy::too_many_arguments)]
    fn spawn(
        tex_bin: &Path,
        fmt_name: &str,
        stem: &str,
        cwd: &Path,
        output_dir: &Path,
        tools: &Toolchain,
        draftmode: bool,
        use_mini_map: bool,
        fast_kpse: Option<&FastKpseEnv>,
    ) -> Option<Self> {
        let mut cmd = Command::new(tex_bin);
        cmd.arg(format!("-fmt={fmt_name}"));
        cmd.arg("-interaction=errorstopmode");
        if draftmode {
            cmd.args(["-draftmode", "-synctex=0"]);
        } else {
            cmd.arg("-synctex=-1");
        }
        cmd.args(["-file-line-error", "-recorder"])
            .arg(format!("-jobname={stem}"))
            .arg(format!(
                "-output-directory={}",
                output_dir.to_string_lossy().replace('\\', "/")
            ))
            .current_dir(cwd)
            .env_clear()
            .envs(&tools.env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        apply_tex_env(
            &mut cmd,
            cwd,
            output_dir,
            output_dir,
            tools,
            true,
            draftmode,
            use_mini_map,
            fast_kpse,
        );
        hide_window(&mut cmd);

        let mut child = cmd.spawn().ok()?;
        let mut stdin = child.stdin.take()?;
        let mut stdout = child.stdout.take()?;

        // Signal readiness once kpathsea + `.fmt` initialization finishes and TeX pauses at `*`.
        if stdin.write_all(b"\\typeout{DRAFTROOM_WARM}\n").is_err() || stdin.flush().is_err() {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }

        let (tx, rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let mut prefix = Vec::with_capacity(512);
            let mut chunk = [0u8; 256];
            let mut ready = false;
            loop {
                match stdout.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        prefix.extend_from_slice(&chunk[..n]);
                        if memchr::memmem::find(&prefix, WARM_MARKER).is_some() {
                            ready = true;
                            break;
                        }
                        if prefix.len() > 16384 {
                            break;
                        }
                    }
                }
            }
            let _ = tx.send((ready, prefix, stdout));
        });

        Some(Self {
            key: WarmKey {
                tex_bin: tex_bin.to_path_buf(),
                fmt_name: fmt_name.to_string(),
                stem: stem.to_string(),
                cwd: cwd.to_path_buf(),
                output_dir: output_dir.to_path_buf(),
                draftmode,
                has_mini_map: use_mini_map,
                uses_fast_kpse: fast_kpse.is_some(),
            },
            child,
            stdin: Some(stdin),
            ready_rx: Some(rx),
        })
    }

    fn execute(mut self, target: &Path, cwd: &Path) -> Option<(bool, String)> {
        let rx = self.ready_rx.take()?;
        let (ready, mut buf, mut stdout) = rx.recv_timeout(Duration::from_secs(5)).ok()?;
        if !ready {
            return None;
        }
        let mut stdin = self.stdin.take()?;
        let target_arg = tex_path_arg(target, cwd);
        let cmd_line = format!("\\nonstopmode\\input{{{target_arg}}}\n");
        if stdin.write_all(cmd_line.as_bytes()).is_err() || stdin.flush().is_err() {
            return None;
        }
        drop(stdin);

        let _ = stdout.read_to_end(&mut buf);
        let status = self.child.wait().ok()?;
        let combined = String::from_utf8_lossy(&buf).into_owned();
        Some((status.success(), combined))
    }
}

#[derive(Default)]
pub struct BuildCache {
    last_success: Option<CachedBuild>,
    fmt_cache: HashMap<PathBuf, PrecompiledFmt>,
    pending_fmt: Option<PendingFmt>,
    bib_hashes: HashMap<PathBuf, [u8; 32]>,
    mini_maps: HashMap<PathBuf, bool>,
    fast_kpse: HashMap<PathBuf, FastKpseEnv>,
    warm_proc: Option<WarmPdfLatex>,
}

impl std::fmt::Debug for BuildCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BuildCache")
            .field("has_last_success", &self.last_success.is_some())
            .field("fmt_cache_len", &self.fmt_cache.len())
            .field("has_warm_proc", &self.warm_proc.is_some())
            .finish()
    }
}

/// Native Rust LaTeX build engine:
/// 1. Sub-0.02ms no-op cache via `.fls` dependency tracking + stat fast-path / BLAKE3 verification.
/// 2. Direct `pdflatex`/`xelatex`/`lualatex` + `bibtex`/`biber` multi-pass driver (zero Perl overhead).
/// 3. Upfront preamble `.fmt` precompilation, `-draftmode` intermediate passes, uncompressed `-synctex=-1`,
///    filtered miniature `pdftex.map`, and pre-warmed standby `pdflatex` processes for ~60ms incremental builds.
/// 4. Seamless fallback to `latexmk` for `Engine::Project` (`.latexmkrc`) or if a direct tool is absent.
pub fn run_build(
    ws: &mut Workspace,
    root_file: &str,
    engine: Engine,
) -> Result<BuildResult, String> {
    let start = Instant::now();
    let root = ws.resolve_file(root_file, None)?;
    if !is_tex_source(&root.to_string_lossy()) {
        return Err("Choose a LaTeX root file.".into());
    }
    let cwd = root
        .parent()
        .ok_or("Invalid root file directory.")?
        .to_path_buf();

    // 1. Instant no-op cache check (~0.015 ms)
    if let (Some(cached), Some(snap)) = (&ws.build_cache.last_success, &ws.snapshot) {
        if cached.root == root
            && cached.engine == engine
            && inputs_unchanged(&cached.inputs, cached.cached_at)
        {
            return Ok(BuildResult {
                ok: true,
                pdf: Some(snap.pdf_bytes.clone()),
                log: cached.last_log.clone(),
                issues: Vec::new(),
                seconds: start.elapsed().as_secs_f64(),
                sync: snap.sync,
                cached: true,
                used_precompiled_fmt: false,
            });
        }
    }

    let tools = ws.toolchain_cached();
    if !tools.can_build() {
        return Err(
            "latexmk is missing. Install TeX Live or MacTeX and restart TeX Draftroom.".into(),
        );
    }

    // Collect any finished background `.fmt` compilation
    if let Some(pending) = ws.build_cache.pending_fmt.take() {
        if pending.handle.is_finished() {
            if let Ok(Some(fmt)) = pending.handle.join() {
                ws.build_cache.fmt_cache.insert(pending.root, fmt);
            }
        } else {
            ws.build_cache.pending_fmt = Some(pending);
        }
    }

    let out_key = {
        let mut hasher = blake3::Hasher::new();
        hasher.update(root.to_string_lossy().as_bytes());
        hasher.update(b"\0");
        hasher.update(engine.as_str().as_bytes());
        hasher.update(b"\0");
        if let Some(ref p) = tools.pdflatex.as_ref().or(tools.latexmk.as_ref()) {
            hasher.update(p.to_string_lossy().as_bytes());
        }
        hasher.finalize().to_hex()[..16].to_string()
    };
    let output_dir = ws.scratch.path().join(out_key);
    fs::create_dir_all(&output_dir)
        .map_err(|e| format!("Could not create build directory: {e}"))?;

    let stem = root
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("Invalid root filename.")?
        .to_string();

    let direct_bin = match engine {
        Engine::Pdf => tools.pdflatex.as_ref(),
        Engine::Xe => tools.xelatex.as_ref(),
        Engine::Lua => tools.lualatex.as_ref(),
        Engine::Project => None,
    };

    let (ok, log, alias_map, used_fmt) = if let Some(tex_bin) = direct_bin {
        run_direct_engine(
            tex_bin,
            engine,
            &root,
            &stem,
            &cwd,
            &output_dir,
            &tools,
            &mut ws.build_cache,
        )?
    } else {
        ws.build_cache.warm_proc = None;
        let latexmk = tools
            .latexmk
            .as_ref()
            .ok_or("latexmk is missing. Install TeX Live or MacTeX and restart TeX Draftroom.")?;
        let (ok, log) = run_latexmk(latexmk, engine, &root, &cwd, &output_dir, &tools)?;
        (ok, log, HashMap::new(), false)
    };

    if !ok {
        let issues = ws.diagnostics(&log, &cwd, &alias_map);
        return Ok(BuildResult {
            ok: false,
            pdf: None,
            log,
            issues,
            seconds: start.elapsed().as_secs_f64(),
            sync: false,
            cached: false,
            used_precompiled_fmt: used_fmt,
        });
    }

    // Read `.fls` BEFORE spawning WarmPdfLatex (which opens `<stem>.fls` for -recorder)
    // so we can update mini `pdftex.map` + `FastKpseEnv` and give the standby process a head start
    // while `capture_snapshot` and input stamping run in parallel!
    let fls_path = output_dir.join(format!("{stem}.fls"));
    let fls_text = fs::read_to_string(&fls_path).unwrap_or_default();

    if engine == Engine::Pdf && !fls_text.is_empty() {
        let entry = ws
            .build_cache
            .fast_kpse
            .entry(output_dir.clone())
            .or_default();
        entry.merge_from_fls(&fls_text);
        if !ws.build_cache.mini_maps.contains_key(&output_dir)
            && build_mini_pdftex_map(&fls_text, &output_dir)
        {
            ws.build_cache.mini_maps.insert(output_dir.clone(), true);
        }
    }

    // Spawn a pre-warmed standby pdflatex process for the next incremental edit BEFORE
    // snapshotting PDF/SyncTeX (WarmPdfLatex never touches `.pdf` or `.synctex` while idle).
    if engine == Engine::Pdf {
        if let (Some(pdflatex), Some(fmt)) = (&tools.pdflatex, ws.build_cache.fmt_cache.get(&root)) {
            if fmt.fmt_file.is_file() {
                let has_mini_map = ws
                    .build_cache
                    .mini_maps
                    .get(&output_dir)
                    .copied()
                    .unwrap_or(false)
                    && output_dir.join("pdftex.map").is_file();
                let kpse_opt = ws
                    .build_cache
                    .fast_kpse
                    .get(&output_dir)
                    .filter(|k| k.usable_for_pdf());
                ws.build_cache.warm_proc = WarmPdfLatex::spawn(
                    pdflatex,
                    &fmt.fmt_name,
                    &stem,
                    &cwd,
                    &output_dir,
                    &tools,
                    false,
                    has_mini_map,
                    kpse_opt,
                );
            }
        }
    }

    let pdf_bytes = capture_snapshot(ws, &output_dir, &stem, &cwd, &tools, &alias_map)?;
    let tracked = collect_fls_inputs_from_text(&fls_text, &root, &cwd, &ws.root, &alias_map);

    ws.build_cache.last_success = Some(CachedBuild {
        root: root.clone(),
        engine,
        cached_at: SystemTime::now(),
        inputs: tracked,
        last_log: log.clone(),
    });

    let sync = ws.snapshot.as_ref().is_some_and(|s| s.sync);
    Ok(BuildResult {
        ok: true,
        pdf: Some(pdf_bytes),
        log,
        issues: Vec::new(),
        seconds: start.elapsed().as_secs_f64(),
        sync,
        cached: false,
        used_precompiled_fmt: used_fmt,
    })
}

#[allow(clippy::too_many_arguments)]
fn run_direct_engine(
    tex_bin: &Path,
    engine: Engine,
    root: &Path,
    stem: &str,
    cwd: &Path,
    output_dir: &Path,
    tools: &Toolchain,
    cache: &mut BuildCache,
) -> Result<(bool, String, HashMap<PathBuf, PathBuf>, bool), String> {
    let mut full_log = String::new();
    let mut alias_map = HashMap::new();
    let mut used_fmt = false;

    let mut compile_target = root.to_path_buf();
    let mut fmt_arg: Option<String> = None;
    let mut active_fmt_name: Option<String> = None;

    let root_source = fs::read_to_string(root).ok();
    let has_bib_cmd = root_source.as_deref().is_some_and(|s| {
        s.contains("\\bibliography{")
            || s.contains("\\addbibresource{")
            || s.contains("\\addbibresource[")
    });
    let root_has_include = root_source
        .as_deref()
        .is_some_and(|s| s.contains("\\include{"));
    let bbl_initially_missing = !output_dir.join(format!("{stem}.bbl")).is_file();

    let mut in_flight_fmt: Option<JoinHandle<Option<PrecompiledFmt>>> = None;
    let mut deferred_body_info: Option<(String, usize)> = None;

    if engine == Engine::Pdf {
        if let Some(ref source) = root_source {
            if let Some((preamble, body, preamble_lines)) = split_preamble_and_body(source) {
                let preamble_hash = hash_preamble(preamble, cwd);
                let cached_fmt = cache
                    .fmt_cache
                    .get(root)
                    .filter(|f| f.preamble_hash == preamble_hash && f.fmt_file.is_file())
                    .cloned();

                // If preamble changed, drop stale mini-map, fast-kpse, and warm process
                if cached_fmt.is_none() {
                    cache.warm_proc = None;
                    cache.mini_maps.remove(output_dir);
                    cache.fast_kpse.remove(output_dir);
                    let _ = fs::remove_file(output_dir.join("pdftex.map"));
                }

                if let Some(fmt) = cached_fmt {
                    if activate_precompiled_fmt(
                        &fmt,
                        root,
                        stem,
                        output_dir,
                        body,
                        preamble_lines,
                        &mut alias_map,
                        &mut compile_target,
                        &mut fmt_arg,
                        &mut active_fmt_name,
                    ) {
                        used_fmt = true;
                    }
                } else if preamble.contains("\\documentclass")
                    && likely_multipass(source)
                    && !stem.starts_with("draftroom_pre_")
                {
                    // Overlap `.fmt` precompilation on another CPU core while Pass 1 + BibTeX run!
                    // Saves ~250 ms vs running `-ini` synchronously before Pass 1.
                    let tex_bin_bg = tex_bin.to_path_buf();
                    let preamble_bg = preamble.to_string();
                    let cwd_bg = cwd.to_path_buf();
                    let out_bg = output_dir.to_path_buf();
                    let tools_bg = tools.clone();
                    in_flight_fmt = Some(thread::spawn(move || {
                        build_preamble_fmt(
                            &tex_bin_bg,
                            &preamble_bg,
                            preamble_hash,
                            &cwd_bg,
                            &out_bg,
                            &tools_bg,
                        )
                    }));
                    deferred_body_info = Some((body.to_string(), preamble_lines));
                }
            }
        }
    }

    let mut use_mini_map = engine == Engine::Pdf
        && used_fmt
        && cache.mini_maps.get(output_dir).copied().unwrap_or(false)
        && output_dir.join("pdftex.map").is_file();
    let mut allow_fast_kpse = engine == Engine::Pdf;

    let mut pass = 0usize;
    let max_passes = 5usize;
    let mut last_pass_was_draft: bool;
    let mut next_pass_draft = (engine == Engine::Pdf || engine == Engine::Lua)
        && has_bib_cmd
        && bbl_initially_missing;

    loop {
        pass += 1;
        let is_draft = next_pass_draft && pass < max_passes;
        next_pass_draft = false;

        // If Pass 1 + BibTeX finished and background `.fmt` was spawned, collect it for Pass 2+!
        if pass >= 2 {
            if let Some(handle) = in_flight_fmt.take() {
                if let Ok(Some(fmt)) = handle.join() {
                    // Merge `.fls` from `-ini` dump if present
                    let pre_fls = output_dir.join(format!("{}.fls", fmt.fmt_name));
                    if let Ok(pre_text) = fs::read_to_string(&pre_fls) {
                        cache
                            .fast_kpse
                            .entry(output_dir.to_path_buf())
                            .or_default()
                            .merge_from_fls(&pre_text);
                    }
                    cache.fmt_cache.insert(root.to_path_buf(), fmt.clone());
                    if let Some((ref body_str, preamble_lines)) = deferred_body_info {
                        if activate_precompiled_fmt(
                            &fmt,
                            root,
                            stem,
                            output_dir,
                            body_str,
                            preamble_lines,
                            &mut alias_map,
                            &mut compile_target,
                            &mut fmt_arg,
                            &mut active_fmt_name,
                        ) {
                            used_fmt = true;
                            use_mini_map = cache.mini_maps.get(output_dir).copied().unwrap_or(false)
                                && output_dir.join("pdftex.map").is_file();
                        }
                    }
                }
            }
        }

        let kpse_for_pass = if allow_fast_kpse && used_fmt {
            cache.fast_kpse.get(output_dir).filter(|k| {
                if is_draft {
                    k.usable_for_draft()
                } else {
                    k.usable_for_pdf()
                }
            })
        } else {
            None
        };

        // Pipelined Pass 2: if this is an intermediate `-draftmode` pass with precompiled `.fmt`,
        // run it in `output_dir/_p2` while Pass 3's final PDF `WarmPdfLatex` warms up in `output_dir`!
        let pipeline_draft_pass = engine == Engine::Pdf
            && is_draft
            && used_fmt
            && active_fmt_name.is_some()
            && !root_has_include
            && cache.warm_proc.is_none();

        let pass_out_dir = if pipeline_draft_pass {
            let p2_dir = output_dir.join("_p2");
            if fs::create_dir_all(&p2_dir).is_ok() {
                sync_aux_files(output_dir, &p2_dir, stem);
                if let Some(ref fname) = active_fmt_name {
                    let kpse_p3 = if allow_fast_kpse {
                        cache
                            .fast_kpse
                            .get(output_dir)
                            .filter(|k| k.usable_for_pdf())
                    } else {
                        None
                    };
                    cache.warm_proc = WarmPdfLatex::spawn(
                        tex_bin,
                        fname,
                        stem,
                        cwd,
                        output_dir,
                        tools,
                        false,
                        use_mini_map,
                        kpse_p3,
                    );
                }
                p2_dir
            } else {
                output_dir.to_path_buf()
            }
        } else {
            output_dir.to_path_buf()
        };

        let ran_pipelined = pass_out_dir != output_dir;

        // Try pre-warmed standby pdflatex when keys match (not used for pipelined draft pass)
        let warm_result = if engine == Engine::Pdf && !ran_pipelined {
            if let Some(ref fname) = active_fmt_name {
                let wanted = WarmKey {
                    tex_bin: tex_bin.to_path_buf(),
                    fmt_name: fname.clone(),
                    stem: stem.to_string(),
                    cwd: cwd.to_path_buf(),
                    output_dir: output_dir.to_path_buf(),
                    draftmode: is_draft,
                    has_mini_map: use_mini_map,
                    uses_fast_kpse: kpse_for_pass.is_some(),
                };
                if cache.warm_proc.as_ref().is_some_and(|w| w.key == wanted) {
                    let warm = cache.warm_proc.take().unwrap();
                    warm.execute(&compile_target, cwd)
                } else {
                    cache.warm_proc = None;
                    None
                }
            } else {
                cache.warm_proc = None;
                None
            }
        } else if !ran_pipelined {
            cache.warm_proc = None;
            None
        } else {
            None
        };

        let (ok, out) = match warm_result {
            Some(res) => res,
            None => run_tex_pass(
                tex_bin,
                &compile_target,
                stem,
                cwd,
                &pass_out_dir,
                output_dir,
                tools,
                fmt_arg.as_deref(),
                is_draft,
                use_mini_map,
                kpse_for_pass,
                !ran_pipelined,
            )?,
        };

        if ran_pipelined {
            if ok {
                sync_aux_files(&pass_out_dir, output_dir, stem);
            } else {
                cache.warm_proc = None;
            }
        }

        // If miniature pdftex.map or FastKpseEnv missed a newly added font/package, fall back to full kpathsea
        let used_fast_path = use_mini_map || kpse_for_pass.is_some();
        let map_or_kpse_issue = !ok
            || out.contains("mktexpk")
            || (out.contains("Font ") && out.contains("not loadable"))
            || out.contains("not found.");
        if used_fast_path && map_or_kpse_issue {
            use_mini_map = false;
            allow_fast_kpse = false;
            cache.mini_maps.remove(output_dir);
            cache.fast_kpse.remove(output_dir);
            let _ = fs::remove_file(output_dir.join("pdftex.map"));
            cache.warm_proc = None;
            let (ok2, out2) = run_tex_pass(
                tex_bin,
                &compile_target,
                stem,
                cwd,
                output_dir,
                output_dir,
                tools,
                fmt_arg.as_deref(),
                is_draft,
                false,
                None,
                true,
            )?;
            if !ok2 && used_fmt {
                used_fmt = false;
                fmt_arg = None;
                active_fmt_name = None;
                compile_target = root.to_path_buf();
                alias_map.clear();
                cache.fmt_cache.remove(root);
                full_log.clear();
                pass = 0;
                next_pass_draft = false;
                continue;
            }
            full_log.push_str(&out2);
            if !ok2 {
                if let Some(handle) = in_flight_fmt.take() {
                    cache.pending_fmt = Some(PendingFmt {
                        root: root.to_path_buf(),
                        handle,
                    });
                }
                return Ok((false, full_log, alias_map, used_fmt));
            }
            last_pass_was_draft = is_draft;
        } else {
            if !ok && used_fmt {
                // Transparent fallback to standard full pdflatex if precompiled fmt had any issue
                used_fmt = false;
                fmt_arg = None;
                active_fmt_name = None;
                use_mini_map = false;
                allow_fast_kpse = false;
                cache.warm_proc = None;
                compile_target = root.to_path_buf();
                alias_map.clear();
                cache.fmt_cache.remove(root);
                full_log.clear();
                pass = 0;
                next_pass_draft = false;
                continue;
            }

            full_log.push_str(&out);
            if !ok {
                if let Some(handle) = in_flight_fmt.take() {
                    cache.pending_fmt = Some(PendingFmt {
                        root: root.to_path_buf(),
                        handle,
                    });
                }
                return Ok((false, full_log, alias_map, used_fmt));
            }
            last_pass_was_draft = is_draft;
        }

        // After Pass 1, harvest `.fls` paths into FastKpseEnv and build miniature `pdftex.map`
        // BEFORE Pass 2/3 so Pass 2 skips 4.5 MB ls-R and Pass 3 skips 5.3 MB pdftex.map!
        if engine == Engine::Pdf && !ran_pipelined {
            let fls_p = output_dir.join(format!("{stem}.fls"));
            if let Ok(fls_text) = fs::read_to_string(&fls_p) {
                cache
                    .fast_kpse
                    .entry(output_dir.to_path_buf())
                    .or_default()
                    .merge_from_fls(&fls_text);
                if !use_mini_map && !cache.mini_maps.contains_key(output_dir) {
                    if build_mini_pdftex_map(&fls_text, output_dir) {
                        cache.mini_maps.insert(output_dir.to_path_buf(), true);
                        if used_fmt {
                            use_mini_map = true;
                        }
                    }
                }
            }
        }

        // Check bibliography needs (Biber or BibTeX)
        let mut ran_bib = false;
        let bcf_path = output_dir.join(format!("{stem}.bcf"));
        let aux_path = output_dir.join(format!("{stem}.aux"));

        if bcf_path.is_file() {
            if let Some(biber) = &tools.biber {
                let bcf_sig = compute_bib_signature(&bcf_path, cwd, true);
                let bbl_missing = !output_dir.join(format!("{stem}.bbl")).is_file();
                let changed = bbl_missing || cache.bib_hashes.get(&bcf_path) != Some(&bcf_sig);
                if changed {
                    // Overlap warming Pass 2 pdflatex while Biber runs (~500 ms!)
                    if engine == Engine::Pdf {
                        if let Some(ref fname) = active_fmt_name {
                            let kpse_opt = if allow_fast_kpse {
                                cache.fast_kpse.get(output_dir).filter(|k| k.usable_for_pdf())
                            } else {
                                None
                            };
                            cache.warm_proc = WarmPdfLatex::spawn(
                                tex_bin,
                                fname,
                                stem,
                                cwd,
                                output_dir,
                                tools,
                                false,
                                use_mini_map,
                                kpse_opt,
                            );
                        }
                    }
                    full_log.push_str("\nDraftroom native engine: rule 'biber'\n");
                    let (bib_ok, bib_out) = run_biber(biber, stem, cwd, output_dir, tools)?;
                    full_log.push_str(&bib_out);
                    if !bib_ok {
                        cache.warm_proc = None;
                        return Ok((false, full_log, alias_map, used_fmt));
                    }
                    cache.bib_hashes.insert(bcf_path, bcf_sig);
                    ran_bib = true;
                }
            }
        } else if aux_path.is_file() {
            if let Ok(aux_text) = fs::read_to_string(&aux_path) {
                if aux_text.contains("\\bibdata{") && aux_text.contains("\\citation{") {
                    if let Some(bibtex) = &tools.bibtex {
                        let aux_sig = compute_bib_signature(&aux_path, cwd, false);
                        let bbl_missing = !output_dir.join(format!("{stem}.bbl")).is_file();
                        let changed =
                            bbl_missing || cache.bib_hashes.get(&aux_path) != Some(&aux_sig);
                        if changed {
                            let bibtex_first_run = !aux_text.contains("\\bibcite{");
                            let next_is_draft = engine == Engine::Pdf && bibtex_first_run;

                            // Overlap warming Pass 2 pdflatex while BibTeX runs (~35 ms) if `.fmt` is already ready
                            // (when next pass will NOT be pipelined for Pass 3)
                            if engine == Engine::Pdf && !next_is_draft {
                                if let Some(ref fname) = active_fmt_name {
                                    let kpse_opt = if allow_fast_kpse {
                                        cache.fast_kpse.get(output_dir).filter(|k| k.usable_for_pdf())
                                    } else {
                                        None
                                    };
                                    cache.warm_proc = WarmPdfLatex::spawn(
                                        tex_bin,
                                        fname,
                                        stem,
                                        cwd,
                                        output_dir,
                                        tools,
                                        false,
                                        use_mini_map,
                                        kpse_opt,
                                    );
                                }
                            }
                            full_log.push_str("\nDraftroom native engine: rule 'bibtex'\n");
                            let (bib_ok, bib_out) =
                                run_bibtex(bibtex, stem, cwd, output_dir, tools)?;
                            full_log.push_str(&bib_out);
                            if !bib_ok {
                                cache.warm_proc = None;
                                return Ok((false, full_log, alias_map, used_fmt));
                            }
                            cache.bib_hashes.insert(aux_path, aux_sig);
                            ran_bib = true;
                            if next_is_draft {
                                next_pass_draft = true;
                            }
                        }
                    }
                }
            }
        }

        if ran_bib {
            if pass >= max_passes {
                break;
            }
            continue;
        }

        let need_rerun = needs_rerun(&out) || {
            let log_file_text =
                fs::read_to_string(pass_out_dir.join(format!("{stem}.log"))).unwrap_or_default();
            needs_rerun(&log_file_text)
        };

        if !need_rerun {
            // Safety net: if the converged pass ran in -draftmode, run one final PDF+SyncTeX pass.
            if last_pass_was_draft {
                next_pass_draft = false;
                continue;
            }
            break;
        }
        if pass >= max_passes {
            if last_pass_was_draft {
                cache.warm_proc = None;
                let (ok_final, out_final) = run_tex_pass(
                    tex_bin,
                    &compile_target,
                    stem,
                    cwd,
                    output_dir,
                    output_dir,
                    tools,
                    fmt_arg.as_deref(),
                    false,
                    use_mini_map,
                    None,
                    true,
                )?;
                full_log.push_str(&out_final);
                if !ok_final {
                    return Ok((false, full_log, alias_map, used_fmt));
                }
            }
            break;
        }
    }

    // Hand any still-running background `.fmt` compilation to BuildCache (non-blocking)
    if let Some(handle) = in_flight_fmt.take() {
        cache.pending_fmt = Some(PendingFmt {
            root: root.to_path_buf(),
            handle,
        });
    }

    // For XeLaTeX, invoke xdvipdfmx ONCE after the final pass converges (instead of every pass).
    if engine == Engine::Xe {
        let (dvi_ok, dvi_out) = run_xdvipdfmx(tex_bin, stem, cwd, output_dir, tools)?;
        full_log.push_str(&dvi_out);
        if !dvi_ok {
            return Ok((false, full_log, alias_map, used_fmt));
        }
    }

    // For single-pass pdfLaTeX builds that skipped upfront .fmt, precompile .fmt asynchronously
    // in the background so cold build isn't blocked and subsequent incremental edits are instant!
    if engine == Engine::Pdf && !used_fmt {
        if let Some(ref source) = root_source {
            if let Some((preamble, _body, _preamble_lines)) = split_preamble_and_body(source) {
                let preamble_hash = hash_preamble(preamble, cwd);
                let already_valid = cache
                    .fmt_cache
                    .get(root)
                    .is_some_and(|f| f.preamble_hash == preamble_hash && f.fmt_file.is_file());
                if !already_valid && preamble.contains("\\documentclass") {
                    let tex_bin_bg = tex_bin.to_path_buf();
                    let preamble_bg = preamble.to_string();
                    let cwd_bg = cwd.to_path_buf();
                    let out_bg = output_dir.to_path_buf();
                    let tools_bg = tools.clone();
                    let root_bg = root.to_path_buf();
                    let handle = thread::spawn(move || {
                        build_preamble_fmt(
                            &tex_bin_bg,
                            &preamble_bg,
                            preamble_hash,
                            &cwd_bg,
                            &out_bg,
                            &tools_bg,
                        )
                    });
                    cache.pending_fmt = Some(PendingFmt {
                        root: root_bg,
                        handle,
                    });
                }
            }
        }
    }

    Ok((true, full_log, alias_map, used_fmt))
}

fn likely_multipass(source: &str) -> bool {
    source.contains("\\bibliography{")
        || source.contains("\\addbibresource")
        || source.contains("\\cite")
        || source.contains("\\ref{")
        || source.contains("\\pageref{")
        || source.contains("\\tableofcontents")
        || source.contains("\\listoffigures")
        || source.contains("\\listoftables")
        || source.contains("\\input{")
        || source.contains("\\include{")
        || source.contains("hyperref")
}

fn tex_path_arg(target: &Path, cwd: &Path) -> String {
    if target.parent() == Some(cwd) {
        if let Some(name) = target.file_name().and_then(|n| n.to_str()) {
            return name.to_string();
        }
    }
    target.to_string_lossy().replace('\\', "/")
}

#[allow(clippy::too_many_arguments)]
fn activate_precompiled_fmt(
    fmt: &PrecompiledFmt,
    root: &Path,
    stem: &str,
    output_dir: &Path,
    body: &str,
    preamble_lines: usize,
    alias_map: &mut HashMap<PathBuf, PathBuf>,
    compile_target: &mut PathBuf,
    fmt_arg: &mut Option<String>,
    active_fmt_name: &mut Option<String>,
) -> bool {
    let body_wrapper = output_dir.join(format!("{stem}.draftroom_body.tex"));
    let mut padded = String::with_capacity(preamble_lines + body.len() + 2);
    for _ in 0..preamble_lines {
        padded.push('\n');
    }
    padded.push_str(body);
    if fs::write(&body_wrapper, &padded).is_ok() {
        let canon_wrapper = crate::workspace::canonical_path(&body_wrapper)
            .unwrap_or_else(|_| body_wrapper.clone());
        alias_map.insert(canon_wrapper, root.to_path_buf());
        *compile_target = body_wrapper;
        *fmt_arg = Some(format!("-fmt={}", fmt.fmt_name));
        *active_fmt_name = Some(fmt.fmt_name.clone());
        return true;
    }
    false
}

fn sync_aux_files(src_dir: &Path, dst_dir: &Path, stem: &str) {
    const EXTS: &[&str] = &[
        "aux", "bbl", "blg", "toc", "lof", "lot", "out", "nav", "snm", "idx", "ind", "bcf",
        "run.xml",
    ];
    for ext in EXTS {
        let name = format!("{stem}.{ext}");
        let src = src_dir.join(&name);
        if src.is_file() {
            let _ = fs::copy(&src, dst_dir.join(&name));
        }
    }
}

fn ensure_empty_map_dir(output_dir: &Path) -> Option<PathBuf> {
    let dir = output_dir.join("_emptymap");
    let map = dir.join("pdftex.map");
    if !map.is_file() {
        fs::create_dir_all(&dir).ok()?;
        fs::write(&map, b"").ok()?;
    }
    Some(dir)
}

#[allow(clippy::too_many_arguments)]
fn apply_tex_env(
    cmd: &mut Command,
    cwd: &Path,
    pass_out_dir: &Path,
    fmt_and_map_dir: &Path,
    tools: &Toolchain,
    has_fmt: bool,
    draftmode: bool,
    use_mini_map: bool,
    fast_kpse: Option<&FastKpseEnv>,
) {
    let sep = if cfg!(windows) { ";" } else { ":" };
    if has_fmt {
        let existing_texformats = tools.env.get("TEXFORMATS").cloned().unwrap_or_default();
        cmd.env(
            "TEXFORMATS",
            format!("{}{sep}{existing_texformats}", fmt_and_map_dir.display()),
        );
    }
    if draftmode {
        if let Some(empty_dir) = ensure_empty_map_dir(fmt_and_map_dir) {
            let existing_maps = tools.env.get("TEXFONTMAPS").cloned().unwrap_or_default();
            cmd.env(
                "TEXFONTMAPS",
                format!("{}{sep}{existing_maps}", empty_dir.display()),
            );
        }
    } else if use_mini_map {
        let existing_maps = tools.env.get("TEXFONTMAPS").cloned().unwrap_or_default();
        cmd.env(
            "TEXFONTMAPS",
            format!("{}{sep}{existing_maps}", fmt_and_map_dir.display()),
        );
    }
    if let Some(kpse) = fast_kpse {
        cmd.env("TEXMFDBS", fmt_and_map_dir);
        let prepend = |cmd: &mut Command, var: &str, extra: &[&str], dirs: &[String]| {
            if extra.is_empty() && dirs.is_empty() {
                return;
            }
            let existing = tools.env.get(var).cloned().unwrap_or_default();
            let mut val = String::new();
            for e in extra {
                val.push_str(e);
                val.push_str(sep);
            }
            for d in dirs {
                val.push_str(d);
                val.push_str(sep);
            }
            val.push_str(&existing);
            cmd.env(var, val);
        };
        let cwd_s = cwd.to_string_lossy();
        let out_s = pass_out_dir.to_string_lossy();
        let fmt_s = fmt_and_map_dir.to_string_lossy();
        if pass_out_dir == fmt_and_map_dir {
            prepend(cmd, "TEXINPUTS", &[&cwd_s, &out_s], &kpse.tex_dirs);
        } else {
            prepend(cmd, "TEXINPUTS", &[&cwd_s, &out_s, &fmt_s], &kpse.tex_dirs);
        }
        prepend(cmd, "TFMFONTS", &[], &kpse.tfm_dirs);
        prepend(cmd, "VFFONTS", &[], &kpse.vf_dirs);
        prepend(cmd, "T1FONTS", &[], &kpse.t1_dirs);
        prepend(cmd, "ENCFONTS", &[], &kpse.enc_dirs);
    }
}

#[allow(clippy::too_many_arguments)]
fn run_tex_pass(
    tex_bin: &Path,
    target: &Path,
    stem: &str,
    cwd: &Path,
    pass_out_dir: &Path,
    fmt_and_map_dir: &Path,
    tools: &Toolchain,
    fmt_arg: Option<&str>,
    draftmode: bool,
    use_mini_map: bool,
    fast_kpse: Option<&FastKpseEnv>,
    record_fls: bool,
) -> Result<(bool, String), String> {
    let is_xelatex = tex_bin
        .file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("xelatex"));

    let mut cmd = Command::new(tex_bin);
    if let Some(fmt) = fmt_arg {
        cmd.arg(fmt);
    }
    if is_xelatex {
        // Avoid XeTeX's internal popen() breaking when tex_bin lives in a directory with spaces;
        // xdvipdfmx is invoked once after the final pass converges.
        cmd.arg("-no-pdf");
    } else if draftmode {
        cmd.arg("-draftmode");
    }
    if draftmode {
        cmd.arg("-synctex=0");
    } else {
        // Uncompressed `.synctex` avoids zlib compression in TeX and gunzip in Rust.
        cmd.arg("-synctex=-1");
    }
    cmd.args([
        "-interaction=nonstopmode",
        "-file-line-error",
        "-halt-on-error",
    ]);
    if record_fls {
        cmd.arg("-recorder");
    }
    cmd.arg(format!("-jobname={stem}"))
        .arg(format!(
            "-output-directory={}",
            pass_out_dir.to_string_lossy().replace('\\', "/")
        ))
        .arg(tex_path_arg(target, cwd))
        .current_dir(cwd)
        .env_clear()
        .envs(&tools.env);

    apply_tex_env(
        &mut cmd,
        cwd,
        pass_out_dir,
        fmt_and_map_dir,
        tools,
        fmt_arg.is_some(),
        draftmode && !is_xelatex,
        use_mini_map,
        fast_kpse,
    );
    hide_window(&mut cmd);

    let out = cmd
        .output()
        .map_err(|e| format!("Could not run {}: {e}", tex_bin.display()))?;
    let mut combined = String::from_utf8_lossy(&out.stdout).into_owned();
    combined.push_str(&String::from_utf8_lossy(&out.stderr));
    Ok((out.status.success(), combined))
}

fn run_xdvipdfmx(
    tex_bin: &Path,
    stem: &str,
    cwd: &Path,
    output_dir: &Path,
    tools: &Toolchain,
) -> Result<(bool, String), String> {
    let xdv = output_dir.join(format!("{stem}.xdv"));
    let pdf = output_dir.join(format!("{stem}.pdf"));
    let xdvipdfmx_name = if cfg!(windows) {
        "xdvipdfmx.exe"
    } else {
        "xdvipdfmx"
    };
    let xdvipdfmx = tex_bin
        .parent()
        .map(|p| p.join(xdvipdfmx_name))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from(xdvipdfmx_name));
    let mut dvi_cmd = Command::new(&xdvipdfmx);
    dvi_cmd
        .arg("-o")
        .arg(&pdf)
        .arg(&xdv)
        .current_dir(cwd)
        .env_clear()
        .envs(&tools.env);
    hide_window(&mut dvi_cmd);
    let dvi_out = dvi_cmd
        .output()
        .map_err(|e| format!("Could not run xdvipdfmx: {e}"))?;
    let mut combined = String::from_utf8_lossy(&dvi_out.stdout).into_owned();
    combined.push_str(&String::from_utf8_lossy(&dvi_out.stderr));
    Ok((dvi_out.status.success(), combined))
}

fn run_bibtex(
    bibtex: &Path,
    stem: &str,
    cwd: &Path,
    output_dir: &Path,
    tools: &Toolchain,
) -> Result<(bool, String), String> {
    let mut cmd = Command::new(bibtex);
    let sep = if cfg!(windows) { ";" } else { ":" };
    let existing_bib = tools.env.get("BIBINPUTS").cloned().unwrap_or_default();
    let existing_bst = tools.env.get("BSTINPUTS").cloned().unwrap_or_default();
    cmd.arg(stem)
        .current_dir(output_dir)
        .env_clear()
        .envs(&tools.env)
        .env("BIBINPUTS", format!("{}{sep}{existing_bib}", cwd.display()))
        .env("BSTINPUTS", format!("{}{sep}{existing_bst}", cwd.display()))
        .env("openout_any", "a");
    hide_window(&mut cmd);
    let out = cmd
        .output()
        .map_err(|e| format!("Could not run bibtex: {e}"))?;
    let mut combined = String::from_utf8_lossy(&out.stdout).into_owned();
    combined.push_str(&String::from_utf8_lossy(&out.stderr));
    Ok((out.status.success(), combined))
}

fn run_biber(
    biber: &Path,
    stem: &str,
    cwd: &Path,
    output_dir: &Path,
    tools: &Toolchain,
) -> Result<(bool, String), String> {
    let mut cmd = Command::new(biber);
    cmd.arg("--input-directory")
        .arg(cwd)
        .arg("--output-directory")
        .arg(output_dir)
        .arg(output_dir.join(format!("{stem}.bcf")))
        .current_dir(cwd)
        .env_clear()
        .envs(&tools.env);
    hide_window(&mut cmd);
    let out = cmd
        .output()
        .map_err(|e| format!("Could not run biber: {e}"))?;
    let mut combined = String::from_utf8_lossy(&out.stdout).into_owned();
    combined.push_str(&String::from_utf8_lossy(&out.stderr));
    Ok((out.status.success(), combined))
}

fn run_latexmk(
    latexmk: &Path,
    engine: Engine,
    root: &Path,
    cwd: &Path,
    output_dir: &Path,
    tools: &Toolchain,
) -> Result<(bool, String), String> {
    let mut cmd = Command::new(latexmk);
    cmd.args([
        "-synctex=-1",
        "-interaction=nonstopmode",
        "-file-line-error",
        "-halt-on-error",
        "-recorder",
    ])
    .arg(format!("-outdir={}", output_dir.display()));
    if let Some(flag) = engine.latexmk_flag() {
        cmd.arg(flag);
    }
    cmd.arg(root)
        .current_dir(cwd)
        .env_clear()
        .envs(&tools.env);
    hide_window(&mut cmd);
    let out = cmd
        .output()
        .map_err(|e| format!("Could not run latexmk: {e}"))?;
    let mut combined = String::from_utf8_lossy(&out.stdout).into_owned();
    combined.push_str(&String::from_utf8_lossy(&out.stderr));
    Ok((out.status.success(), combined))
}

fn needs_rerun(log: &str) -> bool {
    const MARKERS: &[&str] = &[
        "Rerun to get cross-references right",
        "Rerun to get outlines right",
        "Rerun to get citations correct",
        "Label(s) may have changed",
        "Citation(s) may have changed",
        "Please (re)run Biber",
        "Please rerun LaTeX",
        "Table widths have changed",
        "Bookmark changes",
        "There were undefined references",
        "There were undefined citations",
    ];
    MARKERS.iter().any(|m| log.contains(m))
}

fn split_preamble_and_body(source: &str) -> Option<(&str, &str, usize)> {
    let needle = b"\\begin{document}";
    let bytes = source.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let off = memchr::memchr2(b'%', b'\\', &bytes[i..])?;
        i += off;
        if bytes[i] == b'%' {
            match memchr::memchr(b'\n', &bytes[i..]) {
                Some(nl) => i += nl + 1,
                None => return None,
            }
        } else if bytes[i..].starts_with(needle) {
            let preamble = &source[..i];
            let body = &source[i..];
            let preamble_lines = memchr::memchr_iter(b'\n', preamble.as_bytes()).count();
            return Some((preamble, body, preamble_lines));
        } else {
            i += 1;
        }
    }
    None
}

fn hash_preamble(preamble: &str, cwd: &Path) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(preamble.as_bytes());
    if let Ok(entries) = fs::read_dir(cwd) {
        let mut locals: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| {
                            e.eq_ignore_ascii_case("sty") || e.eq_ignore_ascii_case("cls")
                        })
            })
            .collect();
        locals.sort();
        for p in locals {
            if let Ok(data) = fs::read(&p) {
                hasher.update(p.to_string_lossy().as_bytes());
                hasher.update(&data);
            }
        }
    }
    *hasher.finalize().as_bytes()
}

fn build_preamble_fmt(
    pdflatex: &Path,
    preamble: &str,
    preamble_hash: [u8; 32],
    cwd: &Path,
    output_dir: &Path,
    tools: &Toolchain,
) -> Option<PrecompiledFmt> {
    let fmt_name = format!(
        "draftroom_pre_{}",
        &blake3::Hash::from(preamble_hash).to_hex()[..10]
    );
    let wrapper_path = output_dir.join(format!("{fmt_name}.tex"));
    let wrapper_content = format!("{preamble}\n\\dump\n");
    fs::write(&wrapper_path, wrapper_content).ok()?;

    let mut cmd = Command::new(pdflatex);
    cmd.args(["-ini", "-interaction=nonstopmode", "-halt-on-error", "-recorder"])
        .arg(format!("-jobname={fmt_name}"))
        .arg(format!(
            "-output-directory={}",
            output_dir.to_string_lossy().replace('\\', "/")
        ))
        .arg("&pdflatex")
        .arg(wrapper_path.to_string_lossy().replace('\\', "/"))
        .current_dir(cwd)
        .env_clear()
        .envs(&tools.env);
    hide_window(&mut cmd);

    let out = cmd.output().ok()?;
    let fmt_file = output_dir.join(format!("{fmt_name}.fmt"));
    if out.status.success() && fmt_file.is_file() {
        Some(PrecompiledFmt {
            preamble_hash,
            fmt_name,
            fmt_file,
        })
    } else {
        None
    }
}

/// Filter a huge System TeX Live `pdftex.map` (>256 KB, e.g. 5.5 MB) down to the font families
/// recorded in `.fls` (+ core Computer Modern / Latin Modern math fonts) so each `pdflatex`
/// pass avoids parsing 60,000 unused font map entries.
fn build_mini_pdftex_map(fls_text: &str, output_dir: &Path) -> bool {
    let mut map_path: Option<&str> = None;
    let mut tfm_stems: FxHashSet<&str> = FxHashSet::default();
    let mut font_prefixes: FxHashSet<&str> = FxHashSet::default();
    let mut pfb_names: FxHashSet<&str> = FxHashSet::default();

    for line in fls_text.lines() {
        let Some(raw) = line.strip_prefix("INPUT ") else {
            continue;
        };
        let path_str = raw.trim();
        let file_name = path_str
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(path_str);
        if file_name == "pdftex.map" {
            // Ignore our own mini map if already present
            if !Path::new(path_str).starts_with(output_dir) {
                map_path = Some(path_str);
            }
        } else if let Some(stem) = file_name.strip_suffix(".tfm") {
            tfm_stems.insert(stem);
            if let Some(prefix) = stem.split(['-', '_']).next() {
                if prefix.len() >= 3 {
                    font_prefixes.insert(prefix);
                }
            }
        } else if file_name.ends_with(".pfb") {
            pfb_names.insert(file_name);
        }
    }

    // If Pass 1 was -draftmode, pdftex.map wasn't opened yet; locate it via parent of a system .tfm.
    let resolved_map: PathBuf = if let Some(mp) = map_path {
        PathBuf::from(mp)
    } else {
        let Some(candidate) = find_pdftex_map_near_fls(fls_text) else {
            return false;
        };
        candidate
    };

    let Ok(meta) = fs::metadata(&resolved_map) else {
        return false;
    };
    // Only worth filtering when the upstream pdftex.map is large (>256 KB)
    if meta.len() < 256 * 1024 || tfm_stems.is_empty() {
        return false;
    }

    let Ok(full_map) = fs::read_to_string(&resolved_map) else {
        return false;
    };

    let mut mini = String::with_capacity(64 * 1024);
    let mut kept = 0usize;
    for line in full_map.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('%') {
            continue;
        }
        let first_tok = trimmed.split_ascii_whitespace().next().unwrap_or("");
        let keep = tfm_stems.contains(first_tok)
            || first_tok.starts_with("cm")
            || first_tok.starts_with("eu")
            || first_tok.starts_with("msam")
            || first_tok.starts_with("msbm")
            || first_tok.starts_with("lm")
            || first_tok.starts_with("ec-")
            || first_tok.starts_with("rm-")
            || first_tok
                .split(['-', '_'])
                .next()
                .is_some_and(|p| font_prefixes.contains(p))
            || (!pfb_names.is_empty() && pfb_names.iter().any(|pfb| trimmed.contains(pfb)));
        if keep {
            mini.push_str(trimmed);
            mini.push('\n');
            kept += 1;
        }
    }

    if kept == 0 || mini.len() as u64 >= meta.len() / 2 {
        return false;
    }
    fs::write(output_dir.join("pdftex.map"), mini).is_ok()
}

fn find_pdftex_map_near_fls(fls_text: &str) -> Option<PathBuf> {
    for line in fls_text.lines() {
        let Some(raw) = line.strip_prefix("INPUT ") else {
            continue;
        };
        let p = raw.trim();
        if let Some(idx) = p.find("texmf-dist") {
            let root = Path::new(&p[..idx]);
            let cand = root
                .join("texmf-var")
                .join("fonts")
                .join("map")
                .join("pdftex")
                .join("updmap")
                .join("pdftex.map");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

fn compute_bib_signature(meta_file: &Path, cwd: &Path, is_biber: bool) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    if let Ok(text) = fs::read_to_string(meta_file) {
        if is_biber {
            hasher.update(text.as_bytes());
        } else {
            for line in text.lines() {
                if line.starts_with("\\citation{")
                    || line.starts_with("\\bibdata{")
                    || line.starts_with("\\bibstyle{")
                {
                    hasher.update(line.as_bytes());
                    hasher.update(b"\n");
                }
            }
        }
    }
    if let Ok(entries) = fs::read_dir(cwd) {
        let mut bibs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("bib"))
            })
            .collect();
        bibs.sort();
        for bib in bibs {
            if let Ok(data) = fs::read(&bib) {
                hasher.update(bib.to_string_lossy().as_bytes());
                hasher.update(&data);
            }
        }
    }
    *hasher.finalize().as_bytes()
}

fn capture_snapshot(
    ws: &mut Workspace,
    output_dir: &Path,
    stem: &str,
    cwd: &Path,
    tools: &Toolchain,
    alias_map: &HashMap<PathBuf, PathBuf>,
) -> Result<Vec<u8>, String> {
    let pdf_name = format!("{stem}.pdf");
    let src_pdf = output_dir.join(&pdf_name);
    if !src_pdf.is_file() {
        return Err("The build produced no PDF. Check the root file and compiler.".into());
    }
    let pdf_bytes = fs::read(&src_pdf).map_err(|e| format!("Could not read built PDF: {e}"))?;

    let seq = PREVIEW_SEQ.fetch_add(1, Ordering::Relaxed);
    let preview_dir = ws.scratch.path().join(format!("preview-{seq}"));
    let _ = fs::create_dir_all(&preview_dir);
    let dst_pdf = preview_dir.join(&pdf_name);
    // Copy (never hard-link!) so subsequent failed builds overwriting src_pdf preserve the snapshot.
    fs::write(&dst_pdf, &pdf_bytes)
        .map_err(|e| format!("Could not snapshot built PDF: {e}"))?;

    let mut sync = false;
    let mut synctex_index = None;
    for ext in [".synctex", ".synctex.gz"] {
        let src_sync = output_dir.join(format!("{stem}{ext}"));
        if src_sync.is_file() {
            let dst_sync = preview_dir.join(format!("{stem}{ext}"));
            if ext == ".synctex" {
                if let Ok(sync_bytes) = fs::read(&src_sync) {
                    if fs::write(&dst_sync, &sync_bytes).is_ok() {
                        sync = true;
                        let index =
                            SyncTexIndex::parse_bytes(&sync_bytes, cwd, &ws.root, alias_map);
                        if !index.is_empty() {
                            synctex_index = Some(index);
                        }
                        break;
                    }
                }
            } else if fs::copy(&src_sync, &dst_sync).is_ok() {
                sync = true;
                if let Ok(index) = SyncTexIndex::load(&dst_sync, cwd, &ws.root, alias_map) {
                    if !index.is_empty() {
                        synctex_index = Some(index);
                    }
                }
                break;
            }
        }
    }

    let previous = ws.snapshot.replace(Snapshot {
        pdf: dst_pdf,
        pdf_bytes: pdf_bytes.clone(),
        directory: preview_dir,
        cwd: cwd.to_path_buf(),
        sync,
        synctex_index,
        tools: tools.clone(),
    });
    if let Some(prev) = previous {
        if prev.directory != ws.snapshot.as_ref().unwrap().directory {
            let _ = fs::remove_dir_all(prev.directory);
        }
    }
    Ok(pdf_bytes)
}

fn collect_fls_inputs_from_text(
    fls_text: &str,
    root: &Path,
    cwd: &Path,
    project_root: &Path,
    alias_map: &HashMap<PathBuf, PathBuf>,
) -> Vec<(PathBuf, FileStamp)> {
    let mut paths: HashSet<PathBuf> = HashSet::new();
    paths.insert(root.to_path_buf());
    let mut seen_raw: FxHashMap<&str, ()> = FxHashMap::default();

    if !fls_text.is_empty() {
        for line in fls_text.lines() {
            if let Some(raw) = line.strip_prefix("INPUT ") {
                let raw = raw.trim();
                if seen_raw.insert(raw, ()).is_some() {
                    continue;
                }
                let p = Path::new(raw);
                // Skip absolute system TeX Live paths with zero syscalls!
                if p.is_absolute() && !p.starts_with(project_root) && !alias_map.contains_key(p) {
                    continue;
                }
                let full = if p.is_absolute() {
                    p.to_path_buf()
                } else {
                    cwd.join(p)
                };
                if let Ok(canon) = crate::workspace::canonical_path(&full) {
                    let actual = alias_map.get(&canon).cloned().unwrap_or(canon);
                    if actual.starts_with(project_root) && actual.is_file() {
                        paths.insert(actual);
                    }
                }
            }
        }
    }

    let mut out = Vec::with_capacity(paths.len());
    for p in paths {
        if let Some(stamp) = stamp_file(&p) {
            out.push((p, stamp));
        }
    }
    out
}

fn stamp_file(path: &Path) -> Option<FileStamp> {
    let meta = fs::metadata(path).ok()?;
    let bytes = fs::read(path).ok()?;
    Some(FileStamp {
        len: meta.len(),
        mtime: meta.modified().ok(),
        hash: *blake3::hash(&bytes).as_bytes(),
    })
}

fn inputs_unchanged(inputs: &[(PathBuf, FileStamp)], cached_at: SystemTime) -> bool {
    if inputs.is_empty() {
        return false;
    }
    for (path, prev) in inputs {
        let Ok(meta) = fs::metadata(path) else {
            return false;
        };
        if meta.len() != prev.len {
            return false;
        }
        let cur_mtime = meta.modified().ok();
        // Fast stat-only path when size & mtime match and mtime is safely older than cached_at
        // (avoids reading & hashing every file on unchanged builds while remaining immune to
        // same-tick modifications on coarse-timestamp filesystems).
        if cur_mtime.is_some() && cur_mtime == prev.mtime {
            if let Some(mt) = cur_mtime {
                if cached_at
                    .duration_since(mt)
                    .is_ok_and(|age| age >= Duration::from_millis(20))
                {
                    continue;
                }
            }
        }
        let Ok(bytes) = fs::read(path) else {
            return false;
        };
        if blake3::hash(&bytes).as_bytes() != &prev.hash {
            return false;
        }
    }
    true
}
