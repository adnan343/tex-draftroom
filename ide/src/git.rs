use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use git2::{
    BranchType, Config, DiffFindOptions, DiffFormat, DiffOptions, Direction, IndexAddOption, Oid,
    Repository, Signature, Sort, Status, StatusOptions, StatusShow, build::CheckoutBuilder,
};

use crate::workspace::{find_tool, hide_window, tool_environment};

const MAX_PATCH_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitChange {
    pub path: String,
    pub original: Option<String>,
    pub code: char,
    pub area: String, // "staged" | "working"
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitBranch {
    pub r#ref: String,
    pub name: String,
    pub remote: Option<String>,
    pub target: Option<String>,
    pub local: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitCommit {
    pub hash: String,
    pub subject: String,
    pub author: String,
    pub date: String,
}

#[derive(Debug, Clone)]
pub struct GitStatus {
    pub state: String, // "ready" | "uninitialized" | "missing"
    pub root: Option<PathBuf>,
    pub name: String,
    pub parent: bool,
    pub head: String,
    pub branch: String,
    pub upstream: String,
    pub remote: Option<String>,
    pub target: Option<String>,
    pub ahead: usize,
    pub behind: usize,
    pub branches: Vec<GitBranch>,
    pub remotes: Vec<String>,
    pub changes: Vec<GitChange>,
    pub history: Vec<GitCommit>,
    pub author: String,
    pub email: String,
}

impl GitStatus {
    pub fn uninitialized() -> Self {
        Self {
            state: "uninitialized".into(),
            root: None,
            name: String::new(),
            parent: false,
            head: String::new(),
            branch: String::new(),
            upstream: String::new(),
            remote: None,
            target: None,
            ahead: 0,
            behind: 0,
            branches: Vec::new(),
            remotes: Vec::new(),
            changes: Vec::new(),
            history: Vec::new(),
            author: String::new(),
            email: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum GitAction {
    Init,
    Stage { path: Option<String> },
    Unstage { path: Option<String> },
    Commit { message: String },
    SaveIdentity { name: String, email: String },
    CreateBranch { name: String },
    SwitchBranch { r#ref: String },
    SaveRemote { name: String, url: String },
    Fetch { remote: String },
    Pull { remote: Option<String> },
    Push { remote: Option<String> },
}

struct CachedCommit {
    hash: String,
    subject: String,
    author: String,
    timestamp: i64,
}

#[derive(Default)]
struct GitCache {
    repo: Option<(Repository, PathBuf)>,
    history: Option<(Oid, usize, Vec<CachedCommit>)>,
}

fn ensure_repo_loaded(cache: &mut GitCache, folder: &Path) -> bool {
    if let Some((ref repo, _)) = cache.repo {
        if !repo.path().exists() {
            cache.repo = None;
            cache.history = None;
        }
    }
    if cache.repo.is_none() {
        let Ok(repo) = Repository::discover(folder) else {
            return false;
        };
        let Some(workdir) = repo.workdir() else {
            return false;
        };
        let root =
            crate::workspace::canonical_path(workdir).unwrap_or_else(|_| workdir.to_path_buf());
        cache.repo = Some((repo, root));
    }
    cache.repo.is_some()
}

/// Native in-process Git engine powered by libgit2 (`git2`) for sub-millisecond
/// status, diffs, staging, commits, and branch switching, using system `git` CLI
/// only for network fetch/pull/push so SSH agents and credential helpers work identically.
pub struct ProjectGit {
    pub folder: PathBuf,
    cache: Mutex<GitCache>,
}

impl ProjectGit {
    pub fn new(folder: impl AsRef<Path>) -> Self {
        let folder = crate::workspace::canonical_path(folder.as_ref())
            .unwrap_or_else(|_| folder.as_ref().to_path_buf());
        Self {
            folder,
            cache: Mutex::new(GitCache::default()),
        }
    }

    pub fn status(&self) -> Result<GitStatus, String> {
        let mut guard = self.cache.lock().unwrap();
        if !ensure_repo_loaded(&mut guard, &self.folder) {
            return Ok(GitStatus::uninitialized());
        }
        let GitCache {
            repo: repo_slot,
            history: history_cache,
        } = &mut *guard;
        let (repo, root) = repo_slot.as_ref().unwrap();

        let head_ref = repo.head().ok();
        let head_oid = head_ref.as_ref().and_then(|r| r.target());
        let head_str = head_oid.map(|o| o.to_string()).unwrap_or_default();

        // Detect current branch name even on an unborn HEAD
        let (branch_name, current_ref_name) = match repo.find_reference("HEAD") {
            Ok(r) => {
                if let Some(sym) = r.symbolic_target() {
                    let short = sym.strip_prefix("refs/heads/").unwrap_or(sym).to_string();
                    (short, sym.to_string())
                } else {
                    (String::new(), String::new())
                }
            }
            Err(_) => (String::new(), String::new()),
        };

        // Snapshot repository config ONCE and parse identity, branch tracking, and remotes
        // in a single pass (avoids libgit2's `repo.remotes()` and `branch.upstream()` re-opening config).
        let cfg_snap = repo.config().and_then(|mut c| c.snapshot()).ok();
        let parsed_cfg = parse_config_snapshot(cfg_snap.as_ref());
        let branches = list_branches_with_cfg(repo, &parsed_cfg)?;
        let current_branch_meta = branches.iter().find(|b| b.r#ref == current_ref_name);

        // Resolve upstream short name + ahead/behind counts without re-reading config
        let mut upstream = String::new();
        let mut ahead = 0usize;
        let mut behind = 0usize;
        if let Some(meta) = current_branch_meta {
            if let (Some(rem), Some(merge)) = (&meta.remote, &meta.target) {
                let candidate_ref = if rem == "." {
                    Some(merge.clone())
                } else {
                    merge
                        .strip_prefix("refs/heads/")
                        .map(|short| format!("refs/remotes/{rem}/{short}"))
                };
                let up_ref = candidate_ref
                    .as_deref()
                    .and_then(|r| repo.find_reference(r).ok())
                    .or_else(|| {
                        repo.find_branch(&branch_name, BranchType::Local)
                            .ok()
                            .and_then(|b| b.upstream().ok())
                            .map(|u| u.into_reference())
                    });
                if let Some(up_r) = up_ref {
                    if let Some(name) = up_r.name() {
                        upstream = name
                            .strip_prefix("refs/remotes/")
                            .or_else(|| name.strip_prefix("refs/heads/"))
                            .unwrap_or(name)
                            .to_string();
                    }
                    if let (Some(l_oid), Some(u_oid)) = (head_oid, up_r.target()) {
                        if l_oid != u_oid {
                            if let Ok((a, b)) = repo.graph_ahead_behind(l_oid, u_oid) {
                                ahead = a;
                                behind = b;
                            }
                        }
                    }
                }
            }
        }

        let remotes = parsed_cfg.remotes;
        let (author, email) = (parsed_cfg.user_name, parsed_cfg.user_email);
        let changes = collect_changes(repo)?;
        let history = collect_history_cached(history_cache, repo, head_oid, 40);

        let name = root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Repository")
            .to_string();

        Ok(GitStatus {
            state: "ready".into(),
            parent: *root != self.folder,
            root: Some(root.clone()),
            name,
            head: head_str,
            branch: branch_name,
            upstream,
            remote: current_branch_meta.and_then(|b| b.remote.clone()),
            target: current_branch_meta.and_then(|b| b.target.clone()),
            ahead,
            behind,
            branches,
            remotes,
            changes,
            history,
            author,
            email,
        })
    }

    pub fn diff(&self, area: &str, path: &str) -> Result<String, String> {
        let mut guard = self.cache.lock().unwrap();
        if !ensure_repo_loaded(&mut guard, &self.folder) {
            return Err("Open a Git repository first.".into());
        }
        let (repo, root) = guard.repo.as_ref().unwrap();

        if area == "commit" && is_oid_hex(path) {
            let oid = Oid::from_str(path).map_err(|_| "Invalid commit hash.".to_string())?;
            let commit = repo
                .find_commit(oid)
                .map_err(|e| format!("Could not find commit: {e}"))?;
            let tree = commit
                .tree()
                .map_err(|e| format!("Could not read commit tree: {e}"))?;
            let parent_tree = if commit.parent_count() > 0 {
                Some(
                    commit
                        .parent(0)
                        .and_then(|p| p.tree())
                        .map_err(|e| format!("Could not read parent tree: {e}"))?,
                )
            } else {
                None
            };
            let mut opts = DiffOptions::new();
            let mut diff = repo
                .diff_tree_to_tree(parent_tree.as_ref(), Some(&tree), Some(&mut opts))
                .map_err(|e| format!("Could not compute commit diff: {e}"))?;
            let mut find_opts = DiffFindOptions::new();
            find_opts.renames(true);
            let _ = diff.find_similar(Some(&mut find_opts));

            let mut out = format!(
                "commit {}\nAuthor: {} <{}>\n\n    {}\n\n",
                commit.id(),
                commit.author().name().unwrap_or(""),
                commit.author().email().unwrap_or(""),
                commit.summary().unwrap_or("")
            );
            append_diff_patch(&diff, &mut out);
            return Ok(out);
        }

        let changes = collect_changes(repo)?;
        let change = changes
            .iter()
            .find(|c| c.area == area && c.path == path)
            .ok_or("This change is no longer present. Refresh Source Control.")?;

        if change.code == '?' {
            let full_path = root.join(&change.path);
            let bytes = fs::read(&full_path).map_err(|e| format!("Could not read file: {e}"))?;
            if bytes.contains(&0) {
                return Ok(format!(
                    "diff --git a/{p} b/{p}\nnew file\nBinary file\n",
                    p = change.path
                ));
            }
            let text = String::from_utf8_lossy(&bytes);
            let lines: Vec<&str> = text.lines().collect();
            let mut out = format!(
                "diff --git a/{p} b/{p}\nnew file mode 100644\n--- /dev/null\n+++ b/{p}\n@@ -0,0 +1,{} @@\n",
                lines.len(),
                p = change.path
            );
            for line in lines {
                if out.len() >= MAX_PATCH_BYTES {
                    out.push_str("\n\n[Diff truncated]");
                    break;
                }
                out.push('+');
                out.push_str(line);
                out.push('\n');
            }
            return Ok(out);
        }

        let mut opts = DiffOptions::new();
        opts.pathspec(&change.path);
        if let Some(orig) = &change.original {
            opts.pathspec(orig);
        }
        opts.disable_pathspec_match(true);

        let mut diff = if area == "staged" {
            let head_tree = repo
                .head()
                .ok()
                .and_then(|h| h.peel_to_tree().ok());
            repo.diff_tree_to_index(head_tree.as_ref(), None, Some(&mut opts))
                .map_err(|e| format!("Could not compute staged diff: {e}"))?
        } else {
            repo.diff_index_to_workdir(None, Some(&mut opts))
                .map_err(|e| format!("Could not compute working diff: {e}"))?
        };
        let mut find_opts = DiffFindOptions::new();
        find_opts.renames(true);
        let _ = diff.find_similar(Some(&mut find_opts));

        let mut out = String::new();
        append_diff_patch(&diff, &mut out);
        Ok(out)
    }

    pub fn update(&self, action: GitAction) -> Result<(), String> {
        let mut guard = self.cache.lock().unwrap();
        if let GitAction::Init = action {
            if ensure_repo_loaded(&mut guard, &self.folder) {
                return Ok(());
            }
            let mut opts = git2::RepositoryInitOptions::new();
            opts.initial_head("main");
            Repository::init_opts(&self.folder, &opts)
                .map_err(|e| format!("Could not initialize repository: {e}"))?;
            guard.repo = None;
            guard.history = None;
            return Ok(());
        }

        if !ensure_repo_loaded(&mut guard, &self.folder) {
            return Err("Open a Git repository first.".into());
        }
        let (repo, root) = guard.repo.as_mut().unwrap();
        let root_clone = root.clone();

        let res = match action {
            GitAction::Init => unreachable!(),
            GitAction::Stage { path } => stage_changes(repo, path.as_deref()),
            GitAction::Unstage { path } => unstage_changes(repo, path.as_deref()),
            GitAction::Commit { message } => commit_staged(repo, &message),
            GitAction::SaveIdentity { name, email } => save_identity(repo, &name, &email),
            GitAction::CreateBranch { name } => create_branch(repo, &name),
            GitAction::SwitchBranch { r#ref } => switch_branch(repo, &r#ref),
            GitAction::SaveRemote { name, url } => save_remote(repo, &name, &url),
            GitAction::Fetch { remote } => network_op(repo, &root_clone, "fetch", Some(&remote)),
            GitAction::Pull { remote } => network_op(repo, &root_clone, "pull", remote.as_deref()),
            GitAction::Push { remote } => network_op(repo, &root_clone, "push", remote.as_deref()),
        };
        if res.is_ok() {
            guard.history = None;
        }
        res
    }
}

fn collect_history_cached(
    cache_slot: &mut Option<(Oid, usize, Vec<CachedCommit>)>,
    repo: &Repository,
    head_oid: Option<Oid>,
    limit: usize,
) -> Vec<GitCommit> {
    let Some(oid) = head_oid else {
        return Vec::new();
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    if let Some((cached_oid, cached_limit, ref commits)) = *cache_slot {
        if cached_oid == oid && cached_limit == limit {
            return commits
                .iter()
                .map(|c| GitCommit {
                    hash: c.hash.clone(),
                    subject: c.subject.clone(),
                    author: c.author.clone(),
                    date: relative_time(now - c.timestamp),
                })
                .collect();
        }
    }

    let Ok(mut walk) = repo.revwalk() else {
        return Vec::new();
    };
    let _ = walk.set_sorting(Sort::TIME);
    if walk.push(oid).is_err() {
        return Vec::new();
    }
    let mut raw = Vec::with_capacity(limit.min(40));
    let mut out = Vec::with_capacity(limit.min(40));
    for id in walk.take(limit).flatten() {
        if let Ok(commit) = repo.find_commit(id) {
            let hash = id.to_string();
            let subject = commit.summary().unwrap_or("").to_string();
            let author = commit.author().name().unwrap_or("").to_string();
            let timestamp = commit.time().seconds();
            out.push(GitCommit {
                hash: hash.clone(),
                subject: subject.clone(),
                author: author.clone(),
                date: relative_time(now - timestamp),
            });
            raw.push(CachedCommit {
                hash,
                subject,
                author,
                timestamp,
            });
        }
    }
    *cache_slot = Some((oid, limit, raw));
    out
}

#[derive(Default)]
struct ParsedGitConfig {
    user_name: String,
    user_email: String,
    branch_remote: HashMap<String, String>,
    branch_merge: HashMap<String, String>,
    remotes: Vec<String>,
}

fn parse_config_snapshot(cfg: Option<&Config>) -> ParsedGitConfig {
    let mut out = ParsedGitConfig::default();
    let Some(cfg) = cfg else {
        return out;
    };
    let mut remote_seen = HashMap::<String, ()>::new();
    if let Ok(mut entries) = cfg.entries(None) {
        while let Some(item) = entries.next() {
            let Ok(entry) = item else { continue };
            let Some(name) = entry.name() else { continue };
            let Some(val) = entry.value() else { continue };
            if name == "user.name" {
                out.user_name = val.trim().to_string();
            } else if name == "user.email" {
                out.user_email = val.trim().to_string();
            } else if let Some(rest) = name.strip_prefix("branch.") {
                if let Some(branch) = rest.strip_suffix(".remote") {
                    out.branch_remote.insert(branch.to_string(), val.to_string());
                } else if let Some(branch) = rest.strip_suffix(".merge") {
                    out.branch_merge.insert(branch.to_string(), val.to_string());
                }
            } else if let Some(rest) = name.strip_prefix("remote.") {
                if let Some(rem) = rest
                    .strip_suffix(".url")
                    .or_else(|| rest.strip_suffix(".pushurl"))
                    .or_else(|| rest.strip_suffix(".fetch"))
                {
                    if !rem.is_empty() && remote_seen.insert(rem.to_string(), ()).is_none() {
                        out.remotes.push(rem.to_string());
                    }
                }
            }
        }
    }
    out
}

fn read_identity(repo: &Repository) -> (String, String) {
    let cfg = repo.config().and_then(|mut c| c.snapshot()).ok();
    let parsed = parse_config_snapshot(cfg.as_ref());
    (parsed.user_name, parsed.user_email)
}

fn list_branches(repo: &Repository, cfg: Option<&Config>) -> Result<Vec<GitBranch>, String> {
    let parsed = parse_config_snapshot(cfg);
    list_branches_with_cfg(repo, &parsed)
}

fn list_branches_with_cfg(
    repo: &Repository,
    cfg: &ParsedGitConfig,
) -> Result<Vec<GitBranch>, String> {
    let mut out = Vec::new();
    let refs = repo
        .references()
        .map_err(|e| format!("Could not read branches: {e}"))?;
    for r in refs.flatten() {
        if r.kind() == Some(git2::ReferenceType::Symbolic) {
            continue;
        }
        let Some(ref_name) = r.name() else { continue };
        let (local, short_name) = if let Some(s) = ref_name.strip_prefix("refs/heads/") {
            (true, s.to_string())
        } else if let Some(s) = ref_name.strip_prefix("refs/remotes/") {
            (false, s.to_string())
        } else {
            continue;
        };

        let (remote, target) = if local {
            (
                cfg.branch_remote.get(&short_name).cloned(),
                cfg.branch_merge.get(&short_name).cloned(),
            )
        } else {
            (None, None)
        };

        out.push(GitBranch {
            r#ref: ref_name.to_string(),
            name: short_name,
            remote,
            target,
            local,
        });
    }
    out.sort_by(|a, b| a.r#ref.cmp(&b.r#ref));
    Ok(out)
}

fn collect_changes(repo: &Repository) -> Result<Vec<GitChange>, String> {
    let mut opts = StatusOptions::new();
    opts.show(StatusShow::IndexAndWorkdir)
        .include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_ignored(false)
        .recurse_ignored_dirs(false)
        .exclude_submodules(true)
        .disable_pathspec_match(true)
        .renames_head_to_index(true)
        .no_refresh(false);

    let statuses = repo
        .statuses(Some(&mut opts))
        .map_err(|e| format!("Could not read repository status: {e}"))?;

    let mut changes = Vec::new();
    for entry in statuses.iter() {
        let st = entry.status();
        let Some(path_str) = entry.path() else {
            continue;
        };

        if st.is_conflicted() {
            changes.push(GitChange {
                path: path_str.to_string(),
                original: None,
                code: 'U',
                area: "working".into(),
            });
            continue;
        }

        if st.is_wt_new() && !st.intersects(
            Status::INDEX_NEW
                | Status::INDEX_MODIFIED
                | Status::INDEX_DELETED
                | Status::INDEX_RENAMED
                | Status::INDEX_TYPECHANGE,
        ) {
            changes.push(GitChange {
                path: path_str.to_string(),
                original: None,
                code: '?',
                area: "working".into(),
            });
            continue;
        }

        // Staged status
        if let Some(code) = index_status_code(st) {
            let (final_path, original) = if let Some(delta) = entry.head_to_index() {
                let new_p = delta
                    .new_file()
                    .path()
                    .and_then(|p| p.to_str())
                    .unwrap_or(path_str)
                    .to_string();
                let old_p = if code == 'R' || code == 'C' {
                    delta
                        .old_file()
                        .path()
                        .and_then(|p| p.to_str())
                        .map(|s| s.to_string())
                } else {
                    None
                };
                (new_p, old_p)
            } else {
                (path_str.to_string(), None)
            };
            changes.push(GitChange {
                path: final_path,
                original,
                code,
                area: "staged".into(),
            });
        }

        // Working tree status
        if let Some(code) = workdir_status_code(st) {
            let (final_path, original) = if let Some(delta) = entry.index_to_workdir() {
                let new_p = delta
                    .new_file()
                    .path()
                    .and_then(|p| p.to_str())
                    .unwrap_or(path_str)
                    .to_string();
                let old_p = if code == 'R' || code == 'C' {
                    delta
                        .old_file()
                        .path()
                        .and_then(|p| p.to_str())
                        .map(|s| s.to_string())
                } else {
                    None
                };
                (new_p, old_p)
            } else {
                (path_str.to_string(), None)
            };
            changes.push(GitChange {
                path: final_path,
                original,
                code,
                area: "working".into(),
            });
        }
    }

    Ok(changes)
}

fn index_status_code(st: Status) -> Option<char> {
    if st.is_index_renamed() {
        Some('R')
    } else if st.is_index_new() {
        Some('A')
    } else if st.is_index_modified() {
        Some('M')
    } else if st.is_index_deleted() {
        Some('D')
    } else if st.is_index_typechange() {
        Some('T')
    } else {
        None
    }
}

fn workdir_status_code(st: Status) -> Option<char> {
    if st.is_wt_renamed() {
        Some('R')
    } else if st.is_wt_modified() {
        Some('M')
    } else if st.is_wt_deleted() {
        Some('D')
    } else if st.is_wt_typechange() {
        Some('T')
    } else if st.is_wt_new() {
        Some('?')
    } else {
        None
    }
}

fn relative_time(secs: i64) -> String {
    let s = secs.max(0);
    if s < 60 {
        format!("{s} seconds ago")
    } else if s < 3600 {
        let m = s / 60;
        format!("{m} {} ago", if m == 1 { "minute" } else { "minutes" })
    } else if s < 86400 {
        let h = s / 3600;
        format!("{h} {} ago", if h == 1 { "hour" } else { "hours" })
    } else if s < 86400 * 30 {
        let d = s / 86400;
        format!("{d} {} ago", if d == 1 { "day" } else { "days" })
    } else if s < 86400 * 365 {
        let mo = s / (86400 * 30);
        format!("{mo} {} ago", if mo == 1 { "month" } else { "months" })
    } else {
        let y = s / (86400 * 365);
        format!("{y} {} ago", if y == 1 { "year" } else { "years" })
    }
}

fn append_diff_patch(diff: &git2::Diff<'_>, out: &mut String) {
    let mut truncated = false;
    let _ = diff.print(DiffFormat::Patch, |_delta, _hunk, line| {
        if out.len() >= MAX_PATCH_BYTES {
            truncated = true;
            return false;
        }
        let origin = line.origin();
        if matches!(origin, '+' | '-' | ' ') {
            out.push(origin);
        }
        out.push_str(&String::from_utf8_lossy(line.content()));
        true
    });
    if truncated {
        out.push_str("\n\n[Diff truncated]");
    }
}

fn stage_changes(repo: &Repository, path: Option<&str>) -> Result<(), String> {
    let changes = collect_changes(repo)?;
    let matching: Vec<&GitChange> = changes
        .iter()
        .filter(|c| c.area == "working" && path.is_none_or(|p| p == c.path))
        .collect();
    if matching.is_empty() {
        return Err("There are no matching changes. Refresh Source Control.".into());
    }

    let mut index = repo
        .index()
        .map_err(|e| format!("Could not open Git index: {e}"))?;
    let workdir = repo.workdir().ok_or("Bare repository is not supported.")?;

    if path.is_none() {
        index
            .add_all(["*"].iter(), IndexAddOption::DEFAULT, None)
            .map_err(|e| format!("Could not stage changes: {e}"))?;
        // Also remove deleted files & resolve conflicts
        for c in &matching {
            let full = workdir.join(&c.path);
            if !full.exists() {
                let _ = index.remove_path(Path::new(&c.path));
            } else if c.code == 'U' {
                index
                    .add_path(Path::new(&c.path))
                    .map_err(|e| format!("Could not stage resolved conflict: {e}"))?;
            }
        }
    } else {
        let target = matching[0];
        let full = workdir.join(&target.path);
        if full.exists() {
            index
                .add_path(Path::new(&target.path))
                .map_err(|e| format!("Could not stage {}: {e}", target.path))?;
        } else {
            index
                .remove_path(Path::new(&target.path))
                .map_err(|e| format!("Could not stage deletion of {}: {e}", target.path))?;
        }
        if let Some(orig) = &target.original {
            let _ = index.remove_path(Path::new(orig));
        }
    }

    index
        .write()
        .map_err(|e| format!("Could not write Git index: {e}"))?;
    Ok(())
}

fn unstage_changes(repo: &Repository, path: Option<&str>) -> Result<(), String> {
    let changes = collect_changes(repo)?;
    let matching: Vec<&GitChange> = changes
        .iter()
        .filter(|c| c.area == "staged" && path.is_none_or(|p| p == c.path))
        .collect();
    if matching.is_empty() {
        return Err("There are no matching changes. Refresh Source Control.".into());
    }

    let head_obj = repo.head().ok().and_then(|h| h.peel(git2::ObjectType::Commit).ok());
    if let Some(target_obj) = head_obj {
        let mut specs: Vec<String> = Vec::new();
        if path.is_none() {
            for c in &matching {
                specs.push(c.path.clone());
                if let Some(orig) = &c.original {
                    specs.push(orig.clone());
                }
            }
        } else {
            specs.push(matching[0].path.clone());
            if let Some(orig) = &matching[0].original {
                specs.push(orig.clone());
            }
        }
        repo.reset_default(Some(&target_obj), specs.iter().map(|s| s.as_str()))
            .map_err(|e| format!("Could not unstage changes: {e}"))?;
    } else {
        let mut index = repo
            .index()
            .map_err(|e| format!("Could not open Git index: {e}"))?;
        if path.is_none() {
            index
                .clear()
                .map_err(|e| format!("Could not clear staged entries: {e}"))?;
        } else {
            let _ = index.remove_path(Path::new(&matching[0].path));
            if let Some(orig) = &matching[0].original {
                let _ = index.remove_path(Path::new(orig));
            }
        }
        index
            .write()
            .map_err(|e| format!("Could not write Git index: {e}"))?;
    }
    Ok(())
}

fn commit_staged(repo: &mut Repository, message: &str) -> Result<(), String> {
    let trimmed = message.trim();
    if trimmed.is_empty() || message.len() > 10_000 || message.contains('\0') {
        return Err("Enter a commit message of up to 10,000 characters.".into());
    }

    let (name, email) = read_identity(repo);
    if name.is_empty() || email.is_empty() {
        return Err("Set your commit name and email in Commit identity first.".into());
    }
    let sig = Signature::now(&name, &email)
        .map_err(|e| format!("Invalid commit identity: {e}"))?;

    // Collect MERGE_HEAD parents before borrowing immutable tree/commits
    let mut merge_oids = Vec::new();
    let _ = repo.mergehead_foreach(|oid| {
        merge_oids.push(*oid);
        true
    });

    let mut index = repo
        .index()
        .map_err(|e| format!("Could not open index: {e}"))?;
    if index.has_conflicts() {
        return Err("Resolve merge conflicts before committing.".into());
    }
    let tree_oid = index
        .write_tree()
        .map_err(|e| format!("Could not write tree: {e}"))?;
    let tree = repo
        .find_tree(tree_oid)
        .map_err(|e| format!("Could not load tree: {e}"))?;

    let mut parents = Vec::new();
    if let Ok(head) = repo.head() {
        if let Ok(commit) = head.peel_to_commit() {
            parents.push(commit);
        }
    }
    for oid in merge_oids {
        if let Ok(c) = repo.find_commit(oid) {
            parents.push(c);
        }
    }

    let parent_refs: Vec<&git2::Commit<'_>> = parents.iter().collect();
    repo.commit(Some("HEAD"), &sig, &sig, trimmed, &tree, &parent_refs)
        .map_err(|e| format!("Could not create commit: {e}"))?;
    let _ = repo.cleanup_state();
    Ok(())
}

fn save_identity(repo: &Repository, name: &str, email: &str) -> Result<(), String> {
    let n = name.trim();
    let e = email.trim();
    let valid_email = {
        let mut parts = e.split('@');
        matches!((parts.next(), parts.next(), parts.next()), (Some(a), Some(b), None)
            if !a.is_empty() && !b.is_empty() && !e.chars().any(|c| c.is_whitespace() || matches!(c, '<' | '>' | '\0')))
    };
    if n.is_empty() || n.chars().any(|c| matches!(c, '\r' | '\n' | '<' | '>' | '\0')) || !valid_email {
        return Err("Enter a name and a valid email address for your commits.".into());
    }
    let mut cfg = repo
        .config()
        .and_then(|c| c.open_level(git2::ConfigLevel::Local))
        .map_err(|err| format!("Could not open repository config: {err}"))?;
    cfg.set_str("user.name", n)
        .map_err(|err| format!("Could not save user.name: {err}"))?;
    cfg.set_str("user.email", e)
        .map_err(|err| format!("Could not save user.email: {err}"))?;
    Ok(())
}

fn create_branch(repo: &Repository, name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.starts_with('-')
        || name.contains('\0')
        || !git2::Reference::is_valid_name(&format!("refs/heads/{name}"))
    {
        return Err("Enter a valid branch name.".into());
    }
    let head = repo
        .head()
        .and_then(|h| h.peel_to_commit())
        .map_err(|_| "Create a commit before creating a branch.".to_string())?;
    repo.branch(name, &head, false)
        .map_err(|e| format!("Could not create branch: {e}"))?;
    repo.set_head(&format!("refs/heads/{name}"))
        .map_err(|e| format!("Could not switch to new branch: {e}"))?;
    Ok(())
}

fn switch_branch(repo: &Repository, target_ref: &str) -> Result<(), String> {
    let cfg = repo.config().and_then(|mut c| c.snapshot()).ok();
    let branches = list_branches(repo, cfg.as_ref())?;
    let branch = branches
        .iter()
        .find(|b| b.r#ref == target_ref)
        .ok_or("Choose an existing branch.")?;

    let (local_ref, commit) = if branch.local {
        let r = repo
            .find_reference(&branch.r#ref)
            .map_err(|e| format!("Could not find branch: {e}"))?;
        let c = r
            .peel_to_commit()
            .map_err(|e| format!("Could not read branch commit: {e}"))?;
        (branch.r#ref.clone(), c)
    } else {
        // Remote tracking branch, e.g. refs/remotes/origin/review -> create local `review` tracking `origin/review`
        let r = repo
            .find_reference(&branch.r#ref)
            .map_err(|e| format!("Could not find remote branch: {e}"))?;
        let c = r
            .peel_to_commit()
            .map_err(|e| format!("Could not read remote branch commit: {e}"))?;
        let local_name = branch
            .name
            .split_once('/')
            .map(|(_, rest)| rest)
            .unwrap_or(&branch.name);
        let mut local_branch = match repo.find_branch(local_name, BranchType::Local) {
            Ok(b) => b,
            Err(_) => repo
                .branch(local_name, &c, false)
                .map_err(|e| format!("Could not create tracking branch: {e}"))?,
        };
        let _ = local_branch.set_upstream(Some(&branch.name));
        (format!("refs/heads/{local_name}"), c)
    };

    let mut checkout = CheckoutBuilder::new();
    checkout.safe();
    repo.checkout_tree(commit.as_object(), Some(&mut checkout))
        .map_err(|e| format!("Could not switch branch cleanly: {e}"))?;
    repo.set_head(&local_ref)
        .map_err(|e| format!("Could not update HEAD: {e}"))?;
    Ok(())
}

fn save_remote(repo: &Repository, name: &str, url: &str) -> Result<(), String> {
    let valid_name = !name.is_empty()
        && name.as_bytes()[0].is_ascii_alphanumeric()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    let u = url.trim();
    if !valid_name || u.is_empty() || u.chars().any(|c| matches!(c, '\r' | '\n' | '\0')) {
        return Err("Enter a remote name and repository URL.".into());
    }
    if repo.find_remote(name).is_ok() {
        repo.remote_set_url(name, u)
            .map_err(|e| format!("Could not update remote: {e}"))?;
    } else {
        repo.remote(name, u)
            .map_err(|e| format!("Could not add remote: {e}"))?;
    }
    Ok(())
}

fn network_op(
    repo: &Repository,
    root: &Path,
    action: &str,
    remote: Option<&str>,
) -> Result<(), String> {
    let cfg = repo.config().and_then(|mut c| c.snapshot()).ok();
    let branches = list_branches(repo, cfg.as_ref())?;
    let sym = repo
        .find_reference("HEAD")
        .ok()
        .and_then(|r| r.symbolic_target().map(|s| s.to_string()))
        .unwrap_or_default();
    let current = branches.iter().find(|b| b.r#ref == sym);
    let current_branch = sym.strip_prefix("refs/heads/").unwrap_or("");
    let current_remote = current.and_then(|b| b.remote.as_deref());
    let current_target = current.and_then(|b| b.target.as_deref());

    let chosen = if action == "fetch" {
        remote.unwrap_or("")
    } else {
        current_remote.or(remote).unwrap_or("")
    };

    if chosen != "." || action != "pull" {
        let remotes = repo.remotes().map_err(|e| e.to_string())?;
        if !remotes.iter().flatten().any(|r| r == chosen) {
            return Err("Choose an existing remote.".into());
        }
    }

    let _ = Direction::Fetch;
    match action {
        "fetch" => {
            run_git_cli(root, &["fetch", "--no-recurse-submodules", "--", chosen])?;
        }
        "pull" => {
            if current_branch.is_empty() {
                return Err("Switch to a branch before pulling or pushing.".into());
            }
            if current_remote.is_none() || current_target.is_none() {
                return Err("The current branch has no upstream.".into());
            }
            if chosen != "." {
                run_git_cli(root, &["fetch", "--no-recurse-submodules", "--", chosen])?;
            }
            run_git_cli(
                root,
                &[
                    "merge",
                    "--ff-only",
                    "--no-autostash",
                    "--no-overwrite-ignore",
                    "--",
                    "@{upstream}",
                ],
            )?;
        }
        "push" => {
            if current_branch.is_empty() {
                return Err("Switch to a branch before pulling or pushing.".into());
            }
            let target_ref = current_target
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("refs/heads/{current_branch}"));
            if !target_ref.starts_with("refs/heads/") {
                return Err("The upstream is not a remote branch.".into());
            }
            let mut args = vec![
                "push",
                "--no-force",
                "--no-follow-tags",
                "--recurse-submodules=no",
            ];
            if current_remote.is_none() {
                args.push("--set-upstream");
            }
            let refspec = format!("HEAD:{target_ref}");
            args.push("--");
            args.push(chosen);
            args.push(&refspec);
            run_git_cli(root, &args)?;
        }
        _ => return Err("Choose a Git operation.".into()),
    }
    Ok(())
}

fn git_cli_env() -> HashMap<String, String> {
    let mut env_map = tool_environment();
    if cfg!(windows) {
        let path_key = env_map
            .keys()
            .find(|k| k.eq_ignore_ascii_case("PATH"))
            .cloned()
            .unwrap_or_else(|| "PATH".into());
        let existing = env_map.get(&path_key).cloned().unwrap_or_default();
        let mut paths: Vec<PathBuf> = env::split_paths(&existing).collect();
        for var in ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(base) = env_map.get(var) {
                paths.push(PathBuf::from(base).join("Git").join("cmd"));
            }
        }
        if let Some(local) = env_map.get("LOCALAPPDATA") {
            paths.push(PathBuf::from(local).join("Programs").join("Git").join("cmd"));
        }
        if let Ok(joined) = env::join_paths(paths) {
            env_map.insert(path_key, joined.to_string_lossy().into_owned());
        }
    }
    for key in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_COMMON_DIR",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_PREFIX",
        "GIT_NAMESPACE",
        "GIT_CONFIG",
        "GIT_CONFIG_PARAMETERS",
        "GIT_CONFIG_COUNT",
        "GIT_GRAFT_FILE",
        "GIT_SHALLOW_FILE",
        "GIT_QUARANTINE_PATH",
        "GIT_LITERAL_PATHSPECS",
        "GIT_GLOB_PATHSPECS",
        "GIT_NOGLOB_PATHSPECS",
        "GIT_ICASE_PATHSPECS",
    ] {
        env_map.remove(key);
    }
    env_map.insert("LC_ALL".into(), "C".into());
    env_map.insert("GIT_TERMINAL_PROMPT".into(), "0".into());
    env_map
}

fn run_git_cli(cwd: &Path, args: &[&str]) -> Result<String, String> {
    let env_map = git_cli_env();
    let git = find_tool("git", &env_map).ok_or("Install Git to use remote Source Control.")?;
    let mut cmd = Command::new(git);
    cmd.args([
        "--literal-pathspecs",
        "-c",
        "color.ui=false",
        "-c",
        "protocol.ext.allow=never",
    ])
    .args(args)
    .current_dir(cwd)
    .env_clear()
    .envs(&env_map);
    hide_window(&mut cmd);

    let out = cmd
        .output()
        .map_err(|e| format!("Git could not complete the operation: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let raw = if !stderr.trim().is_empty() {
            stderr.trim()
        } else {
            stdout.trim()
        };
        let sanitized = scrub_credentials(raw);
        Err(if sanitized.is_empty() {
            "Git could not complete the operation.".into()
        } else {
            sanitized
        })
    }
}

fn scrub_credentials(text: &str) -> String {
    // Strip credentials from https://user:pass@host/ URLs
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(idx) = rest.find("://") {
        let scheme_end = idx + 3;
        out.push_str(&rest[..scheme_end]);
        rest = &rest[scheme_end..];
        let token_end = rest
            .find(|c: char| c.is_whitespace() || c == '/')
            .unwrap_or(rest.len());
        let authority = &rest[..token_end];
        if let Some(at) = authority.rfind('@') {
            out.push_str(&authority[at + 1..]);
        } else {
            out.push_str(authority);
        }
        rest = &rest[token_end..];
    }
    out.push_str(rest);
    out
}

fn is_oid_hex(s: &str) -> bool {
    (s.len() == 40 || s.len() == 64)
        && s.bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
