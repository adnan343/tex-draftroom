use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
    mpsc::{self, Receiver, Sender},
};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Color32, ColorImage, CornerRadius, FontId, Galley, Id, Key, KeyboardShortcut,
    Layout, Modifiers, RichText, ScrollArea, Sense, Stroke, TextureHandle, TextureOptions, Vec2,
    pos2, vec2,
};

use crate::builder::{BuildResult, Engine};
use crate::full_tex::{FullTexInstaller, FullTexState, InstallPhase};
use crate::icons::{IconKind, icon_button, paint_icon};
use crate::outline::{OutlineItem, extract_outline};
use crate::pdf::{PageMetrics, PdfDocument, RenderedPage};
use crate::starter::{default_new_project_tex, ensure_example_project};
use crate::synctex::ForwardResult;
use crate::syntax::highlight_latex;
use crate::theme::{
    Appearance, Palette, configure_fonts, load_appearance, save_appearance, user_data_dir,
};
use crate::ui_git::SourceControlPanel;
use crate::workspace::{
    Diagnostic, ProjectFile, TexOptions, ToolchainSource, Workspace, WorkspaceDescription,
    is_tex_source, system_has_full_tex, tex_platform, toolchain,
};

struct CachedGalley {
    revision: u64,
    wrap_bits: u32,
    dark: bool,
    is_latex: bool,
    galley: Arc<Galley>,
}

struct Buffer {
    text: String,
    saved: String,
    dirty: bool,
    revision: u64,
    outline_rev: u64,
    outline: Vec<OutlineItem>,
    gutter_lines: usize,
    gutter_digits: usize,
    gutter_text: String,
    cached_layout: Option<CachedGalley>,
    cursor_cache: (u64, usize),
    cursor_line: usize,
    cursor_col: usize,
}

impl Buffer {
    fn new(text: String) -> Self {
        let outline = extract_outline(&text);
        let line_count = memchr::memchr_iter(b'\n', text.as_bytes()).count() + 1;
        let (gutter_digits, gutter_text) = build_gutter(line_count);
        Self {
            saved: text.clone(),
            text,
            dirty: false,
            revision: 1,
            outline_rev: 1,
            outline,
            gutter_lines: line_count,
            gutter_digits,
            gutter_text,
            cached_layout: None,
            cursor_cache: (0, 0),
            cursor_line: 1,
            cursor_col: 1,
        }
    }

    #[inline]
    fn is_dirty(&self) -> bool {
        self.dirty
    }

    fn mark_changed(&mut self) {
        self.revision += 1;
        self.dirty = self.text != self.saved;
        let line_count = memchr::memchr_iter(b'\n', self.text.as_bytes()).count() + 1;
        if line_count != self.gutter_lines {
            self.gutter_lines = line_count;
            let (digits, text) = build_gutter(line_count);
            self.gutter_digits = digits;
            self.gutter_text = text;
        }
    }

    fn mark_saved(&mut self, saved_text: String) {
        self.saved = saved_text;
        self.dirty = self.text != self.saved;
    }

    fn update_cursor(&mut self, char_idx: usize) {
        if self.cursor_cache == (self.revision, char_idx) {
            return;
        }
        let (l, c) = char_index_to_line_col(&self.text, char_idx);
        self.cursor_line = l;
        self.cursor_col = c;
        self.cursor_cache = (self.revision, char_idx);
    }

    fn outline(&mut self) -> &[OutlineItem] {
        if self.outline_rev != self.revision {
            self.outline = extract_outline(&self.text);
            self.outline_rev = self.revision;
        }
        &self.outline
    }
}

fn build_gutter(line_count: usize) -> (usize, String) {
    let digits = line_count.to_string().len().max(3);
    let mut gutter = String::with_capacity(line_count * (digits + 1));
    for n in 1..=line_count {
        let _ = writeln!(gutter, "{n:>digits$}");
    }
    (digits, gutter)
}

enum BuildStatusKind {
    Ready,
    Working,
    Ok,
    Error,
}

struct PdfRenderJob {
    doc_id: u64,
    page_index: usize,
    scale: f32,
}

struct PdfRenderDone {
    doc_id: u64,
    result: Result<RenderedPage, String>,
}

struct SyncMark {
    page: usize,
    x: f64,
    y: f64,
}

enum NameDialogMode {
    NewProject,
    NewFile,
}

pub struct DraftroomApp {
    user_data: PathBuf,
    tex_options: TexOptions,
    appearance: Appearance,
    palette: Palette,
    applied_dark: Option<bool>,

    workspace: Arc<Mutex<Option<Workspace>>>,
    project: Option<WorkspaceDescription>,
    active_file: Option<String>,
    root_file: Option<String>,
    engine: Engine,
    build_on_save: bool,
    buffers: HashMap<String, Buffer>,
    tab_order: Vec<String>,
    collapsed_dirs: HashSet<String>,
    file_tree: FileTreeNode,

    // Toolchain & Full TeX Live
    can_build: bool,
    tool_source: Option<ToolchainSource>,
    system_full_tex: bool,
    system_full_tex_rx: Option<Receiver<bool>>,
    full_tex: Arc<FullTexInstaller>,
    full_tex_state: Arc<Mutex<FullTexState>>,
    show_full_tex_offer: bool,

    // Build & diagnostics state
    building: bool,
    queued_build: bool,
    build_rx: Option<Receiver<Result<BuildResult, String>>>,
    build_status_kind: BuildStatusKind,
    build_status_text: String,
    build_log: String,
    diagnostics: Vec<Diagnostic>,
    show_log: bool,

    // Editor UX state
    sidebar_visible: bool,
    editor_share: f32,
    find_open: bool,
    find_query: String,
    pending_jump_line: Option<usize>,

    // PDF preview state (pure-Rust hayro + GPU texture cache + worker pool)
    pdf_doc: Option<Arc<PdfDocument>>,
    pdf_doc_id: u64,
    latest_pdf_doc_id: Arc<AtomicU64>,
    pdf_metrics: Vec<PageMetrics>,
    pdf_textures: HashMap<(usize, u32), TextureHandle>,
    pdf_in_flight: HashSet<(usize, u32)>,
    pdf_tx: Sender<(Arc<PdfDocument>, PdfRenderJob)>,
    pdf_rx: Receiver<PdfRenderDone>,
    pdf_zoom: f32,
    pdf_current_page: usize,
    pdf_sync_available: bool,
    pdf_scroll_target_page: Option<usize>,
    sync_mark: Option<SyncMark>,

    // Dialogs & notices
    show_settings: bool,
    name_dialog: Option<(NameDialogMode, String)>,
    trust_dialog: Option<PathBuf>,
    discard_tab_dialog: Option<String>,
    git_panel: SourceControlPanel,
    notice: Option<(String, Instant)>,
}

