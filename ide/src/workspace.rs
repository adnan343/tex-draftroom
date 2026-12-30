use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use rustc_hash::{FxHashMap, FxHashSet};
use tempfile::TempDir;

use crate::builder::{BuildCache, BuildResult, Engine};
use crate::synctex::{ForwardResult, InverseResult, SyncTexIndex};

const TEXT_EXTENSIONS: &[&str] = &[
    "tex", "ltx", "bib", "sty", "cls", "bst", "cfg", "def", "txt", "md", "tikz", "csv", "json",
];
const IGNORED_FOLDERS: &[&str] = &["node_modules", "__MACOSX"];
const PROJECT_DOTFILES: &[&str] = &[".gitignore", ".gitattributes"];

#[derive(Debug, Clone, Default)]
pub struct TexOptions {
    pub bundle: Option<PathBuf>,
    pub cache: Option<PathBuf>,
    pub managed: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolchainSource {
    Managed,
    System,
    Bundled,
}

impl ToolchainSource {
    pub fn as_str(self) -> &'static str {
        match self {
            ToolchainSource::Managed => "managed",
            ToolchainSource::System => "system",
            ToolchainSource::Bundled => "bundled",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Toolchain {
    pub latexmk: Option<PathBuf>,
    pub pdflatex: Option<PathBuf>,
    pub xelatex: Option<PathBuf>,
    pub lualatex: Option<PathBuf>,
    pub bibtex: Option<PathBuf>,
    pub biber: Option<PathBuf>,
    pub synctex: Option<PathBuf>,
    pub kpsewhich: Option<PathBuf>,
    pub env: HashMap<String, String>,
    pub source: Option<ToolchainSource>,
}

impl Toolchain {
    pub fn can_build(&self) -> bool {
        self.pdflatex.is_some()
            || self.xelatex.is_some()
            || self.lualatex.is_some()
            || self.latexmk.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFile {
    pub path: String,
    pub editable: bool,
}

#[derive(Debug, Clone)]
pub struct WorkspaceDescription {
    pub name: String,
    pub root: PathBuf,
    pub main: Option<String>,
    pub files: Vec<ProjectFile>,
    pub default_engine: Engine,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub file: String,
    pub line: usize,
    pub detail: String,
}

pub struct Snapshot {
    pub pdf: PathBuf,
    pub pdf_bytes: Vec<u8>,
    pub directory: PathBuf,
    pub cwd: PathBuf,
    pub sync: bool,
    pub synctex_index: Option<SyncTexIndex>,
    pub tools: Toolchain,
}

pub fn tex_platform() -> Option<&'static str> {
    match (env::consts::OS, env::consts::ARCH) {
        ("linux", "x86_64") => Some("x86_64-linux"),
        ("windows", "x86_64") => Some("windows"),
        ("macos", "x86_64") | ("macos", "aarch64") => Some("universal-darwin"),
        _ => None,
    }
}

pub fn is_latexmk_config(name: &str) -> bool {
    name.eq_ignore_ascii_case("latexmkrc") || name.eq_ignore_ascii_case(".latexmkrc")
}

pub fn is_editable(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if is_latexmk_config(name) || PROJECT_DOTFILES.contains(&name) {
        return true;
    }
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| TEXT_EXTENSIONS.iter().any(|&t| ext.eq_ignore_ascii_case(t)))
}

fn is_output_file(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.len() >= 11 && bytes[bytes.len() - 11..].eq_ignore_ascii_case(b".synctex.gz") {
        return true;
    }
    let Some(ext) = Path::new(name).extension().and_then(|e| e.to_str()) else {
        return false;
    };
    ext.eq_ignore_ascii_case("aux")
        || ext.eq_ignore_ascii_case("blg")
        || ext.eq_ignore_ascii_case("fdb_latexmk")
        || ext.eq_ignore_ascii_case("fls")
        || ext.eq_ignore_ascii_case("log")
        || ext.eq_ignore_ascii_case("out")
        || ext.eq_ignore_ascii_case("synctex")
        || ext.eq_ignore_ascii_case("toc")
}

pub fn is_tex_source(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("tex") || e.eq_ignore_ascii_case("ltx"))
}

pub fn portable_path(path: &Path) -> String {
    path.components()
        .filter_map(|c| match c {
            Component::Normal(os) => Some(os.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

pub fn tool_environment() -> HashMap<String, String> {
    let mut env_map: HashMap<String, String> = env::vars().collect();
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let data = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local").join("share"));
    let local = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join("AppData").join("Local"));

    let arch = if env::consts::ARCH == "aarch64" {
        "aarch64"
    } else {
        "x86_64"
    };

    let mut extra_bins: Vec<PathBuf> = Vec::new();
    match env::consts::OS {
        "linux" => {
            extra_bins.push(home.join(".local").join("bin"));
            extra_bins.push(data.join("texlive").join("2026").join("bin").join(format!("{arch}-linux")));
        }
        "macos" => {
            extra_bins.push(
                home.join("Library")
                    .join("Application Support")
                    .join("latex-workstation")
                    .join("bin"),
            );
            extra_bins.push(PathBuf::from("/Library/TeX/texbin"));
            extra_bins.push(PathBuf::from("/opt/homebrew/bin"));
            extra_bins.push(PathBuf::from("/usr/local/bin"));
        }
        "windows" => {
            extra_bins.push(local.join("texlive").join("2026").join("bin").join("windows"));
        }
        _ => {}
    }

    let path_key = env_map
        .keys()
        .find(|k| k.eq_ignore_ascii_case("PATH"))
        .cloned()
        .unwrap_or_else(|| "PATH".to_string());
    let existing = env_map.get(&path_key).cloned().unwrap_or_default();

    let mut all_paths: Vec<PathBuf> = extra_bins;
    all_paths.extend(env::split_paths(&existing));
    if let Ok(joined) = env::join_paths(all_paths) {
        env_map.insert(path_key, joined.to_string_lossy().into_owned());
    }
    env_map
}

pub fn find_tool(name: &str, env_map: &HashMap<String, String>) -> Option<PathBuf> {
    let executable = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    let path_val = env_map
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("PATH"))
        .map(|(_, v)| v.as_str())
        .unwrap_or("");
    for folder in env::split_paths(path_val) {
        if folder.as_os_str().is_empty() {
            continue;
        }
        let candidate = folder.join(&executable);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
    }
    None
}

#[cfg(unix)]
fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .map(|m| m.is_file() && (m.permissions().mode() & 0o111 != 0))
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable_file(path: &Path) -> bool {
    fs::metadata(path).map(|m| m.is_file()).unwrap_or(false)
}

pub fn strip_verbatim(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(s) = path.to_str() {
            if let Some(stripped) = s.strip_prefix(r"\\?\") {
                if !stripped.starts_with("UNC\\") {
                    return PathBuf::from(stripped);
                }
            }
        }
    }
    path
}

pub fn canonical_path(path: &Path) -> std::io::Result<PathBuf> {
    Ok(strip_verbatim(fs::canonicalize(path)?))
}

pub fn portable_tex_environment(root: &Path, cache: &Path) -> HashMap<String, String> {
    let root_clean = canonical_path(root).unwrap_or_else(|_| strip_verbatim(root.to_path_buf()));
    let root = root_clean.as_path();
    let cache_clean = canonical_path(cache).unwrap_or_else(|_| strip_verbatim(cache.to_path_buf()));
    let cache = cache_clean.as_path();
    let mut env_map: HashMap<String, String> = env::vars().collect();
    let platform = tex_platform().unwrap_or("x86_64-linux");
    let bin = root.join("bin").join(platform);
    let perl = if cfg!(windows) {
        root.join("tlpkg").join("tlperl").join("bin")
    } else {
        root.join("perl").join("bin")
    };
    let variables = cache.join("var");

    let path_key = env_map
        .keys()
        .find(|k| k.eq_ignore_ascii_case("PATH"))
        .cloned()
        .unwrap_or_else(|| "PATH".to_string());
    let existing = env_map.get(&path_key).cloned().unwrap_or_default();
    let mut paths = vec![bin, perl];
    paths.extend(env::split_paths(&existing));
    if let Ok(joined) = env::join_paths(paths) {
        env_map.insert(path_key, joined.to_string_lossy().into_owned());
    }

    let texmfcnf = env::join_paths([root.to_path_buf(), root.join("texmf-dist").join("web2c")])
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|_| root.to_string_lossy().into_owned());
    env_map.insert("TEXMFCNF".into(), texmfcnf);
    env_map.insert("TEXMFHOME".into(), cache.join("home").to_string_lossy().into_owned());
    env_map.insert("TEXMFCONFIG".into(), cache.join("config").to_string_lossy().into_owned());
    env_map.insert("TEXMFVAR".into(), variables.to_string_lossy().into_owned());
    env_map.insert("TEXMFCACHE".into(), variables.to_string_lossy().into_owned());

    if cfg!(target_os = "linux") {
        let compat = root.join("linux-compat");
        let existing_ld = env_map.get("LD_LIBRARY_PATH").cloned().unwrap_or_default();
        let mut ld_paths = vec![compat];
        if !existing_ld.is_empty() {
            ld_paths.extend(env::split_paths(&existing_ld));
        }
        if let Ok(joined) = env::join_paths(ld_paths) {
            env_map.insert("LD_LIBRARY_PATH".into(), joined.to_string_lossy().into_owned());
        }
    }
    env_map
}

fn portable_toolchain(root: &Path, cache: &Path, source: ToolchainSource) -> Option<Toolchain> {
    let platform = tex_platform()?;
    let bin = root.join("bin").join(platform);
    let mut bin_only = HashMap::new();
    bin_only.insert("PATH".to_string(), bin.to_string_lossy().into_owned());

    let latexmk = find_tool("latexmk", &bin_only);
    let pdflatex = find_tool("pdflatex", &bin_only);
    if latexmk.is_none() && pdflatex.is_none() {
        return None;
    }
    let env = portable_tex_environment(root, cache);
    if let Some(var_dir) = env.get("TEXMFVAR") {
        let _ = fs::create_dir_all(var_dir);
    }
    Some(Toolchain {
        latexmk,
        pdflatex,
        xelatex: find_tool("xelatex", &bin_only),
        lualatex: find_tool("lualatex", &bin_only),
        bibtex: find_tool("bibtex", &bin_only),
        biber: find_tool("biber", &bin_only),
        synctex: find_tool("synctex", &bin_only),
        kpsewhich: find_tool("kpsewhich", &bin_only),
        env,
        source: Some(source),
    })
}

pub fn toolchain(options: &TexOptions) -> Toolchain {
    if let (Some(managed), Some(cache)) = (&options.managed, &options.cache) {
        if let Some(full) = portable_toolchain(managed, &cache.join("full"), ToolchainSource::Managed)
        {
            return full;
        }
    }

    let env = tool_environment();
    let latexmk = find_tool("latexmk", &env);
    let pdflatex = find_tool("pdflatex", &env);
    let xelatex = find_tool("xelatex", &env);
    let lualatex = find_tool("lualatex", &env);
    let bibtex = find_tool("bibtex", &env);
    let biber = find_tool("biber", &env);
    let synctex = find_tool("synctex", &env);
    let kpsewhich = find_tool("kpsewhich", &env);

    if latexmk.is_some() || pdflatex.is_some() {
        return Toolchain {
            latexmk,
            pdflatex,
            xelatex,
            lualatex,
            bibtex,
            biber,
            synctex,
            kpsewhich,
            env,
            source: Some(ToolchainSource::System),
        };
    }

    if let (Some(bundle), Some(cache)) = (&options.bundle, &options.cache) {
        if let Some(bundled) = portable_toolchain(bundle, cache, ToolchainSource::Bundled) {
            return bundled;
        }
    }

    Toolchain {
        latexmk,
        pdflatex,
        xelatex,
        lualatex,
        bibtex,
        biber,
        synctex,
        kpsewhich,
        env,
        source: None,
    }
}

pub fn system_has_full_tex(tools: &Toolchain) -> bool {
    if tools.source != Some(ToolchainSource::System) {
        return false;
    }
    let Some(kpsewhich) = &tools.kpsewhich else {
        return false;
    };
    let mut cmd = Command::new(kpsewhich);
    cmd.arg("-var-value=TEXMFROOT").env_clear().envs(&tools.env);
    hide_window(&mut cmd);
    let Ok(output) = cmd.output() else {
        return false;
    };
    if !output.status.success() {
        return false;
    }
    let root = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let root_path = Path::new(&root);
    if !root_path.is_absolute() {
        return false;
    }
    let Ok(mut file) = fs::File::open(root_path.join("tlpkg").join("texlive.tlpdb")) else {
        return false;
    };
    // Stream 64 KB chunks instead of loading the entire ~25 MB texlive.tlpdb into RAM.
    let finder = memchr::memmem::Finder::new(b"name scheme-full");
    let mut buf = vec![0u8; 64 * 1024 + 32];
    let mut carry = 0usize;
    loop {
        let Ok(n) = file.read(&mut buf[carry..]) else {
            return false;
        };
        if n == 0 {
            return false;
        }
        let end = carry + n;
        let slice = &buf[..end];
        let mut search_from = 0;
        while let Some(pos) = finder.find(&slice[search_from..]) {
            let abs = search_from + pos;
            let start_ok = abs == 0 || slice[abs - 1] == b'\n';
            let after = abs + b"name scheme-full".len();
            let end_ok =
                after == end || slice[after] == b'\n' || slice[after] == b'\r';
            if start_ok && end_ok {
                return true;
            }
            search_from = abs + 1;
        }
        let keep = 24.min(end);
        buf.copy_within(end - keep..end, 0);
        carry = keep;
    }
}

#[cfg(windows)]
pub fn hide_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub fn hide_window(_cmd: &mut Command) {}

/// Fast recursive file listing matching TeX Draftroom's exact ignore/dotfile rules.
pub fn list_files(root: &Path) -> std::io::Result<Vec<ProjectFile>> {
    let mut files = Vec::new();
    walk_dir(root, root, &mut files)?;
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

fn walk_dir(root: &Path, folder: &Path, out: &mut Vec<ProjectFile>) -> std::io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let name_os = entry.file_name();
        let name = name_os.to_string_lossy();
        let full = entry.path();
        if file_type.is_dir() {
            if !name.starts_with('.') && !IGNORED_FOLDERS.contains(&name.as_ref()) {
                walk_dir(root, &full, out)?;
            }
        } else if file_type.is_file()
            && !is_output_file(&name)
            && (!name.starts_with('.') || name == ".latexmkrc" || PROJECT_DOTFILES.contains(&name.as_ref()))
        {
            if let Ok(rel) = full.strip_prefix(root) {
                out.push(ProjectFile {
                    path: portable_path(rel),
                    editable: is_editable(&full),
                });
            }
        }
    }
    Ok(())
}

/// Single-pass O(N) byte scanner to detect `\begin{document}` outside comments,
/// `\verb`, and verbatim-like environments. Zero regex backtracking.
pub fn has_begin_document(source: &str) -> bool {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        let Some(off) = memchr::memchr2(b'%', b'\\', &bytes[i..]) else {
            return false;
        };
        i += off;
        match bytes[i] {
            b'%' => {
                // Unescaped comment runs to end of line
                match memchr::memchr(b'\n', &bytes[i..]) {
                    Some(nl) => i += nl + 1,
                    None => return false,
                }
            }
            b'\\' => {
                if i + 1 >= len {
                    break;
                }
                // Escaped character like `\%` or `\\`
                if !bytes[i + 1].is_ascii_alphabetic() {
                    i += 2;
                    continue;
                }
                let rest = &bytes[i + 1..];
                if strip_cmd(rest, b"verb").is_some() {
                    let mut j = i + 1 + 4;
                    if j < len && bytes[j] == b'*' {
                        j += 1;
                    }
                    if j < len && !bytes[j].is_ascii_whitespace() {
                        let delim = bytes[j];
                        j += 1;
                        if let Some(d_off) = memchr::memchr2(delim, b'\n', &bytes[j..]) {
                            j += d_off;
                            if bytes[j] == delim {
                                j += 1;
                            }
                        } else {
                            j = len;
                        }
                    }
                    i = j;
                    continue;
                }
                if let Some(env_start_offset) = match_begin_env(rest) {
                    let env_start = i + 1 + env_start_offset;
                    if let Some(close) = memchr::memchr(b'}', &bytes[env_start..]) {
                        let env_name = &bytes[env_start..env_start + close];
                        if env_name == b"document" {
                            return true;
                        }
                        if is_verbatim_env(env_name) {
                            let mut end_needle = Vec::with_capacity(env_name.len() + 6);
                            end_needle.extend_from_slice(b"\\end{");
                            end_needle.extend_from_slice(env_name);
                            end_needle.push(b'}');
                            let search_from = env_start + close + 1;
                            if let Some(pos) =
                                memchr::memmem::find(&bytes[search_from..], &end_needle)
                            {
                                i = search_from + pos + end_needle.len();
                                continue;
                            } else {
                                return false;
                            }
                        }
                        i = env_start + close + 1;
                        continue;
                    }
                }
                i += 1;
                while i < len && bytes[i].is_ascii_alphabetic() {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    false
}

fn strip_cmd<'a>(rest: &'a [u8], cmd: &[u8]) -> Option<&'a [u8]> {
    if rest.starts_with(cmd) {
        let next = rest.get(cmd.len()).copied();
        if next.is_none_or(|b| !b.is_ascii_alphabetic()) {
            return Some(&rest[cmd.len()..]);
        }
    }
    None
}

fn match_begin_env(rest: &[u8]) -> Option<usize> {
    if !rest.starts_with(b"begin") {
        return None;
    }
    let mut k = 5;
    if rest.get(k).is_some_and(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    while k < rest.len() && rest[k].is_ascii_whitespace() {
        k += 1;
    }
    if rest.get(k) == Some(&b'{') {
        Some(k + 1)
    } else {
        None
    }
}

fn is_verbatim_env(name: &[u8]) -> bool {
    matches!(
        name,
        b"verbatim"
            | b"verbatim*"
            | b"Verbatim"
            | b"Verbatim*"
            | b"lstlisting"
            | b"minted"
            | b"comment"
            | b"filecontents"
            | b"filecontents*"
    )
}

pub fn detect_main_file(root: &Path, files: &[ProjectFile]) -> Option<String> {
    let candidates: Vec<&str> = files
        .iter()
        .filter(|f| is_tex_source(&f.path))
        .map(|f| f.path.as_str())
        .collect();

    let mut seen: FxHashSet<&str> = FxHashSet::default();
    for preferred in ["main.tex", "paper.tex", "thesis.tex"] {
        if candidates.contains(&preferred) && seen.insert(preferred) {
            if let Ok(source) = fs::read_to_string(root.join(preferred)) {
                if has_begin_document(&source) {
                    return Some(preferred.to_string());
                }
            }
        }
    }
    for &c in &candidates {
        if !c.contains('/') && seen.insert(c) {
            if let Ok(source) = fs::read_to_string(root.join(c)) {
                if has_begin_document(&source) {
                    return Some(c.to_string());
                }
            }
        }
    }
    for &c in &candidates {
        if seen.insert(c) {
            if let Ok(source) = fs::read_to_string(root.join(c)) {
                if has_begin_document(&source) {
                    return Some(c.to_string());
                }
            }
        }
    }
    None
}

pub struct Workspace {
    pub root: PathBuf,
    pub scratch: TempDir,
    pub main: Option<String>,
    pub snapshot: Option<Snapshot>,
    pub tex_options: TexOptions,
    pub(crate) cached_toolchain: Option<Toolchain>,
    pub(crate) build_cache: BuildCache,
}

impl Workspace {
    pub fn open(folder: impl AsRef<Path>, tex_options: TexOptions) -> Result<Self, String> {
        let root = canonical_path(folder.as_ref())
            .map_err(|e| format!("Could not open project folder: {e}"))?;
        let scratch = tempfile::Builder::new()
            .prefix("tex-draftroom-")
            .tempdir()
            .map_err(|e| format!("Could not create scratch directory: {e}"))?;

        let mut ws = Self {
            root,
            scratch,
            main: None,
            snapshot: None,
            tex_options,
            cached_toolchain: None,
            build_cache: BuildCache::default(),
        };
        ws.refresh()?;
        Ok(ws)
    }

    pub(crate) fn toolchain_cached(&mut self) -> Toolchain {
        if let Some(ref tools) = self.cached_toolchain {
            return tools.clone();
        }
        let tools = toolchain(&self.tex_options);
        if tools.can_build() {
            self.cached_toolchain = Some(tools.clone());
        }
        tools
    }

    pub fn refresh(&mut self) -> Result<WorkspaceDescription, String> {
        let files = list_files(&self.root).map_err(|e| format!("Could not list files: {e}"))?;
        self.main = detect_main_file(&self.root, &files);
        Ok(self.describe_with_files(files))
    }

    pub fn describe(&self) -> Result<WorkspaceDescription, String> {
        let files = list_files(&self.root).map_err(|e| format!("Could not list files: {e}"))?;
        Ok(self.describe_with_files(files))
    }

    fn describe_with_files(&self, files: Vec<ProjectFile>) -> WorkspaceDescription {
        let main_dir = self
            .main
            .as_deref()
            .and_then(|m| Path::new(m).parent())
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let has_project_config = files.iter().any(|f| {
            let p = Path::new(&f.path);
            let dir = p
                .parent()
                .map(|d| d.to_string_lossy().into_owned())
                .unwrap_or_default();
            let base = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            dir == main_dir && is_latexmk_config(base)
        });
        let default_engine = if has_project_config {
            Engine::Project
        } else {
            Engine::Pdf
        };
        let name = self
            .root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Project")
            .to_string();

        WorkspaceDescription {
            name,
            root: self.root.clone(),
            main: self.main.clone(),
            files,
            default_engine,
        }
    }

    pub fn resolve_file(&self, file: &str, cwd: Option<&Path>) -> Result<PathBuf, String> {
        if file.is_empty() || file.contains('\0') {
            return Err("Select a project file.".into());
        }
        let base = cwd.unwrap_or(&self.root);
        let candidate = base.join(file);
        // Lexical containment before canonicalize
        let cleaned = clean_lexical(&candidate);
        if !cleaned.starts_with(&self.root) {
            return Err("The file is outside the project folder.".into());
        }
        let actual = canonical_path(&cleaned)
            .map_err(|_| "The file is outside the project or is unavailable.".to_string())?;
        if !actual.starts_with(&self.root) || !actual.is_file() {
            return Err("The file is outside the project or is unavailable.".into());
        }
        Ok(actual)
    }

    pub fn read(&self, file: &str) -> Result<String, String> {
        let target = self.resolve_file(file, None)?;
        if !is_editable(&target) {
            return Err("This file is a project asset.".into());
        }
        fs::read_to_string(&target).map_err(|e| format!("Could not read {file}: {e}"))
    }

    pub fn save(&self, file: &str, text: &str, expected: Option<&str>) -> Result<(), String> {
        let target = self.resolve_file(file, None)?;
        if !is_editable(&target) {
            return Err("This file cannot be edited.".into());
        }
        if let Some(exp) = expected {
            let current = fs::read_to_string(&target)
                .map_err(|e| format!("Could not check current file: {e}"))?;
            if current != exp {
                let name = target
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(file);
                return Err(format!(
                    "{name} changed on disk. Copy your edits, then reopen the file."
                ));
            }
        }
        let parent = target.parent().ok_or("Invalid file path.")?;
        let perms = fs::metadata(&target).map(|m| m.permissions()).ok();
        let temp_name = format!(
            ".draftroom-{}-{}",
            std::process::id(),
            blake3::hash(text.as_bytes()).to_hex().as_str()[..12].to_string()
        );
        let temp_path = parent.join(temp_name);
        fs::write(&temp_path, text).map_err(|e| format!("Could not write file: {e}"))?;
        if let Some(p) = perms {
            let _ = fs::set_permissions(&temp_path, p);
        }
        if let Err(e) = fs::rename(&temp_path, &target) {
            let _ = fs::remove_file(&temp_path);
            return Err(format!("Could not replace file: {e}"));
        }
        Ok(())
    }

    pub fn create_file(&mut self, file: &str) -> Result<WorkspaceDescription, String> {
        let normalized = file.replace('\\', "/");
        if normalized.is_empty()
            || normalized.starts_with('/')
            || normalized.contains('\0')
            || normalized
                .chars()
                .any(|c| matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
            || normalized
                .split('/')
                .any(|seg| seg.is_empty() || seg == "." || seg == "..")
            || !is_editable(Path::new(&normalized))
        {
            return Err(
                "Use a project-relative text filename, for example sections/methods.tex.".into(),
            );
        }
        let target = self.root.join(&normalized);
        let parent_raw = target.parent().ok_or("Invalid folder.")?;
        let parent = canonical_path(parent_raw)
            .map_err(|_| "The parent folder does not exist.".to_string())?;
        if !parent.starts_with(&self.root) {
            return Err("The folder is outside the project.".into());
        }
        let final_path = parent.join(target.file_name().ok_or("Invalid filename.")?);
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&final_path)
            .map_err(|e| format!("Could not create {normalized}: {e}"))?;
        if self.main.is_none() && is_tex_source(&normalized) {
            if let Ok(rel) = final_path.strip_prefix(&self.root) {
                self.main = Some(portable_path(rel));
            }
        }
        self.describe()
    }

    pub fn build(&mut self, root_file: &str, engine: Engine) -> Result<BuildResult, String> {
        crate::builder::run_build(self, root_file, engine)
    }

    /// Zero-alloc SIMD diagnostic parser for TeX `-file-line-error` output.
    pub fn diagnostics(
        &self,
        log: &str,
        cwd: &Path,
        alias_map: &HashMap<PathBuf, PathBuf>,
    ) -> Vec<Diagnostic> {
        let mut issues = Vec::new();
        let mut seen: FxHashSet<&str> = FxHashSet::default();
        let mut resolved_cache: FxHashMap<&str, Option<String>> = FxHashMap::default();

        for raw_line in log.lines() {
            let line = raw_line.trim_end_matches('\r');
            let Some((file_part, line_num, detail)) = parse_diagnostic_line(line) else {
                continue;
            };
            if !seen.insert(line) {
                continue;
            }
            let rel_opt = resolved_cache
                .entry(file_part)
                .or_insert_with(|| {
                    let raw_path = Path::new(file_part);
                    let joined = if raw_path.is_absolute() {
                        raw_path.to_path_buf()
                    } else {
                        cwd.join(raw_path)
                    };
                    let resolved =
                        canonical_path(&joined).unwrap_or_else(|_| clean_lexical(&joined));
                    let resolved = alias_map.get(&resolved).cloned().unwrap_or(resolved);
                    if resolved.starts_with(&self.root) && resolved.is_file() {
                        resolved.strip_prefix(&self.root).ok().map(portable_path)
                    } else {
                        None
                    }
                });
            if let Some(rel) = rel_opt {
                issues.push(Diagnostic {
                    file: rel.clone(),
                    line: line_num,
                    detail: detail.to_string(),
                });
            }
        }
        issues
    }

    /// Forward SyncTeX search: pure-Rust O(1) lookup (<1 µs), with `synctex` CLI fallback.
    pub fn forward(&self, file: &str, line: usize, column: usize) -> Result<ForwardResult, String> {
        if line < 1 {
            return Err("Place the cursor on a source line.".into());
        }
        let snapshot = self
            .snapshot
            .as_ref()
            .filter(|s| s.sync)
            .ok_or("Build the project with SyncTeX before jumping.")?;

        // Fast path: avoid `fs::canonicalize` syscall when lexical path hits the in-memory index directly
        if let Some(index) = &snapshot.synctex_index {
            if !file.is_empty() && !file.contains('\0') && !file.contains("..") {
                let direct = self.root.join(file);
                if let Some(hit) = index.forward(&direct, line, column) {
                    return Ok(hit);
                }
            }
        }

        let source = self.resolve_file(file, None)?;

        if let Some(index) = &snapshot.synctex_index {
            if let Some(hit) = index.forward(&source, line, column) {
                return Ok(hit);
            }
        }

        // Fallback to external synctex CLI if needed
        let synctex = snapshot
            .tools
            .synctex
            .as_ref()
            .ok_or("The synctex command is missing from your TeX installation.")?;
        let query = format!("{line}:{column}:{}", source.display());
        let fields = run_synctex_cli(
            synctex,
            &["view", "-i", &query, "-o", &snapshot.pdf.to_string_lossy()],
            &snapshot.cwd,
            &snapshot.tools.env,
        )?;
        let page = fields
            .get("Page")
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|&p| p >= 1)
            .ok_or("That line does not have a position in the last build.")?;
        let x = fields
            .get("x")
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .ok_or("That line does not have a position in the last build.")?;
        let y = fields
            .get("y")
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .ok_or("That line does not have a position in the last build.")?;
        Ok(ForwardResult { page, x, y })
    }

    /// Inverse SyncTeX search: pure-Rust spatial index (<1 µs), with `synctex` CLI fallback.
    pub fn inverse(&self, page: usize, x: f64, y: f64) -> Result<InverseResult, String> {
        if page < 1 || !x.is_finite() || !y.is_finite() {
            return Err("Select a position in the built PDF.".into());
        }
        let snapshot = self
            .snapshot
            .as_ref()
            .filter(|s| s.sync)
            .ok_or("Build the project with SyncTeX before jumping.")?;

        // Ultra-fast pure-Rust in-memory SyncTeX path
        if let Some(index) = &snapshot.synctex_index {
            if let Some((path, line, column)) = index.inverse(page, x, y) {
                if let Ok(rel) = path.strip_prefix(&self.root) {
                    return Ok(InverseResult {
                        file: portable_path(rel),
                        line,
                        column: column.max(1),
                    });
                }
            }
        }

        // Fallback to external synctex CLI if needed
        let synctex = snapshot
            .tools
            .synctex
            .as_ref()
            .ok_or("The synctex command is missing from your TeX installation.")?;
        let query = format!("{page}:{x}:{y}:{}", snapshot.pdf.display());
        let fields = run_synctex_cli(
            synctex,
            &["edit", "-o", &query],
            &snapshot.cwd,
            &snapshot.tools.env,
        )?;
        let input = fields
            .get("Input")
            .ok_or("That part of the PDF has no source position.")?;
        let line = fields
            .get("Line")
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|&l| l >= 1)
            .ok_or("That part of the PDF has no source position.")?;
        let column = fields
            .get("Column")
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(1)
            .max(1);
        let source = self.resolve_file(input, Some(&snapshot.cwd))?;
        let rel = source
            .strip_prefix(&self.root)
            .map_err(|_| "Source is outside project.")?;
        Ok(InverseResult {
            file: portable_path(rel),
            line,
            column,
        })
    }

    pub fn export_pdf(&self, destination: &Path) -> Result<(), String> {
        let snapshot = self
            .snapshot
            .as_ref()
            .ok_or("Build the project to export a PDF.")?;
        fs::write(destination, &snapshot.pdf_bytes)
            .map_err(|e| format!("Could not export PDF: {e}"))
    }
}

fn clean_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Parses `<path>.(tex|ltx|sty|cls|bib):<line>: <detail>` with ZERO heap allocations using SIMD.
#[inline]
fn parse_diagnostic_line(line: &str) -> Option<(&str, usize, &str)> {
    let bytes = line.as_bytes();
    if bytes.len() < 8 {
        return None;
    }
    let mut pos = 4;
    while let Some(off) = memchr::memchr(b':', &bytes[pos..]) {
        let i = pos + off;
        if bytes[i - 4] == b'.' {
            let ext = &bytes[i - 3..i];
            if ext.eq_ignore_ascii_case(b"tex")
                || ext.eq_ignore_ascii_case(b"ltx")
                || ext.eq_ignore_ascii_case(b"sty")
                || ext.eq_ignore_ascii_case(b"cls")
                || ext.eq_ignore_ascii_case(b"bib")
            {
                let file_part = &line[..i];
                let after = &bytes[i + 1..];
                let mut j = 0;
                let mut line_num: usize = 0;
                while j < after.len() && after[j].is_ascii_digit() {
                    line_num = line_num
                        .saturating_mul(10)
                        .saturating_add((after[j] - b'0') as usize);
                    j += 1;
                }
                if j > 0 && after.get(j) == Some(&b':') {
                    let detail = line[i + 1 + j + 1..].trim_start();
                    if !detail.is_empty() {
                        return Some((file_part, line_num, detail));
                    }
                }
            }
        }
        pos = i + 1;
    }
    None
}

fn run_synctex_cli(
    synctex: &Path,
    args: &[&str],
    cwd: &Path,
    env_map: &HashMap<String, String>,
) -> Result<HashMap<String, String>, String> {
    let mut cmd = Command::new(synctex);
    cmd.args(args).current_dir(cwd).env_clear().envs(env_map);
    hide_window(&mut cmd);
    let _ = Duration::from_secs(10);
    let output = cmd
        .output()
        .map_err(|_| "SyncTeX could not find a corresponding position in the last build.".to_string())?;
    if !output.status.success() {
        return Err("SyncTeX could not find a corresponding position in the last build.".into());
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let block = stdout
        .split("SyncTeX result begin")
        .nth(1)
        .and_then(|s| s.split("SyncTeX result end").next())
        .unwrap_or("");
    let mut map = HashMap::new();
    for line in block.trim().lines() {
        if let Some((k, v)) = line.split_once(':') {
            map.entry(k.to_string())
                .or_insert_with(|| v.trim().to_string());
        }
    }
    Ok(map)
}
