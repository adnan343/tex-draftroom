use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::workspace::{hide_window, portable_tex_environment, tex_platform};

const REPOSITORY_PATH: &str = "/systems/texlive/tlnet";
const REPOSITORY_CHECK: &str = "/tlpkg/texlive.tlpdb.sha512";
const REDIRECTOR: &str = "https://mirror.ctan.org/systems/texlive/tlnet";
const FALLBACK_MIRRORS: &[&str] = &[
    "https://sg.mirrors.cicku.me/ctan/systems/texlive/tlnet",
    "https://mirrors.sukhala.in/ctan/systems/texlive/tlnet",
    "https://ctan.math.illinois.edu/systems/texlive/tlnet",
];
const ARCHIVE_MIRROR: &str = "https://www.texlive.info/tlnet-archive/2026/12/10/tlnet";
const SEED_MARKER: &str = ".draftroom-bootstrap";
const MANAGER_MARKER: &str = ".draftroom-tlmgr-pid";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum InstallPhase {
    Idle,
    Preparing,
    Downloading,
    Switching,
    Finishing,
    Canceling,
    Canceled,
    Complete,
    Error,
}

#[derive(Debug, Clone, Serialize)]
pub struct FullTexState {
    pub phase: InstallPhase,
    pub completed: Option<usize>,
    pub total: Option<usize>,
    pub detail: Option<String>,
}

impl Default for FullTexState {
    fn default() -> Self {
        Self {
            phase: InstallPhase::Idle,
            completed: None,
            total: None,
            detail: None,
        }
    }
}

pub type MirrorResolver = Arc<dyn Fn(&AtomicBool) -> Option<String> + Send + Sync>;

pub struct FullTexInstaller {
    bundle: Option<PathBuf>,
    managed: PathBuf,
    stall_timeout: Duration,
    mirror_resolver: MirrorResolver,
    state: Arc<Mutex<FullTexState>>,
    stage: Arc<Mutex<Option<PathBuf>>>,
    cancel_flag: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    worker: Mutex<Option<JoinHandle<()>>>,
    on_change: Arc<dyn Fn(FullTexState) + Send + Sync>,
}

impl FullTexInstaller {
    pub fn new(
        bundle: Option<PathBuf>,
        managed: PathBuf,
        on_change: impl Fn(FullTexState) + Send + Sync + 'static,
    ) -> Self {
        Self::with_options(
            bundle,
            managed,
            Duration::from_secs(90),
            Arc::new(default_regional_mirror),
            on_change,
        )
    }

    pub fn with_options(
        bundle: Option<PathBuf>,
        managed: PathBuf,
        stall_timeout: Duration,
        mirror_resolver: MirrorResolver,
        on_change: impl Fn(FullTexState) + Send + Sync + 'static,
    ) -> Self {
        Self {
            bundle,
            managed,
            stall_timeout,
            mirror_resolver,
            state: Arc::new(Mutex::new(FullTexState::default())),
            stage: Arc::new(Mutex::new(None)),
            cancel_flag: Arc::new(Mutex::new(None)),
            worker: Mutex::new(None),
            on_change: Arc::new(on_change),
        }
    }

    pub fn state(&self) -> FullTexState {
        self.state.lock().unwrap().clone()
    }

    pub fn stage_path(&self) -> Option<PathBuf> {
        self.stage.lock().unwrap().clone()
    }