impl DraftroomApp {
    pub fn new(cc: &eframe::CreationContext<'_>, bundle_dir: Option<PathBuf>) -> Self {
        configure_fonts(&cc.egui_ctx, bundle_dir.as_deref());
        let user_data = user_data_dir();
        let appearance = load_appearance(&user_data);
        let system_dark = cc.egui_ctx.global_style().visuals.dark_mode;
        let palette = Palette::for_appearance(appearance, system_dark);
        palette.apply(&cc.egui_ctx);

        let tex_options = TexOptions {
            bundle: bundle_dir,
            cache: Some(user_data.join("texlive").join(env!("CARGO_PKG_VERSION"))),
            managed: Some(
                user_data
                    .join("managed-texlive")
                    .join("2026")
                    .join("texlive"),
            ),
        };

        let tools = toolchain(&tex_options);
        let can_build = tools.can_build();
        let tool_source = tools.source;

        // Probe Full TeX Live asynchronously so startup never blocks the first window frame
        // on spawning `kpsewhich` or scanning `texlive.tlpdb`.
        let (ft_probe_tx, ft_probe_rx) = mpsc::channel();
        {
            let tools_probe = tools.clone();
            let ctx_probe = cc.egui_ctx.clone();
            thread::spawn(move || {
                let has_full = system_has_full_tex(&tools_probe);
                let _ = ft_probe_tx.send(has_full);
                ctx_probe.request_repaint();
            });
        }

        let full_tex_state = Arc::new(Mutex::new(FullTexState::default()));
        let fts_clone = full_tex_state.clone();
        let ctx_clone = cc.egui_ctx.clone();
        let full_tex = Arc::new(FullTexInstaller::new(
            tex_options.bundle.clone(),
            tex_options.managed.clone().unwrap(),
            move |st| {
                *fts_clone.lock().unwrap() = st;
                ctx_clone.request_repaint();
            },
        ));

        // Multi-threaded PDF rasterization worker pool with stale-job skipping
        let (pdf_tx, job_rx) = mpsc::channel::<(Arc<PdfDocument>, PdfRenderJob)>();
        let (done_tx, pdf_rx) = mpsc::channel::<PdfRenderDone>();
        let shared_job_rx = Arc::new(Mutex::new(job_rx));
        let latest_pdf_doc_id = Arc::new(AtomicU64::new(0));
        let worker_count = thread::available_parallelism()
            .map(|n| n.get().clamp(2, 4))
            .unwrap_or(2);
        for _ in 0..worker_count {
            let rx = shared_job_rx.clone();
            let tx = done_tx.clone();
            let ctx_pdf = cc.egui_ctx.clone();
            let latest_id = latest_pdf_doc_id.clone();
            thread::spawn(move || {
                loop {
                    let next = {
                        let guard = rx.lock().unwrap();
                        guard.recv()
                    };
                    let Ok((doc, job)) = next else { break };
                    // Immediately drop stale render jobs from superseded builds
                    if job.doc_id != latest_id.load(Ordering::Relaxed) {
                        continue;
                    }
                    let result = doc.render_page(job.page_index, job.scale);
                    if job.doc_id == latest_id.load(Ordering::Relaxed) {
                        let _ = tx.send(PdfRenderDone {
                            doc_id: job.doc_id,
                            result,
                        });
                        ctx_pdf.request_repaint();
                    }
                }
            });
        }

        let mut app = Self {
            user_data,
            tex_options,
            appearance,
            palette,
            applied_dark: Some(palette.dark),

            workspace: Arc::new(Mutex::new(None)),
            project: None,
            active_file: None,
            root_file: None,
            engine: Engine::Pdf,
            build_on_save: true,
            buffers: HashMap::new(),
            tab_order: Vec::new(),
            collapsed_dirs: HashSet::new(),
            file_tree: FileTreeNode::default(),

            can_build,
            tool_source,
            system_full_tex: false,
            system_full_tex_rx: Some(ft_probe_rx),
            full_tex,
            full_tex_state,
            show_full_tex_offer: false,

            building: false,
            queued_build: false,
            build_rx: None,
            build_status_kind: if can_build {
                BuildStatusKind::Ready
            } else {
                BuildStatusKind::Error
            },
            build_status_text: if can_build {
                "Ready to build".into()
            } else {
                "Install TeX Live to build".into()
            },
            build_log: String::new(),
            diagnostics: Vec::new(),
            show_log: false,

            sidebar_visible: true,
            editor_share: 0.49,
            find_open: false,
            find_query: String::new(),
            pending_jump_line: None,

            pdf_doc: None,
            pdf_doc_id: 0,
            latest_pdf_doc_id,
            pdf_metrics: Vec::new(),
            pdf_textures: HashMap::new(),
            pdf_in_flight: HashSet::new(),
            pdf_tx,
            pdf_rx,
            pdf_zoom: 1.0,
            pdf_current_page: 1,
            pdf_sync_available: false,
            pdf_scroll_target_page: None,
            sync_mark: None,

            show_settings: false,
            name_dialog: None,
            trust_dialog: None,
            discard_tab_dialog: None,
            git_panel: SourceControlPanel::default(),
            notice: None,
        };

        // Open Field Notes starter example on launch and compile immediately
        match ensure_example_project(&app.user_data) {
            Ok(dir) => {
                app.activate_folder(&cc.egui_ctx, dir, true);
            }
            Err(e) => app.notify(format!("Could not prepare Field Notes: {e}")),
        }

        app
    }

    fn rebuild_file_tree(&mut self) {
        self.file_tree = match &self.project {
            Some(proj) => build_file_tree(&proj.files, self.root_file.as_deref()),
            None => FileTreeNode::default(),
        };
    }

    fn maybe_offer_full_tex(&mut self) {
        if self.tex_options.bundle.is_some()
            && tex_platform().is_some()
            && self.tool_source != Some(ToolchainSource::Managed)
            && !self.system_full_tex
        {
            let marker = self.user_data.join("full-tex-offered");
            if !marker.exists() {
                let _ = fs::create_dir_all(&self.user_data);
                let _ = fs::write(&marker, b"");
                self.show_full_tex_offer = true;
            }
        }
    }

    fn notify(&mut self, msg: impl Into<String>) {
        self.notice = Some((msg.into(), Instant::now()));
    }

    fn has_unsaved(&self) -> bool {
        self.buffers.values().any(Buffer::is_dirty)
    }

    fn refresh_tools(&mut self) {
        let tools = toolchain(&self.tex_options);
        self.can_build = tools.can_build();
        self.tool_source = tools.source;
        self.system_full_tex = system_has_full_tex(&tools);
    }

    fn activate_folder(&mut self, ctx: &egui::Context, folder: PathBuf, build_on_open: bool) {
        if self.building || self.git_panel.running {
            self.notify("Wait for the current operation to finish.");
            return;
        }
        match Workspace::open(&folder, self.tex_options.clone()) {
            Ok(ws) => match ws.describe() {
                Ok(desc) => {
                    self.clear_preview();
                    self.buffers.clear();
                    self.tab_order.clear();
                    self.collapsed_dirs.clear();
                    self.active_file = None;
                    self.root_file = desc.main.clone();
                    self.engine = desc.default_engine;
                    self.build_on_save = true;
                    self.show_log = false;
                    self.build_log.clear();
                    self.diagnostics.clear();
                    self.build_status_kind = if self.can_build {
                        BuildStatusKind::Ready
                    } else {
                        BuildStatusKind::Error
                    };
                    self.build_status_text = if self.can_build {
                        "Ready to build".into()
                    } else {
                        "Install TeX Live to build".into()
                    };
                    self.git_panel.reset(Some(desc.root.clone()));
                    let initial_file = self.root_file.clone().or_else(|| {
                        desc.files
                            .iter()
                            .find(|f| f.editable)
                            .map(|f| f.path.clone())
                    });
                    self.project = Some(desc);
                    self.rebuild_file_tree();
                    *self.workspace.lock().unwrap() = Some(ws);
                    if let Some(f) = initial_file {
                        self.open_file(&f, None);
                    }
                    if build_on_open && self.can_build && self.root_file.is_some() {
                        self.start_compile(ctx);
                    }
                }
                Err(e) => self.notify(e),
            },
            Err(e) => self.notify(e),
        }
    }

    fn reconcile_project_files(&mut self) {
        self.clear_preview();
        let refresh_res = {
            let mut guard = self.workspace.lock().unwrap();
            guard.as_mut().map(Workspace::refresh)
        };
        let next = match refresh_res {
            Some(Ok(d)) => d,
            Some(Err(e)) => {
                self.notify(e);
                return;
            }
            None => return,
        };
        let available: HashSet<String> = next
            .files
            .iter()
            .filter(|f| f.editable)
            .map(|f| f.path.clone())
            .collect();

        let keys: Vec<String> = self.buffers.keys().cloned().collect();
        for key in keys {
            if self.buffers.get(&key).is_some_and(Buffer::is_dirty) {
                continue;
            }
            if !available.contains(&key) {
                self.buffers.remove(&key);
                self.tab_order.retain(|t| t != &key);
                continue;
            }
            let disk_text = {
                let guard = self.workspace.lock().unwrap();
                guard.as_ref().and_then(|ws| ws.read(&key).ok())
            };
            if let Some(saved) = disk_text {
                if let Some(buf) = self.buffers.get_mut(&key) {
                    if buf.saved != saved {
                        *buf = Buffer::new(saved);
                    }
                }
            }
        }
        if let Some(prev) = &self.project {
            if self.engine == prev.default_engine {
                self.engine = next.default_engine;
            }
        }
        if !self
            .root_file
            .as_ref()
            .is_some_and(|r| available.contains(r))
        {
            self.root_file = next.main.clone();
        }
        self.project = Some(next);
        self.rebuild_file_tree();
        if self
            .active_file
            .as_ref()
            .is_none_or(|a| !self.buffers.contains_key(a))
        {
            self.active_file = None;
            let next_file = self
                .root_file
                .clone()
                .or_else(|| self.tab_order.first().cloned())
                .or_else(|| available.iter().next().cloned());
            if let Some(f) = next_file {
                self.open_file(&f, None);
            }
        }
    }

    fn open_file(&mut self, path: &str, line: Option<usize>) {
        if !self.buffers.contains_key(path) {
            let content = {
                let guard = self.workspace.lock().unwrap();
                let Some(ws) = guard.as_ref() else { return };
                ws.read(path)
            };
            match content {
                Ok(text) => {
                    self.buffers.insert(path.to_string(), Buffer::new(text));
                    if !self.tab_order.iter().any(|t| t == path) {
                        self.tab_order.push(path.to_string());
                    }
                }
                Err(e) => {
                    self.notify(e);
                    return;
                }
            }
        }
        self.active_file = Some(path.to_string());
        if let Some(l) = line {
            self.pending_jump_line = Some(l);
            if let Some(buf) = self.buffers.get_mut(path) {
                buf.cursor_line = l;
                buf.cursor_col = 1;
            }
        }
    }

    fn close_tab(&mut self, file: &str, force: bool) {
        if !force && self.buffers.get(file).is_some_and(Buffer::is_dirty) {
            self.discard_tab_dialog = Some(file.to_string());
            return;
        }
        self.buffers.remove(file);
        self.tab_order.retain(|t| t != file);
        if self.active_file.as_deref() == Some(file) {
            self.active_file = self.tab_order.last().cloned();
        }
    }

    fn save_buffer(&mut self, file: &str) -> Result<bool, String> {
        let Some(buf) = self.buffers.get(file) else {
            return Ok(false);
        };
        if !buf.is_dirty() {
            return Ok(false);
        }
        let text = buf.text.clone();
        let expected = buf.saved.clone();
        {
            let guard = self.workspace.lock().unwrap();
            let ws = guard.as_ref().ok_or("Open a project first.")?;
            ws.save(file, &text, Some(&expected))?;
        }
        if let Some(buf) = self.buffers.get_mut(file) {
            buf.mark_saved(text);
        }
        Ok(true)
    }

    fn save_current(&mut self, ctx: &egui::Context) {
        let Some(file) = self.active_file.clone() else {
            return;
        };
        match self.save_buffer(&file) {
            Ok(true) => {
                if self.build_on_save && self.can_build && self.root_file.is_some() {
                    self.start_compile(ctx);
                } else {
                    self.notify("Source saved.");
                }
            }
            Ok(false) => {}
            Err(e) => self.notify(e),
        }
    }

    fn start_compile(&mut self, ctx: &egui::Context) {
        if self.building {
            self.queued_build = true;
            return;
        }
        let Some(root_file) = self.root_file.clone() else {
            return;
        };
        if !self.can_build {
            return;
        }
        // Save all open dirty buffers first
        let open_files: Vec<String> = self.buffers.keys().cloned().collect();
        for f in open_files {
            if let Err(e) = self.save_buffer(&f) {
                self.notify(e);
                return;
            }
        }

        self.building = true;
        self.build_status_kind = BuildStatusKind::Working;
        let label = Path::new(&root_file)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&root_file);
        self.build_status_text = format!("Building {label}…");

        let ws_arc = self.workspace.clone();
        let engine = self.engine;
        let (tx, rx) = mpsc::channel();
        self.build_rx = Some(rx);
        let ctx = ctx.clone();