    pub fn is_running(&self) -> bool {
        self.worker
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|h| !h.is_finished())
    }

    pub fn wait(&self) {
        let handle = self.worker.lock().unwrap().take();
        if let Some(h) = handle {
            let _ = h.join();
        }
    }

    fn set_state(&self, next: FullTexState) {
        *self.state.lock().unwrap() = next.clone();
        (self.on_change)(next);
    }

    pub fn start(&self) -> Result<FullTexState, String> {
        let Some(bundle) = self.bundle.clone() else {
            return Err("Full TeX Live requires a packaged TeX Draftroom build.".into());
        };
        if tex_platform().is_none() {
            return Err("Full TeX Live is unavailable on this platform.".into());
        }
        if self.is_running() {
            return Ok(self.state());
        }
        // Join any finished previous worker
        if let Some(old) = self.worker.lock().unwrap().take() {
            let _ = old.join();
        }

        let cancel = Arc::new(AtomicBool::new(false));
        *self.cancel_flag.lock().unwrap() = Some(cancel.clone());

        let initial = FullTexState {
            phase: InstallPhase::Preparing,
            ..Default::default()
        };
        self.set_state(initial.clone());

        let managed = self.managed.clone();
        let stall_timeout = self.stall_timeout;
        let resolver = self.mirror_resolver.clone();
        let state_arc = self.state.clone();
        let stage_arc = self.stage.clone();
        let on_change = self.on_change.clone();

        let handle = thread::spawn(move || {
            let emit = |next: FullTexState| {
                *state_arc.lock().unwrap() = next.clone();
                (on_change)(next);
            };
            let result = install_flow(
                &bundle,
                &managed,
                &stage_arc,
                stall_timeout,
                &*resolver,
                &cancel,
                &emit,
            );
            match result {
                Ok(()) => emit(FullTexState {
                    phase: InstallPhase::Complete,
                    ..Default::default()
                }),
                Err(err) => {
                    if cancel.load(Ordering::Relaxed) {
                        emit(FullTexState {
                            phase: InstallPhase::Canceled,
                            ..Default::default()
                        });
                    } else {
                        let tail = if err.len() > 5000 {
                            err[err.len() - 5000..].to_string()
                        } else {
                            err
                        };
                        emit(FullTexState {
                            phase: InstallPhase::Error,
                            detail: Some(tail),
                            ..Default::default()
                        });
                    }
                }
            }
        });

        *self.worker.lock().unwrap() = Some(handle);
        Ok(initial)
    }

    pub fn cancel(&self) -> FullTexState {
        if let Some(flag) = self.cancel_flag.lock().unwrap().as_ref() {
            if !flag.swap(true, Ordering::SeqCst) {
                self.set_state(FullTexState {
                    phase: InstallPhase::Canceling,
                    ..Default::default()
                });
            }
        }
        self.state()
    }
}

pub fn is_full_tex_ready(root: &Path) -> bool {
    let Some(platform) = tex_platform() else {
        return false;
    };
    let bin_name = if cfg!(windows) {
        "latexmk.exe"
    } else {
        "latexmk"
    };
    if !root.join("bin").join(platform).join(bin_name).is_file() {
        return false;
    }
    fs::read_to_string(root.join("tlpkg").join("texlive.tlpdb"))
        .map(|db| db.lines().any(|l| l.trim_end_matches('\r') == "name scheme-full"))
        .unwrap_or(false)
}

fn default_regional_mirror(cancel: &AtomicBool) -> Option<String> {
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let mut cmd = Command::new("curl");
    cmd.args([
        "--fail",
        "--silent",
        "--location",
        "--max-time",
        "8",
        "--output",
        if cfg!(windows) { "NUL" } else { "/dev/null" },
        "--write-out",
        "%{url_effective}",
        &format!("{REDIRECTOR}{REPOSITORY_CHECK}"),
    ]);
    hide_window(&mut cmd);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let effective = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if effective.starts_with("https://") && effective.ends_with(REPOSITORY_CHECK) {
        Some(effective[..effective.len() - REPOSITORY_CHECK.len()].to_string())
    } else {
        None
    }
}

fn install_flow(
    bundle: &Path,
    managed: &Path,
    stage_slot: &Mutex<Option<PathBuf>>,
    stall_timeout: Duration,
    resolver: &(dyn Fn(&AtomicBool) -> Option<String> + Send + Sync),
    cancel: &AtomicBool,
    emit: &dyn Fn(FullTexState),
) -> Result<(), String> {
    if is_full_tex_ready(managed) {
        return Ok(());
    }

    let stage = {
        let mut guard = stage_slot.lock().unwrap();
        if let Some(existing) = guard.clone() {
            existing
        } else {
            let claimed = claim_staging(managed)?;
            *guard = Some(claimed.clone());
            claimed
        }
    };

    if !stage.join(SEED_MARKER).exists() {
        if let Err(e) = copy_dir_recursive(bundle, &stage)
            .and_then(|_| fs::write(stage.join(SEED_MARKER), b""))
        {
            let _ = fs::remove_dir_all(&stage);
            *stage_slot.lock().unwrap() = None;
            return Err(format!("Could not prepare private TeX staging: {e}"));
        }
    }

    if cancel.load(Ordering::Relaxed) {
        return Err("Canceled".into());
    }

    emit(FullTexState {
        phase: InstallPhase::Downloading,
        ..Default::default()
    });

    download_packages(&stage, stall_timeout, resolver, cancel, emit)?;

    emit(FullTexState {
        phase: InstallPhase::Finishing,
        ..Default::default()
    });
    if cancel.load(Ordering::Relaxed) {
        return Err("Canceled".into());
    }

    if let Err(e) = fs::rename(&stage, managed) {
        if !is_full_tex_ready(managed) {
            return Err(format!("Could not activate Full TeX Live: {e}"));
        }
        let _ = fs::remove_dir_all(&stage);
    }
    *stage_slot.lock().unwrap() = None;
    Ok(())
}