        thread::spawn(move || {
            let result = {
                let mut guard = ws_arc.lock().unwrap();
                match guard.as_mut() {
                    Some(ws) => ws.build(&root_file, engine),
                    None => Err("Open a project first.".into()),
                }
            };
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    fn clear_preview(&mut self) {
        self.pdf_doc = None;
        self.pdf_doc_id += 1;
        self.latest_pdf_doc_id.store(self.pdf_doc_id, Ordering::Relaxed);
        self.pdf_metrics.clear();
        self.pdf_textures.clear();
        self.pdf_in_flight.clear();
        self.pdf_current_page = 1;
        self.pdf_zoom = 1.0;
        self.pdf_sync_available = false;
        self.sync_mark = None;
    }

    fn load_pdf(&mut self, bytes: Vec<u8>, sync: bool) -> Result<(), String> {
        let doc = Arc::new(PdfDocument::from_bytes(bytes)?);
        self.pdf_doc_id += 1;
        self.latest_pdf_doc_id.store(self.pdf_doc_id, Ordering::Relaxed);
        self.pdf_metrics = doc.all_metrics().to_vec();
        self.pdf_current_page = self.pdf_current_page.clamp(1, doc.num_pages());
        self.pdf_textures.clear();
        self.pdf_in_flight.clear();
        self.pdf_sync_available = sync;
        self.pdf_doc = Some(doc);
        Ok(())
    }

    fn forward_jump(&mut self) {
        let Some(file) = self.active_file.clone() else {
            return;
        };
        if !self.pdf_sync_available || self.building {
            return;
        }
        let (line, col) = self
            .buffers
            .get(&file)
            .map(|b| (b.cursor_line, b.cursor_col))
            .unwrap_or((1, 1));
        let res = {
            let guard = self.workspace.lock().unwrap();
            guard
                .as_ref()
                .ok_or_else(|| "Open a project first.".to_string())
                .and_then(|ws| ws.forward(&file, line, col))
        };
        match res {
            Ok(ForwardResult { page, x, y }) => {
                self.sync_mark = Some(SyncMark { page, x, y });
                self.pdf_current_page = page;
                self.pdf_scroll_target_page = Some(page);
            }
            Err(e) => self.notify(e),
        }
    }

    fn inverse_jump(&mut self, page: usize, x: f64, y: f64) {
        if self.building || !self.pdf_sync_available {
            return;
        }
        let res = {
            let guard = self.workspace.lock().unwrap();
            guard
                .as_ref()
                .ok_or_else(|| "Open a project first.".to_string())
                .and_then(|ws| ws.inverse(page, x, y))
        };
        match res {
            Ok(hit) => {
                self.open_file(&hit.file, Some(hit.line));
            }
            Err(e) => self.notify(e),
        }
    }

    fn poll_background(&mut self, ctx: &egui::Context) {
        // 1. Poll build result
        let mut completed_build = None;
        if let Some(rx) = &self.build_rx {
            if let Ok(res) = rx.try_recv() {
                completed_build = Some(res);
            }
        }
        if let Some(res) = completed_build {
            self.build_rx = None;
            self.building = false;
            match res {
                Ok(build) => {
                    self.build_log = build.log;
                    self.diagnostics = build.issues;
                    if build.ok {
                        if let Some(bytes) = build.pdf {
                            match self.load_pdf(bytes, build.sync) {
                                Ok(()) => {
                                    let pages = self.pdf_metrics.len();
                                    let unit = if pages == 1 { "page" } else { "pages" };
                                    self.build_status_kind = BuildStatusKind::Ok;
                                    self.build_status_text = if build.cached {
                                        format!(
                                            "Up to date ({:.2} ms) · {pages} {unit}",
                                            build.seconds * 1000.0
                                        )
                                    } else {
                                        format!(
                                            "Built in {:.2} s · {pages} {unit}",
                                            build.seconds
                                        )
                                    };
                                }
                                Err(e) => {
                                    self.build_status_kind = BuildStatusKind::Error;
                                    self.build_status_text = "PDF preview error".into();
                                    self.notify(e);
                                }
                            }
                        }
                    } else {
                        self.build_status_kind = BuildStatusKind::Error;
                        self.build_status_text = if !self.diagnostics.is_empty() {
                            format!(
                                "Build failed · {} source issue(s)",
                                self.diagnostics.len()
                            )
                        } else {
                            "Build failed".into()
                        };
                        self.show_log = true;
                    }
                }
                Err(e) => {
                    self.build_status_kind = BuildStatusKind::Error;
                    self.build_status_text = "Build failed".into();
                    self.build_log = e.clone();
                    self.diagnostics.clear();
                    self.show_log = true;
                    self.notify(e);
                }
            }
            if self.queued_build {
                self.queued_build = false;
                self.start_compile(ctx);
            }
        }

        // 2. Poll rendered PDF page textures
        while let Ok(done) = self.pdf_rx.try_recv() {
            if done.doc_id != self.pdf_doc_id {
                continue;
            }
            if let Ok(rendered) = done.result {
                let key = (rendered.page_index, rendered.scale_key);
                self.pdf_in_flight.remove(&key);
                let color_image = ColorImage::from_rgba_unmultiplied(
                    [rendered.width, rendered.height],
                    &rendered.rgba,
                );
                let handle = ctx.load_texture(
                    format!("pdf_{}_{}_{}", done.doc_id, rendered.page_index, rendered.scale_key),
                    color_image,
                    TextureOptions::LINEAR,
                );
                // Keep LRU cache bounded (max 12 rendered pages in VRAM)
                if self.pdf_textures.len() >= 12 {
                    if let Some(evict) = self
                        .pdf_textures
                        .keys()
                        .copied()
                        .max_by_key(|(idx, _)| idx.abs_diff(self.pdf_current_page.saturating_sub(1)))
                    {
                        self.pdf_textures.remove(&evict);
                    }
                }
                self.pdf_textures.insert(key, handle);
            }
        }

        // 3. Poll async system Full TeX Live detection & Full TeX completion
        if let Some(rx) = &self.system_full_tex_rx {
            if let Ok(has_full) = rx.try_recv() {
                self.system_full_tex = has_full;
                self.system_full_tex_rx = None;
                self.maybe_offer_full_tex();
            }
        }
        let ft_phase = self.full_tex_state.lock().unwrap().phase.clone();
        if ft_phase == InstallPhase::Complete && self.tool_source != Some(ToolchainSource::Managed) {
            self.refresh_tools();
            self.notify("Full TeX Live is ready.");
        }

        // 4. Poll Git panel
        if self.git_panel.poll(ctx) {
            self.reconcile_project_files();
        }

        // 5. Auto-expire toast notice
        if let Some((_, shown)) = &self.notice {
            if shown.elapsed() >= Duration::from_secs(5) {
                self.notice = None;
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.show_settings || self.name_dialog.is_some() || self.git_panel.open {
            return;
        }
        let save_sc = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
        let compile_sc = KeyboardShortcut::new(Modifiers::COMMAND, Key::Enter);
        let forward_sc = KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::ALT, Key::J);
        let open_sc = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
        let find_sc = KeyboardShortcut::new(Modifiers::COMMAND, Key::F);
        let sidebar_sc = KeyboardShortcut::new(Modifiers::COMMAND, Key::B);

        if ctx.input_mut(|i| i.consume_shortcut(&save_sc)) {
            self.save_current(ctx);
        } else if ctx.input_mut(|i| i.consume_shortcut(&compile_sc)) {
            self.start_compile(ctx);
        } else if ctx.input_mut(|i| i.consume_shortcut(&forward_sc)) {
            self.forward_jump();
        } else if ctx.input_mut(|i| i.consume_shortcut(&open_sc)) {
            self.pick_and_open_folder();
        } else if ctx.input_mut(|i| i.consume_shortcut(&find_sc)) {
            self.find_open = !self.find_open;
        } else if ctx.input_mut(|i| i.consume_shortcut(&sidebar_sc)) {
            self.sidebar_visible = !self.sidebar_visible;
        }
    }

    fn pick_and_open_folder(&mut self) {
        if self.building {
            return;
        }
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Open a LaTeX project")
            .pick_folder()
        {
            self.trust_dialog = Some(folder);
        }
    }

    fn set_appearance(&mut self, ctx: &egui::Context, next: Appearance) {
        self.appearance = next;
        let _ = save_appearance(&self.user_data, next);
        let sys_dark = matches!(ctx.system_theme(), Some(egui::Theme::Dark));
        self.palette = Palette::for_appearance(next, sys_dark);
        self.palette.apply(ctx);
        self.applied_dark = Some(self.palette.dark);
    }

    fn render_topbar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let p = self.palette;
        egui::Frame::new()
            .fill(p.surface)
            .inner_margin(egui::Margin::symmetric(16, 10))
            .stroke(Stroke::new(1.0, p.line))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Brand badge
                    let (badge_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                    ui.painter().rect_filled(badge_rect, 7.0, p.green);
                    ui.painter().text(
                        badge_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "TeX",
                        FontId::proportional(13.5),
                        p.on_green,
                    );
                    ui.label(
                        RichText::new("Draftroom")
                            .size(21.0)
                            .strong()
                            .color(p.ink),
                    );

                    ui.add_space(16.0);
                    let busy = self.building || self.git_panel.running;

                    if ui
                        .add_enabled(
                            !busy,
                            egui::Button::new("Open folder")
                                .fill(p.editor)
                                .stroke(Stroke::new(1.0, p.line)),
                        )
                        .clicked()
                    {
                        self.pick_and_open_folder();
                    }
                    if ui
                        .add_enabled(!busy, egui::Button::new("New project"))
                        .clicked()
                    {
                        self.name_dialog = Some((NameDialogMode::NewProject, String::new()));
                    }
                    if ui
                        .add_enabled(
                            !busy && self.project.is_some(),
                            egui::Button::new("Source Control"),
                        )
                        .clicked()
                    {
                        if let Some(proj) = &self.project {
                            self.git_panel
                                .open_panel(ctx, proj.root.clone(), self.has_unsaved());
                        }
                    }

                    // Right-aligned controls
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let can_compile =
                            !self.building && self.can_build && self.root_file.is_some();
                        let compile_label = if self.building {
                            "Compiling…"
                        } else {
                            "Compile"
                        };
                        let compile_btn = egui::Button::new(
                            RichText::new(format!("▶  {compile_label}"))
                                .strong()
                                .color(p.on_green),
                        )
                        .fill(p.green)
                        .corner_radius(CornerRadius::same(6));
                        if ui
                            .add_enabled(can_compile, compile_btn)
                            .on_hover_text("Build PDF (Ctrl+Enter)")
                            .clicked()
                        {
                            self.start_compile(ctx);
                        }

                        if icon_button(ui, IconKind::Sliders, "Build settings", 30.0, p.ink)
                            .clicked()
                        {
                            self.show_settings = true;
                        }

                        // Appearance selector menu
                        let theme_icon = match self.appearance {
                            Appearance::System => IconKind::Monitor,
                            Appearance::Light => IconKind::Sun,
                            Appearance::Dark => IconKind::Moon,
                        };
                        let app_resp = icon_button(
                            ui,
                            theme_icon,
                            &format!("Appearance: {} (click to cycle)", self.appearance.label()),
                            30.0,
                            p.ink,
                        );
                        if app_resp.clicked() {
                            let next = match self.appearance {
                                Appearance::System => Appearance::Light,
                                Appearance::Light => Appearance::Dark,
                                Appearance::Dark => Appearance::System,
                            };
                            self.set_appearance(ctx, next);
                        }

                        if icon_button(
                            ui,
                            IconKind::Panel,
                            "Toggle project sidebar (Ctrl+B)",
                            30.0,
                            p.ink,
                        )
                        .clicked()
                        {
                            self.sidebar_visible = !self.sidebar_visible;
                        }
                    });
                });
            });
    }

    fn render_sidebar(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        egui::Frame::new()
            .fill(p.sidebar)
            .inner_margin(egui::Margin::symmetric(12, 12))
            .show(ui, |ui| {
                // Project heading
                let proj_name = self
                    .project
                    .as_ref()
                    .map(|pr| pr.name.as_str())
                    .unwrap_or("Project");
                let root_label = self
                    .root_file
                    .as_deref()
                    .unwrap_or("Choose a root document");
                ui.label(RichText::new(proj_name).size(18.0).strong().color(p.ink));
                ui.label(RichText::new(root_label).size(11.0).color(p.muted));
                ui.add_space(10.0);

                // Files section header
                ui.horizontal(|ui| {
                    ui.label(RichText::new("FILES").size(10.5).strong().color(p.muted));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, IconKind::FilePlus, "New file", 24.0, p.muted).clicked()
                            && self.project.is_some()
                        {
                            self.name_dialog = Some((NameDialogMode::NewFile, String::new()));
                        }
                    });
                });

                let mut clicked_file: Option<(String, bool)> = None;
                let files_height = (ui.available_height() * 0.48).max(120.0);
                ScrollArea::vertical()
                    .id_salt("sidebar_files")
                    .max_height(files_height)
                    .show(ui, |ui| {
                        if self.project.is_some() {
                            render_file_tree_node(
                                ui,
                                &self.file_tree,
                                self.active_file.as_deref(),
                                &mut self.collapsed_dirs,
                                &p,
                                &mut clicked_file,
                            );
                        }
                    });

                if let Some((path, editable)) = clicked_file {
                    if editable {
                        self.open_file(&path, None);
                    } else {
                        self.open_external_asset(&path);
                    }
                }

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);
                ui.label(RichText::new("OUTLINE").size(10.5).strong().color(p.muted));

                let mut jump_outline: Option<usize> = None;
                let outline_height = (ui.available_height() - 34.0).max(80.0);
                ScrollArea::vertical()
                    .id_salt("sidebar_outline")
                    .max_height(outline_height)
                    .show(ui, |ui| {
                        if let Some(active) = self.active_file.as_deref() {
                            if let Some(buf) = self.buffers.get_mut(active) {
                                for item in buf.outline() {
                                    let indent = if item.nested { 14.0 } else { 0.0 };
                                    ui.horizontal(|ui| {
                                        ui.add_space(indent);
                                        ui.label(
                                            RichText::new(item.index_label.as_ref())
                                                .monospace()
                                                .size(10.5)
                                                .color(p.muted),
                                        );
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(&item.title)
                                                        .size(12.0)
                                                        .color(p.muted),
                                                )
                                                .frame(false),
                                            )
                                            .clicked()
                                        {
                                            jump_outline = Some(item.line);
                                        }
                                    });
                                }
                            }
                        }
                    });

                if let Some(line) = jump_outline {
                    if let Some(active) = self.active_file.clone() {
                        self.open_file(&active, Some(line));
                    }
                }

                // Bottom toolchain indicator
                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    ui.horizontal(|ui| {
                        let dot_color = if self.can_build { p.success } else { p.error };
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 3.5, dot_color);
                        let label = match self.tool_source {
                            Some(ToolchainSource::Bundled) => "Bundled LaTeX ready",
                            Some(ToolchainSource::Managed) => "Full TeX Live ready",
                            Some(ToolchainSource::System) => "TeX toolchain ready",
                            None => "TeX Live required",
                        };
                        ui.label(RichText::new(label).size(11.0).color(p.muted));
                    });
                });
            });
    }

    fn render_editor_pane(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let p = self.palette;

        // Editor tab bar header
        egui::Frame::new()
            .fill(p.surface)
            .inner_margin(egui::Margin::symmetric(8, 6))
            .stroke(Stroke::new(1.0, p.line))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let mut select_tab: Option<String> = None;
                    let mut close_tab_req: Option<String> = None;

                    ScrollArea::horizontal()
                        .id_salt("editor_tabs")
                        .max_width((ui.available_width() - 78.0).max(80.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                for file in &self.tab_order {
                                    let is_active = self.active_file.as_deref() == Some(file.as_str());
                                    let dirty = self.buffers.get(file).is_some_and(Buffer::is_dirty);
                                    let base = Path::new(file)
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or(file);
                                    let bg = if is_active { p.green_soft } else { Color32::TRANSPARENT };
                                    let fg = if is_active { p.active_ink } else { p.ink };
                                    egui::Frame::new()
                                        .fill(bg)
                                        .corner_radius(CornerRadius::same(5))
                                        .inner_margin(egui::Margin::symmetric(7, 3))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                let title = if dirty {
                                                    format!("{base} ●")
                                                } else {
                                                    base.to_string()
                                                };
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new(title).size(12.5).color(fg),
                                                        )
                                                        .frame(false),
                                                    )
                                                    .on_hover_text(file)
                                                    .clicked()
                                                {
                                                    select_tab = Some(file.clone());
                                                }
                                                if icon_button(
                                                    ui,
                                                    IconKind::Close,
                                                    &format!("Close {base}"),
                                                    18.0,
                                                    p.muted,
                                                )
                                                .clicked()
                                                {
                                                    close_tab_req = Some(file.clone());
                                                }
                                            });
                                        });
                                }
                            });
                        });

                    if let Some(f) = select_tab {
                        self.open_file(&f, None);
                    }
                    if let Some(f) = close_tab_req {
                        self.close_tab(&f, false);
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let can_fwd =
                            self.active_file.is_some() && self.pdf_sync_available && !self.building;
                        ui.add_enabled_ui(can_fwd, |ui| {
                            if icon_button(
                                ui,
                                IconKind::ArrowRight,
                                "Jump to PDF (Ctrl+Alt+J)",
                                28.0,
                                p.ink,
                            )
                            .clicked()
                            {
                                self.forward_jump();
                            }
                        });
                        ui.add_enabled_ui(self.active_file.is_some(), |ui| {
                            if icon_button(ui, IconKind::Save, "Save source (Ctrl+S)", 28.0, p.ink)
                                .clicked()
                            {
                                self.save_current(ctx);
                            }
                        });
                    });
                });
            });

        // Optional inline Find bar
        if self.find_open {
            egui::Frame::new()
                .fill(p.sidebar)
                .inner_margin(egui::Margin::symmetric(10, 5))
                .stroke(Stroke::new(1.0, p.line))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Find:").size(12.0).color(p.muted));
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.find_query)
                                .hint_text("Search in active file")
                                .desired_width(220.0),
                        );
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            self.find_next();
                        }
                        if ui.button("Next").clicked() {
                            self.find_next();
                        }
                        if ui.button("Close").clicked() {
                            self.find_open = false;
                        }
                    });
                });
        }

        // Source code area + optional Build Output log panel at bottom
        let log_height = if self.show_log {
            (ui.available_height() * 0.32).clamp(110.0, 240.0)
        } else {
            0.0
        };
        let editor_height = (ui.available_height() - log_height).max(80.0);

        egui::Frame::new()
            .fill(p.editor)
            .inner_margin(egui::Margin::symmetric(6, 6))
            .show(ui, |ui| {
                ui.allocate_ui(Vec2::new(ui.available_width(), editor_height - 12.0), |ui| {
                    let Some(active) = self.active_file.clone() else {
                        ui.centered_and_justified(|ui| {
                            ui.label(RichText::new("Open a source file").color(p.muted));
                        });
                        return;
                    };
                    let is_latex = is_tex_source(&active)
                        || Path::new(&active)
                            .extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| {
                                matches!(
                                    e.to_ascii_lowercase().as_str(),
                                    "cls" | "sty" | "tikz" | "bib" | "bst"
                                )
                            });

                    if let Some(buf) = self.buffers.get_mut(&active) {
                        let font_size = 13.5;
                        let gutter_width = (buf.gutter_digits as f32) * 8.5 + 14.0;
                        let jump_line = self.pending_jump_line.take();

                        let mut scroll = ScrollArea::vertical().id_salt(("editor_scroll", &active));
                        if let Some(line) = jump_line {
                            let target_y = ((line.saturating_sub(1)) as f32 * 18.0 - 80.0).max(0.0);
                            scroll = scroll.vertical_scroll_offset(target_y);
                        }

                        scroll.show(ui, |ui| {
                            ui.horizontal_top(|ui| {
                                // Cached line number gutter (zero per-frame allocations)
                                ui.add_sized(
                                    Vec2::new(gutter_width, ui.available_height()),
                                    egui::Label::new(
                                        RichText::new(&buf.gutter_text)
                                            .monospace()
                                            .size(font_size)
                                            .color(p.muted),
                                    )
                                    .selectable(false),
                                );

                                // Cached syntax-highlighted layout: O(1) Arc clone when text/width/theme unchanged
                                let palette_copy = p;
                                let rev = buf.revision;
                                let cached_slot = &mut buf.cached_layout;
                                let mut layouter =
                                    move |ui: &egui::Ui, buf_str: &dyn egui::TextBuffer, wrap_w: f32| {
                                        let wrap_bits = wrap_w.to_bits();
                                        if let Some(ref c) = *cached_slot {
                                            if c.revision == rev
                                                && c.wrap_bits == wrap_bits
                                                && c.dark == palette_copy.dark
                                                && c.is_latex == is_latex
                                            {
                                                return Arc::clone(&c.galley);
                                            }
                                        }
                                        let job = highlight_latex(
                                            buf_str.as_str(),
                                            is_latex,
                                            &palette_copy,
                                            wrap_w,
                                            font_size,
                                        );
                                        let galley = ui.fonts_mut(|f| f.layout_job(job));
                                        *cached_slot = Some(CachedGalley {
                                            revision: rev,
                                            wrap_bits,
                                            dark: palette_copy.dark,
                                            is_latex,
                                            galley: Arc::clone(&galley),
                                        });
                                        galley
                                    };

                                let output = egui::TextEdit::multiline(&mut buf.text)
                                    .id_salt(("code_edit", &active))
                                    .font(FontId::monospace(font_size))
                                    .code_editor()
                                    .desired_width(f32::INFINITY)
                                    .frame(egui::Frame::NONE)
                                    .layouter(&mut layouter)
                                    .show(ui);

                                if output.response.changed() {
                                    buf.mark_changed();
                                }
                                if let Some(range) = output.cursor_range {
                                    let char_idx: usize = range.primary.index.into();
                                    buf.update_cursor(char_idx);
                                }
                            });
                        });
                    }
                });
            });

        // Collapsible Build Output Panel
        if self.show_log {
            egui::Frame::new()
                .fill(p.sidebar)
                .stroke(Stroke::new(1.0, p.line))
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong("Build output");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(ui, IconKind::Close, "Close build output", 22.0, p.muted)
                                .clicked()
                            {
                                self.show_log = false;
                            }
                        });
                    });
                    let mut diag_jump: Option<(String, usize)> = None;
                    if !self.diagnostics.is_empty() {
                        ScrollArea::vertical()
                            .id_salt("diag_scroll")
                            .max_height((log_height * 0.4).max(36.0))
                            .show(ui, |ui| {
                                for d in &self.diagnostics {
                                    let text = format!("{}:{}  {}", d.file, d.line, d.detail);
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(text).color(p.error).size(12.0),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        diag_jump = Some((d.file.clone(), d.line));
                                    }
                                }
                            });
                        ui.separator();
                    }
                    if let Some((f, l)) = diag_jump {
                        self.open_file(&f, Some(l));
                    }
                    ScrollArea::vertical()
                        .id_salt("build_log_scroll")
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(&self.build_log)
                                    .monospace()
                                    .size(11.0)
                                    .color(p.ink),
                            );
                        });
                });
        }
    }

    fn render_preview_pane(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let p = self.palette;
        let total_pages = self.pdf_metrics.len();

        // Preview header
        egui::Frame::new()
            .fill(p.surface)
            .inner_margin(egui::Margin::symmetric(12, 6))
            .stroke(Stroke::new(1.0, p.line))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("PDF preview").strong().size(12.5).color(p.ink));

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_enabled_ui(total_pages > 0, |ui| {
                            if icon_button(ui, IconKind::Download, "Export PDF", 26.0, p.muted)
                                .clicked()
                            {
                                self.export_pdf_dialog();
                            }
                        });
                        ui.separator();
                        ui.add_enabled_ui(total_pages > 0 && self.pdf_zoom < 2.0, |ui| {
                            if icon_button(ui, IconKind::Plus, "Zoom in", 26.0, p.muted).clicked() {
                                self.pdf_zoom = (self.pdf_zoom + 0.2).min(2.0);
                            }
                        });
                        let zoom_label = if (self.pdf_zoom - 1.0).abs() < 0.01 {
                            "Fit".to_string()
                        } else {
                            format!("{}%", (self.pdf_zoom * 100.0).round() as i32)
                        };
                        if ui
                            .add_enabled(total_pages > 0, egui::Button::new(zoom_label).small())
                            .on_hover_text("Fit to pane")
                            .clicked()
                        {
                            self.pdf_zoom = 1.0;
                        }
                        ui.add_enabled_ui(total_pages > 0 && self.pdf_zoom > 0.56, |ui| {
                            if icon_button(ui, IconKind::Minus, "Zoom out", 26.0, p.muted).clicked()
                            {
                                self.pdf_zoom = (self.pdf_zoom - 0.2).max(0.55);
                            }
                        });

                        ui.separator();
                        ui.add_enabled_ui(self.pdf_current_page < total_pages, |ui| {
                            if icon_button(ui, IconKind::ChevronRight, "Next page", 26.0, p.muted)
                                .clicked()
                            {
                                self.pdf_current_page = (self.pdf_current_page + 1).min(total_pages);
                                self.pdf_scroll_target_page = Some(self.pdf_current_page);
                            }
                        });
                        let count_str = if total_pages > 0 {
                            format!("{} / {total_pages}", self.pdf_current_page)
                        } else {
                            "– / –".into()
                        };
                        ui.label(RichText::new(count_str).size(11.5).color(p.muted));
                        ui.add_enabled_ui(self.pdf_current_page > 1, |ui| {
                            if icon_button(ui, IconKind::ChevronLeft, "Previous page", 26.0, p.muted)
                                .clicked()
                            {
                                self.pdf_current_page = self.pdf_current_page.saturating_sub(1).max(1);
                                self.pdf_scroll_target_page = Some(self.pdf_current_page);
                            }
                        });
                    });
                });
            });

        // Continuous PDF page scroll area
        egui::Frame::new()
            .fill(p.paper_mat)
            .show(ui, |ui| {
                let Some(doc) = self.pdf_doc.clone() else {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new("Build your project to see its PDF")
                                .color(p.muted)
                                .size(13.0),
                        );
                    });
                    return;
                };

                let available_w = (ui.available_width() - 56.0).max(120.0);
                let dpr = ctx.pixels_per_point().clamp(1.0, 2.0);
                let mut inverse_click: Option<(usize, f64, f64)> = None;
                let target_page = self.pdf_scroll_target_page.take();

                ScrollArea::both()
                    .id_salt("pdf_preview_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let viewport = ui.clip_rect();
                        ui.add_space(22.0);

                        for (idx, metrics) in self.pdf_metrics.iter().enumerate() {
                            let page_num = idx + 1;
                            let base_scale = (available_w / metrics.width).min(1.28);
                            let display_scale = base_scale * self.pdf_zoom;
                            let disp_w = metrics.width * display_scale;
                            let disp_h = metrics.height * display_scale;

                            let render_scale = (display_scale * dpr)
                                .min(4096.0 / metrics.width.max(metrics.height).max(1.0))
                                .max(0.25);
                            let scale_key = (render_scale * 100.0).round() as u32;

                            ui.horizontal(|ui| {
                                let side_pad = ((ui.available_width() - disp_w) * 0.5).max(16.0);
                                ui.add_space(side_pad);

                                let (rect, response) =
                                    ui.allocate_exact_size(vec2(disp_w, disp_h), Sense::click());

                                if target_page == Some(page_num) {
                                    ui.scroll_to_rect(rect, Some(Align::TOP));
                                }

                                // Track current visible page
                                if rect.intersects(viewport) {
                                    let mid = viewport.center().y;
                                    if rect.top() <= mid && rect.bottom() >= mid {
                                        self.pdf_current_page = page_num;
                                    }
                                }

                                // Paint crisp paper sheet
                                ui.painter().rect_filled(rect, 2.0, Color32::WHITE);
                                ui.painter().rect_stroke(
                                    rect,
                                    2.0,
                                    Stroke::new(1.0, p.paper_edge),
                                    egui::StrokeKind::Outside,
                                );

                                // Only rasterize pages near the viewport (overscan = 1 viewport height)
                                let overscan = viewport.expand2(vec2(0.0, viewport.height() * 0.75));
                                if rect.intersects(overscan) {
                                    if let Some(tex) = self.pdf_textures.get(&(idx, scale_key)) {
                                        ui.painter().image(
                                            tex.id(),
                                            rect,
                                            egui::Rect::from_min_max(
                                                pos2(0.0, 0.0),
                                                pos2(1.0, 1.0),
                                            ),
                                            Color32::WHITE,
                                        );
                                    } else {
                                        // Show any previously rendered scale of this page while new zoom renders
                                        if let Some((_, fallback)) = self
                                            .pdf_textures
                                            .iter()
                                            .find(|((pi, _), _)| *pi == idx)
                                        {
                                            ui.painter().image(
                                                fallback.id(),
                                                rect,
                                                egui::Rect::from_min_max(
                                                    pos2(0.0, 0.0),
                                                    pos2(1.0, 1.0),
                                                ),
                                                Color32::WHITE,
                                            );
                                        }
                                        if self.pdf_in_flight.insert((idx, scale_key)) {
                                            let _ = self.pdf_tx.send((
                                                doc.clone(),
                                                PdfRenderJob {
                                                    doc_id: self.pdf_doc_id,
                                                    page_index: idx,
                                                    scale: render_scale,
                                                },
                                            ));
                                        }
                                    }
                                }

                                // Draw SyncTeX forward-search target marker if on this page
                                if let Some(mark) = &self.sync_mark {
                                    if mark.page == page_num {
                                        let mx = rect.left() + (mark.x as f32) * display_scale;
                                        let my = rect.top() + (mark.y as f32) * display_scale;
                                        let center = pos2(mx, my);
                                        ui.painter().circle_filled(
                                            center,
                                            6.0,
                                            Color32::from_rgba_unmultiplied(0xfb, 0xe2, 0xc7, 160),
                                        );
                                        ui.painter().circle_stroke(
                                            center,
                                            6.0,
                                            Stroke::new(2.0, Color32::from_rgb(0xb5, 0x6a, 0x40)),
                                        );
                                    }
                                }

                                // Click -> Inverse SyncTeX
                                if response.clicked() && self.pdf_sync_available {
                                    if let Some(click_pos) = response.interact_pointer_pos() {
                                        let pdf_x = ((click_pos.x - rect.left()) / display_scale) as f64;
                                        let pdf_y = ((click_pos.y - rect.top()) / display_scale) as f64;
                                        inverse_click = Some((page_num, pdf_x, pdf_y));
                                    }
                                }
                            });
                            ui.add_space(20.0);
                        }
                    });

                if let Some((pg, px, py)) = inverse_click {
                    self.inverse_jump(pg, px, py);
                }
            });
    }

    fn render_statusbar(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        egui::Frame::new()
            .fill(p.surface)
            .inner_margin(egui::Margin::symmetric(14, 5))
            .stroke(Stroke::new(1.0, p.line))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let dot_color = match self.build_status_kind {
                        BuildStatusKind::Ready => p.muted,
                        BuildStatusKind::Working => p.pending,
                        BuildStatusKind::Ok => p.success,
                        BuildStatusKind::Error => p.error,
                    };
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 3.5, dot_color);
                    ui.label(
                        RichText::new(&self.build_status_text)
                            .size(11.5)
                            .color(p.muted),
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let cursor_str = self
                            .active_file
                            .as_ref()
                            .and_then(|f| self.buffers.get(f))
                            .map(|b| format!("Ln {}, Col {}", b.cursor_line, b.cursor_col))
                            .unwrap_or_else(|| "—".into());
                        ui.label(
                            RichText::new(cursor_str)
                                .monospace()
                                .size(11.5)
                                .color(p.muted),
                        );

                        ui.add_space(12.0);
                        let log_btn = egui::Button::new(
                            RichText::new("Build log").size(11.5).color(p.muted),
                        )
                        .fill(if self.show_log {
                            p.green_soft
                        } else {
                            Color32::TRANSPARENT
                        });
                        if ui.add(log_btn).clicked() {
                            self.show_log = !self.show_log;
                        }
                    });
                });
            });
    }

    fn render_dialogs(&mut self, ctx: &egui::Context) {
        let p = self.palette;

        // 1. Build Settings modal
        if self.show_settings {
            let mut open = self.show_settings;
            egui::Window::new("Build settings")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_width(380.0)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(RichText::new("Root document").strong());
                    let tex_files: Vec<String> = self
                        .project
                        .as_ref()
                        .map(|pr| {
                            pr.files
                                .iter()
                                .filter(|f| is_tex_source(&f.path))
                                .map(|f| f.path.clone())
                                .collect()
                        })
                        .unwrap_or_default();
                    let cur_root = self.root_file.clone().unwrap_or_default();
                    egui::ComboBox::from_id_salt("settings_root")
                        .selected_text(if cur_root.is_empty() {
                            "Select root document"
                        } else {
                            &cur_root
                        })
                        .width(340.0)
                        .show_ui(ui, |ui| {
                            for tf in &tex_files {
                                let mut selected = self.root_file.as_deref() == Some(tf.as_str());
                                if ui.selectable_label(selected, tf).clicked() {
                                    self.root_file = Some(tf.clone());
                                    self.rebuild_file_tree();
                                    selected = true;
                                }
                                let _ = selected;
                            }
                        });

                    ui.add_space(10.0);
                    ui.label(RichText::new("Compiler").strong());
                    egui::ComboBox::from_id_salt("settings_engine")
                        .selected_text(self.engine.label())
                        .width(340.0)
                        .show_ui(ui, |ui| {
                            for eng in [Engine::Pdf, Engine::Xe, Engine::Lua, Engine::Project] {
                                ui.selectable_value(&mut self.engine, eng, eng.label());
                            }
                        });

                    ui.add_space(10.0);
                    ui.checkbox(&mut self.build_on_save, "Build on save");

                    // Full TeX Live panel
                    let available = self.tex_options.bundle.is_some() && tex_platform().is_some();
                    let installed =
                        self.tool_source == Some(ToolchainSource::Managed) || self.system_full_tex;
                    if available || installed {
                        ui.add_space(12.0);
                        ui.separator();
                        ui.label(RichText::new("Full TeX Live").strong());
                        let st = self.full_tex_state.lock().unwrap().clone();
                        let complete = installed || st.phase == InstallPhase::Complete;
                        let running = matches!(
                            st.phase,
                            InstallPhase::Preparing
                                | InstallPhase::Downloading
                                | InstallPhase::Switching
                                | InstallPhase::Finishing
                                | InstallPhase::Canceling
                        );
                        let status_msg = if complete {
                            "Full TeX Live is ready.".to_string()
                        } else {
                            match st.phase {
                                InstallPhase::Idle => {
                                    "Adds the full package set for offline builds. About 1.5–2 GiB to download.".into()
                                }
                                InstallPhase::Preparing => {
                                    "Preparing the private TeX installation…".into()
                                }
                                InstallPhase::Downloading => match (st.completed, st.total) {
                                    (Some(c), Some(t)) => {
                                        format!("Installing package {c} of {t}…")
                                    }
                                    _ => "Downloading TeX Live packages…".into(),
                                },
                                InstallPhase::Switching => "Trying another CTAN mirror…".into(),
                                InstallPhase::Finishing => {
                                    "Verifying the full installation…".into()
                                }
                                InstallPhase::Canceling => "Stopping the download…".into(),
                                InstallPhase::Canceled => {
                                    "Download paused. Click Resume to continue.".into()
                                }
                                InstallPhase::Error => {
                                    "The download stopped. Check the details and try again.".into()
                                }
                                InstallPhase::Complete => "Full TeX Live is ready.".into(),
                            }
                        };
                        ui.label(RichText::new(status_msg).color(p.muted).size(12.0));
                        if running {
                            if let (Some(c), Some(t)) = (st.completed, st.total) {
                                if t > 0 {
                                    ui.add(egui::ProgressBar::new(c as f32 / t as f32));
                                }
                            }
                            if ui
                                .add_enabled(
                                    st.phase != InstallPhase::Canceling,
                                    egui::Button::new("Cancel download"),
                                )
                                .clicked()
                            {
                                self.full_tex.cancel();
                            }
                        } else if !complete {
                            let label = if matches!(
                                st.phase,
                                InstallPhase::Error | InstallPhase::Canceled
                            ) {
                                "Resume download"
                            } else {
                                "Download Full TeX Live"
                            };
                            if ui.button(label).clicked() {
                                if let Err(e) = self.full_tex.start() {
                                    self.notify(e);
                                }
                            }
                        }
                        if st.phase == InstallPhase::Error {
                            if let Some(detail) = &st.detail {
                                ui.collapsing("Download details", |ui| {
                                    ScrollArea::vertical().max_height(90.0).show(ui, |ui| {
                                        ui.label(RichText::new(detail).monospace().size(10.5));
                                    });
                                });
                            }
                        }
                    }

                    ui.add_space(12.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Done").color(p.on_green))
                                    .fill(p.green),
                            )
                            .clicked()
                        {
                            self.show_settings = false;
                        }
                    });
                });
            if !open {
                self.show_settings = false;
            }
        }

        // 2. New Project / New File modal
        if let Some((mode, mut value)) = self.name_dialog.take() {
            let (title, prompt, hint) = match mode {
                NameDialogMode::NewProject => ("New project", "Project name", "My paper"),
                NameDialogMode::NewFile => ("New file", "Filename", "methods.tex"),
            };
            let mut keep_open = true;
            let mut submitted = false;

            egui::Window::new(title)
                .open(&mut keep_open)
                .collapsible(false)
                .resizable(false)
                .default_width(340.0)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(prompt);
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut value)
                            .hint_text(hint)
                            .desired_width(310.0),
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        submitted = true;
                    }
                    ui.add_space(8.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Create").color(p.on_green))
                                    .fill(p.green),
                            )
                            .clicked()
                        {
                            submitted = true;
                        }
                    });
                });

            if submitted {
                let name = value.trim().to_string();
                if !name.is_empty() {
                    match mode {
                        NameDialogMode::NewProject => self.create_new_project(ctx, &name),
                        NameDialogMode::NewFile => self.create_new_file(&name),
                    }
                }
            } else if keep_open {
                self.name_dialog = Some((mode, value));
            }
        }

        // 3. Trust Project confirmation modal
        if let Some(folder) = self.trust_dialog.clone() {
            let mut close = false;
            let mut trust = false;
            let base = folder
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("This folder");
            egui::Window::new("Trust this LaTeX project?")
                .collapsible(false)
                .resizable(false)
                .default_width(380.0)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "{base} can run its latexmk configuration when you build it. Open projects you trust."
                    ));
                    ui.add_space(10.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Open and Trust").color(p.on_green),
                                )
                                .fill(p.green),
                            )
                            .clicked()
                        {
                            trust = true;
                            close = true;
                        }
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                    });
                });
            if close {
                self.trust_dialog = None;
            }
            if trust {
                self.activate_folder(ctx, folder, false);
            }
        }

        // 4. Discard unsaved tab confirmation
        if let Some(file) = self.discard_tab_dialog.clone() {
            let mut close = false;
            let mut discard = false;
            let base = Path::new(&file)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&file);
            egui::Window::new("Unsaved changes")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(format!("Discard unsaved changes to {base}?"));
                    ui.add_space(8.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Discard").clicked() {
                            discard = true;
                            close = true;
                        }
                        if ui.button("Keep editing").clicked() {
                            close = true;
                        }
                    });
                });
            if close {
                self.discard_tab_dialog = None;
            }
            if discard {
                self.close_tab(&file, true);
            }
        }

        // 5. First-launch Full TeX Live offer dialog
        if self.show_full_tex_offer {
            let mut close = false;
            let mut start_download = false;
            egui::Window::new("Download Full TeX Live?")
                .collapsible(false)
                .resizable(false)
                .default_width(420.0)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(
                        "TeX Draftroom already includes LaTeX for common projects. The full package set adds about 1.5–2 GiB of downloads and uses several GiB of disk space. You can keep using the editor during the download.",
                    );
                    ui.add_space(10.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Later").clicked() {
                            close = true;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Download Full TeX Live").color(p.on_green),
                                )
                                .fill(p.green),
                            )
                            .clicked()
                        {
                            start_download = true;
                            close = true;
                        }
                    });
                });
            if close {
                self.show_full_tex_offer = false;
            }
            if start_download {
                if let Err(e) = self.full_tex.start() {
                    self.notify(e);
                }
            }
        }

        // 6. Source Control Dialog
        self.git_panel.show(ctx, &p, self.has_unsaved());

        // 7. Floating Toast Notification
        if let Some((msg, _)) = &self.notice {
            egui::Area::new(Id::unique("draftroom_notice"))
                .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-16.0, -44.0))
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(p.green)
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(egui::Margin::symmetric(14, 9))
                        .show(ui, |ui| {
                            ui.label(RichText::new(msg).color(p.on_green).size(12.5));
                        });
                });
        }
    }

    fn create_new_project(&mut self, ctx: &egui::Context, name: &str) {
        if name.ends_with('.')
            || name
                .chars()
                .any(|c| matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c < ' ')
        {
            self.notify("Enter a valid project folder name.");
            return;
        }
        let Some(parent) = rfd::FileDialog::new()
            .set_title(&format!("Choose where to create {name}"))
            .pick_folder()
        else {
            return;
        };
        let dir = parent.join(name);
        if let Err(e) = fs::create_dir(&dir) {
            self.notify(format!("Could not create project folder: {e}"));
            return;
        }
        if let Err(e) = fs::write(dir.join("main.tex"), default_new_project_tex()) {
            self.notify(format!("Could not create main.tex: {e}"));
            return;
        }
        self.activate_folder(ctx, dir, true);
    }

    fn create_new_file(&mut self, file: &str) {
        let res = {
            let mut guard = self.workspace.lock().unwrap();
            guard
                .as_mut()
                .ok_or_else(|| "Open a project first.".to_string())
                .and_then(|ws| ws.create_file(file))
        };
        match res {
            Ok(desc) => {
                if self.root_file.is_none() {
                    self.root_file = desc.main.clone();
                }
                self.project = Some(desc);
                self.rebuild_file_tree();
                self.open_file(&file.replace('\\', "/"), None);
            }
            Err(e) => self.notify(e),
        }
    }

    fn export_pdf_dialog(&mut self) {
        let default_name = self
            .root_file
            .as_deref()
            .and_then(|r| Path::new(r).file_stem())
            .and_then(|s| s.to_str())
            .map(|s| format!("{s}.pdf"))
            .unwrap_or_else(|| "document.pdf".into());
        let mut dialog = rfd::FileDialog::new()
            .set_title("Export PDF")
            .set_file_name(&default_name)
            .add_filter("PDF", &["pdf"]);
        if let Some(proj) = &self.project {
            dialog = dialog.set_directory(&proj.root);
        }
        if let Some(dest) = dialog.save_file() {
            let res = {
                let guard = self.workspace.lock().unwrap();
                guard
                    .as_ref()
                    .ok_or_else(|| "Build the project to export a PDF.".to_string())
                    .and_then(|ws| ws.export_pdf(&dest))
            };
            match res {
                Ok(()) => self.notify("PDF exported."),
                Err(e) => self.notify(e),
            }
        }
    }

    fn open_external_asset(&mut self, file: &str) {
        let path = {
            let guard = self.workspace.lock().unwrap();
            let Some(ws) = guard.as_ref() else { return };
            ws.resolve_file(file, None)
        };
        match path {
            Ok(p) => {
                let allowed = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| {
                        matches!(
                            e.to_ascii_lowercase().as_str(),
                            "pdf" | "png" | "jpg" | "jpeg" | "svg" | "gif" | "webp"
                        )
                    });
                if !allowed {
                    self.notify("Open this asset from your project folder.");
                    return;
                }
                let status = if cfg!(target_os = "macos") {
                    Command::new("open").arg(&p).spawn()
                } else if cfg!(windows) {
                    Command::new("cmd").args(["/C", "start", ""]).arg(&p).spawn()
                } else {
                    Command::new("xdg-open").arg(&p).spawn()
                };
                if let Err(e) = status {
                    self.notify(format!("Could not open asset: {e}"));
                }
            }
            Err(e) => self.notify(e),
        }
    }

    fn find_next(&mut self) {
        if self.find_query.is_empty() {
            return;
        }
        let Some(active) = self.active_file.clone() else {
            return;
        };
        if let Some(buf) = self.buffers.get(&active) {
            let q = self.find_query.to_ascii_lowercase();
            let start_line = buf.cursor_line;
            let lines: Vec<&str> = buf.text.lines().collect();
            for offset in 0..lines.len() {
                let idx = (start_line + offset) % lines.len().max(1);
                if lines[idx].to_ascii_lowercase().contains(&q) {
                    self.pending_jump_line = Some(idx + 1);
                    if let Some(b) = self.buffers.get_mut(&active) {
                        b.cursor_line = idx + 1;
                    }
                    return;
                }
            }
            self.notify("No matches found.");
        }
    }
}

impl eframe::App for DraftroomApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_background(&ctx);
        self.handle_shortcuts(&ctx);

        // Follow OS dark/light theme dynamically when set to System
        if self.appearance == Appearance::System {
            let sys_dark = matches!(ctx.system_theme(), Some(egui::Theme::Dark));
            if self.applied_dark != Some(sys_dark) {
                self.palette = Palette::for_appearance(Appearance::System, sys_dark);
                self.palette.apply(&ctx);
                self.applied_dark = Some(sys_dark);
            }
        }

        // Top Bar
        egui::Panel::top("topbar")
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                self.render_topbar(&ctx, ui);
            });

        // Bottom Statusbar
        egui::Panel::bottom("statusbar")
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                self.render_statusbar(ui);
            });

        // Collapsible Left Sidebar
        if self.sidebar_visible {
            egui::Panel::left("sidebar")
                .resizable(false)
                .exact_size(220.0)
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    self.render_sidebar(ui);
                });
        }

        // Main Split Workspace: Editor + Draggable Splitter + Continuous PDF Preview
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(self.palette.surface))
            .show(ui, |ui| {
                let total_rect = ui.available_rect_before_wrap();
                let split_w = 5.0;
                let usable_w = (total_rect.width() - split_w).max(200.0);
                let editor_w = (usable_w * self.editor_share).clamp(180.0, usable_w - 180.0);
                let preview_w = (usable_w - editor_w).max(180.0);

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;

                    // Left: Source Editor
                    ui.allocate_ui(Vec2::new(editor_w, total_rect.height()), |ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            self.render_editor_pane(&ctx, ui);
                        });
                    });

                    // Center: Draggable Splitter
                    let (split_rect, split_resp) = ui.allocate_exact_size(
                        Vec2::new(split_w, total_rect.height()),
                        Sense::drag(),
                    );
                    let split_color = if split_resp.hovered() || split_resp.dragged() {
                        self.palette.focus_ring
                    } else {
                        self.palette.split
                    };
                    ui.painter().rect_filled(split_rect, 0.0, split_color);
                    if split_resp.hovered() || split_resp.dragged() {
                        ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    }
                    if split_resp.dragged() {
                        self.editor_share =
                            ((editor_w + split_resp.drag_delta().x) / usable_w).clamp(0.28, 0.70);
                    }

                    // Right: PDF Preview
                    ui.allocate_ui(Vec2::new(preview_w, total_rect.height()), |ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            self.render_preview_pane(&ctx, ui);
                        });
                    });
                });
            });

        // Modals & notifications
        self.render_dialogs(&ctx);
    }
}