fn claim_staging(managed: &Path) -> Result<PathBuf, String> {
    let parent = managed.parent().ok_or("Invalid managed TeX path.")?;
    fs::create_dir_all(parent).map_err(|e| format!("Could not create TeX folder: {e}"))?;
    let stage = tempfile::Builder::new()
        .prefix(&format!("pending-{}-", std::process::id()))
        .tempdir_in(parent)
        .map_err(|e| format!("Could not create staging directory: {e}"))?
        .keep();

    if let Ok(entries) = fs::read_dir(parent) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let Some(rest) = name.strip_prefix("pending-") else {
                continue;
            };
            let Some((pid_str, _)) = rest.split_once('-') else {
                continue;
            };
            let Ok(owner_pid) = pid_str.parse::<u32>() else {
                continue;
            };
            if process_is_running(owner_pid) {
                continue;
            }
            let old = entry.path();
            if let Ok(mgr) = fs::read_to_string(old.join(MANAGER_MARKER)) {
                if let Ok(mpid) = mgr.trim().parse::<u32>() {
                    if mpid > 0 && process_is_running(mpid) {
                        continue;
                    }
                }
            }
            if !old.join(SEED_MARKER).exists() {
                let _ = fs::remove_dir_all(&old);
                continue;
            }
            let claimed = PathBuf::from(format!("{}-resumed", stage.display()));
            if fs::rename(&old, &claimed).is_ok() {
                let _ = fs::remove_dir_all(&stage);
                return Ok(claimed);
            }
        }
    }
    Ok(stage)
}

fn download_packages(
    stage: &Path,
    stall_timeout: Duration,
    resolver: &(dyn Fn(&AtomicBool) -> Option<String> + Send + Sync),
    cancel: &AtomicBool,
    emit: &dyn Fn(FullTexState),
) -> Result<(), String> {
    let nearby = resolver(cancel);
    if cancel.load(Ordering::Relaxed) {
        return Err("Canceled".into());
    }

    let mut mirrors: Vec<String> = Vec::new();
    if let Some(m) = nearby {
        mirrors.push(m);
    }
    for &fb in FALLBACK_MIRRORS {
        if !mirrors.iter().any(|m| m == fb) {
            mirrors.push(fb.to_string());
        }
    }

    let mut failures = Vec::new();
    let mut idx = 0;
    while idx < mirrors.len() {
        let mirror = mirrors[idx].clone();
        idx += 1;
        if !failures.is_empty() {
            emit(FullTexState {
                phase: InstallPhase::Switching,
                ..Default::default()
            });
        }

        let res = run_manager(
            stage,
            &["--repository", &mirror, "install", "scheme-full"],
            stall_timeout,
            cancel,
            emit,
        );
        let res = match res {
            Ok(()) => Ok(()),
            Err(err)
                if !cancel.load(Ordering::Relaxed)
                    && err.contains("tlmgr itself needs to be updated") =>
            {
                run_manager(
                    stage,
                    &["--repository", &mirror, "update", "--self", "--no-restart"],
                    stall_timeout,
                    cancel,
                    emit,
                )
                .and_then(|_| {
                    run_manager(
                        stage,
                        &["--repository", &mirror, "install", "scheme-full"],
                        stall_timeout,
                        cancel,
                        emit,
                    )
                })
            }
            Err(err) => Err(err),
        };

        match res {
            Ok(()) => {
                if is_full_tex_ready(stage) {
                    return Ok(());
                }
                failures.push(format!(
                    "{}\nTeX Live exited before installing the full package set.",
                    mirror_host(&mirror)
                ));
            }
            Err(err) => {
                if cancel.load(Ordering::Relaxed) {
                    return Err("Canceled".into());
                }
                let lower = err.to_ascii_lowercase();
                if lower.contains("no space left")
                    || lower.contains("not enough disk space")
                    || lower.contains("not enough space")
                    || lower.contains("disk full")
                    || lower.contains("read-only file system")
                    || lower.contains("permission denied")
                    || err.contains("EACCES")
                    || err.contains("EPERM")
                    || err.contains("ENOSPC")
                {
                    return Err(err);
                }
                if err.contains("is older than remote repository")
                    && !mirrors.iter().any(|m| m == ARCHIVE_MIRROR)
                {
                    mirrors.push(ARCHIVE_MIRROR.to_string());
                }
                failures.push(format!("{}\n{err}", mirror_host(&mirror)));
            }
        }
    }

    Err(failures.join("\n\n"))
}