#[derive(Default)]
struct FileTreeNode {
    dirs: BTreeMap<String, (String, FileTreeNode)>,
    files: Vec<ProjectFile>,
}

fn build_file_tree(files: &[ProjectFile], root_file: Option<&str>) -> FileTreeNode {
    let mut root = FileTreeNode::default();
    for f in files {
        let parts: Vec<&str> = f.path.split('/').collect();
        let mut branch = &mut root;
        let mut prefix = String::new();
        for part in &parts[..parts.len().saturating_sub(1)] {
            prefix.push_str(part);
            prefix.push('/');
            let entry = branch
                .dirs
                .entry((*part).to_string())
                .or_insert_with(|| (prefix.clone(), FileTreeNode::default()));
            branch = &mut entry.1;
        }
        if root_file == Some(f.path.as_str()) {
            branch.files.insert(0, f.clone());
        } else {
            branch.files.push(f.clone());
        }
    }
    root
}

fn render_file_tree_node(
    ui: &mut egui::Ui,
    node: &FileTreeNode,
    active: Option<&str>,
    collapsed: &mut HashSet<String>,
    palette: &Palette,
    clicked: &mut Option<(String, bool)>,
) {
    for f in &node.files {
        let selected = active == Some(f.path.as_str());
        let base = Path::new(&f.path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&f.path);
        let icon_kind = if f.path.to_ascii_lowercase().ends_with(".bib") {
            IconKind::Bib
        } else if f.path.to_ascii_lowercase().ends_with(".pdf") {
            IconKind::Pdf
        } else if is_tex_source(&f.path) {
            IconKind::Tex
        } else {
            IconKind::File
        };
        let icon_color = if matches!(icon_kind, IconKind::Bib) {
            palette.rust
        } else {
            palette.muted
        };
        let bg = if selected {
            palette.green_soft
        } else {
            Color32::TRANSPARENT
        };
        let fg = if selected {
            palette.active_ink
        } else {
            palette.ink
        };

        egui::Frame::new()
            .fill(bg)
            .corner_radius(CornerRadius::same(5))
            .inner_margin(egui::Margin::symmetric(6, 4))
            .show(ui, |ui| {
                let resp = ui
                    .horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                        paint_icon(ui, r, icon_kind, icon_color);
                        let mut rt = RichText::new(base).size(12.0).color(fg);
                        if selected {
                            rt = rt.strong();
                        }
                        ui.add(egui::Button::new(rt).frame(false))
                    })
                    .inner;
                if resp.on_hover_text(&f.path).clicked() {
                    *clicked = Some((f.path.clone(), f.editable));
                }
            });
    }

    for (label, (folder_path, child)) in &node.dirs {
        let is_open = !collapsed.contains(folder_path);
        ui.horizontal(|ui| {
            let arrow = if is_open { "▾" } else { "▸" };
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(format!("{arrow}  {label}"))
                            .size(12.0)
                            .color(palette.ink),
                    )
                    .frame(false),
                )
                .clicked()
            {
                if is_open {
                    collapsed.insert(folder_path.clone());
                } else {
                    collapsed.remove(folder_path);
                }
            }
        });
        if is_open {
            ui.indent(folder_path, |ui| {
                render_file_tree_node(ui, child, active, collapsed, palette, clicked);
            });
        }
    }
}

fn char_index_to_line_col(text: &str, char_idx: usize) -> (usize, usize) {
    // Fast byte-level scan for ASCII prefix; falls back cleanly on multibyte UTF-8.
    let bytes = text.as_bytes();
    if bytes.is_ascii() {
        let end = char_idx.min(bytes.len());
        let prefix = &bytes[..end];
        let mut line = 1usize;
        let mut last_nl = 0usize;
        let mut pos = 0usize;
        while let Some(off) = memchr::memchr(b'\n', &prefix[pos..]) {
            line += 1;
            pos += off + 1;
            last_nl = pos;
        }
        return (line, end - last_nl + 1);
    }
    let mut line = 1usize;
    let mut col = 1usize;
    for (i, ch) in text.chars().enumerate() {
        if i >= char_idx {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}