fn mirror_host(url: &str) -> &str {
    url.strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .and_then(|s| s.split('/').next())
        .unwrap_or(url)
}

fn run_manager(
    root: &Path,
    args: &[&str],
    stall_timeout: Duration,
    cancel: &AtomicBool,
    emit: &dyn Fn(FullTexState),
) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("Canceled".into());
    }
    let downloads = tempfile::Builder::new()
        .prefix("draftroom-tex-download-")
        .tempdir()
        .map_err(|e| format!("Could not create download temp dir: {e}"))?;

    let platform = tex_platform().ok_or("Unsupported platform.")?;
    let mut env_map = portable_tex_environment(root, root);
    let dl_str = downloads.path().to_string_lossy().into_owned();
    env_map.insert("TMPDIR".into(), dl_str.clone());
    env_map.insert("TEMP".into(), dl_str.clone());
    env_map.insert("TMP".into(), dl_str);

    let mut cmd = if cfg!(windows) {
        let mut c = Command::new(root.join("tlpkg").join("tlperl").join("bin").join("perl.exe"));
        c.arg(
            root.join("texmf-dist")
                .join("scripts")
                .join("texlive")
                .join("tlmgr.pl"),
        );
        c
    } else {
        Command::new(root.join("bin").join(platform).join("tlmgr"))
    };
    cmd.args(args)
        .current_dir(root)
        .env_clear()
        .envs(&env_map)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_window(&mut cmd);

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Could not launch tlmgr: {e}"))?;
    let pid = child.id();
    let marker = root.join(MANAGER_MARKER);
    let _ = fs::write(&marker, pid.to_string());

    let last_activity = Arc::new(Mutex::new(Instant::now()));
    let post_install = Arc::new(AtomicBool::new(false));
    let recent = Arc::new(Mutex::new(VecDeque::<String>::with_capacity(16)));
    let last_emit = Arc::new(Mutex::new(Instant::now() - Duration::from_secs(1)));

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let mut readers = Vec::new();
    for stream in [
        stdout.map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
        stderr.map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
    ]
    .into_iter()
    .flatten()
    {
        let last_act = last_activity.clone();
        let post_flag = post_install.clone();
        let rec = recent.clone();
        let last_em = last_emit.clone();
        // Progress lines are parsed via shared state
        let cancel_ref = Arc::new(AtomicBool::new(false));
        let _ = cancel_ref;
        readers.push(thread::spawn(move || {
            let mut progress_updates = Vec::new();
            for line in BufReader::new(stream).lines().flatten() {
                {
                    let mut q = rec.lock().unwrap();
                    if q.len() >= 16 {
                        q.pop_front();
                    }
                    q.push_back(line.clone());
                }
                if parse_progress_line(&line).is_some() {
                    *last_act.lock().unwrap() = Instant::now();
                    if let Some((completed, total)) = parse_progress_line(&line) {
                        let mut le = last_em.lock().unwrap();
                        if le.elapsed() >= Duration::from_millis(250) {
                            *le = Instant::now();
                            progress_updates.push((completed, total));
                        }
                    }
                }
                let lower = line.to_ascii_lowercase();
                if lower.starts_with("running mktexlsr")
                    || lower.starts_with("running fmtutil")
                    || lower.starts_with("running updmap")
                {
                    post_flag.store(true, Ordering::Relaxed);
                    *last_act.lock().unwrap() = Instant::now();
                }
            }
            progress_updates
        }));
    }

    let mut prev_files: HashMap<PathBuf, u64> = HashMap::new();
    let mut stalled_err: Option<String> = None;
    let poll_interval = Duration::from_millis(100);
    let dl_check_interval = (stall_timeout / 4).min(Duration::from_secs(5)).max(Duration::from_millis(150));
    let mut last_dl_check = Instant::now();

    let status: Option<std::process::ExitStatus> = loop {
        if cancel.load(Ordering::Relaxed) {
            kill_process_tree(&mut child);
            let _ = child.wait();
            let _ = fs::remove_file(&marker);
            for r in readers {
                let _ = r.join();
            }
            return Err("Canceled".into());
        }

        if let Some(st) = child.try_wait().map_err(|e| e.to_string())? {
            break Some(st);
        }

        if last_dl_check.elapsed() >= dl_check_interval {
            last_dl_check = Instant::now();
            let cur = transferred_files(downloads.path());
            if cur
                .iter()
                .any(|(p, &sz)| sz > prev_files.get(p).copied().unwrap_or(0))
            {
                *last_activity.lock().unwrap() = Instant::now();
            }
            prev_files = cur;

            let timeout = if post_install.load(Ordering::Relaxed) {
                Duration::from_secs(600)
            } else {
                stall_timeout
            };
            if last_activity.lock().unwrap().elapsed() >= timeout {
                stalled_err = Some(if post_install.load(Ordering::Relaxed) {
                    "TeX Live verification stopped responding.".into()
                } else {
                    "The CTAN download stalled before another package could be installed.".into()
                });
                kill_process_tree(&mut child);
                let _ = child.wait();
                break None;
            }
        }

        // Peek latest progress from recent lines and emit
        if let Some((c, t)) = {
            let q = recent.lock().unwrap();
            q.iter().rev().find_map(|l| parse_progress_line(l))
        } {
            emit(FullTexState {
                phase: InstallPhase::Downloading,
                completed: Some(c),
                total: Some(t),
                detail: None,
            });
        }

        thread::sleep(poll_interval);
    };

    for r in readers {
        if let Ok(updates) = r.join() {
            for (c, t) in updates {
                emit(FullTexState {
                    phase: InstallPhase::Downloading,
                    completed: Some(c),
                    total: Some(t),
                    detail: None,
                });
            }
        }
    }
    let _ = fs::remove_file(&marker);

    if cancel.load(Ordering::Relaxed) {
        return Err("Canceled".into());
    }
    if let Some(err) = stalled_err {
        return Err(err);
    }
    if status.is_some_and(|s| s.success()) {
        Ok(())
    } else {
        let lines: Vec<String> = recent.lock().unwrap().iter().cloned().collect();
        if lines.is_empty() {
            Err(format!(
                "TeX Live exited with {}.",
                status.map(|s| s.to_string()).unwrap_or_else(|| "unknown status".into())
            ))
        } else {
            Err(lines.join("\n"))
        }
    }
}

fn parse_progress_line(line: &str) -> Option<(usize, usize)> {
    let trimmed = line.trim_start();
    let rest = trimmed.strip_prefix('[')?;
    let (nums, after) = rest.split_once(',')?;
    if !after.contains("install:") {
        return None;
    }
    let (c, t) = nums.split_once('/')?;
    Some((c.parse().ok()?, t.parse().ok()?))
}

fn transferred_files(dir: &Path) -> HashMap<PathBuf, u64> {
    let mut map = HashMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(entries) = fs::read_dir(&cur) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if let Ok(ft) = entry.file_type() {
                if ft.is_dir() {
                    stack.push(p);
                } else if ft.is_file() {
                    if let Ok(meta) = entry.metadata() {
                        map.insert(p, meta.len());
                    }
                }
            }
        }
    }
    map
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ft = entry.file_type()?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if ft.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else if ft.is_symlink() {
            #[cfg(unix)]
            {
                let target = fs::read_link(&from)?;
                std::os::unix::fs::symlink(target, &to)?;
            }
            #[cfg(not(unix))]
            {
                fs::copy(&from, &to)?;
            }
        } else {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn process_is_running(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn process_is_running(_pid: u32) -> bool {
    false
}

#[cfg(unix)]
fn kill_process_tree(child: &mut Child) {
    let pid = child.id();
    let _ = Command::new("kill")
        .args(["-TERM", &format!("-{pid}")])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    thread::sleep(Duration::from_millis(100));
    let _ = Command::new("kill")
        .args(["-KILL", &format!("-{pid}")])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
}

#[cfg(not(unix))]
fn kill_process_tree(child: &mut Child) {
    let _ = Command::new("taskkill.exe")
        .args(["/PID", &child.id().to_string(), "/T", "/F"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
}

pub fn default_repository_path() -> &'static str {
    REPOSITORY_PATH
}
