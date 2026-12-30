use std::path::PathBuf;
use std::sync::{
    Arc,
    mpsc::{self, Receiver},
};
use std::thread;

use eframe::egui::{self, Color32, RichText, ScrollArea, Vec2};

use crate::git::{GitAction, GitStatus, ProjectGit};
use crate::theme::Palette;

enum GitReply {
    Status {
        status: Result<GitStatus, String>,
        feedback: String,
        failed: bool,
        reconcile: bool,
        clear_commit_msg: bool,
    },
    Diff {
        request_id: u64,
        result: Result<String, String>,
    },
}

#[derive(Clone, PartialEq, Eq)]
struct DiffSelection {
    area: String,
    path: String,
    label: String,
}

pub struct SourceControlPanel {
    pub open: bool,
    pub running: bool,
    root_folder: Option<PathBuf>,
    git: Option<Arc<ProjectGit>>,
    state: Option<Arc<GitStatus>>,
    feedback: String,
    feedback_error: bool,
    history_view: bool,
    selected_branch_ref: String,
    selected_remote: String,
    selection: Option<DiffSelection>,
    diff_lines: Vec<String>,
    diff_request_id: u64,
    commit_message: String,
    new_branch_name: String,
    remote_name: String,
    remote_url: String,
    author_name: String,
    author_email: String,
    rx: Option<Receiver<GitReply>>,
}

impl Default for SourceControlPanel {
    fn default() -> Self {
        Self {
            open: false,
            running: false,
            root_folder: None,
            git: None,
            state: None,
            feedback: String::new(),
            feedback_error: false,
            history_view: false,
            selected_branch_ref: String::new(),
            selected_remote: String::new(),
            selection: None,
            diff_lines: vec!["Select a file or commit to see its diff.".into()],
            diff_request_id: 0,
            commit_message: String::new(),
            new_branch_name: String::new(),
            remote_name: "origin".into(),
            remote_url: String::new(),
            author_name: String::new(),
            author_email: String::new(),
            rx: None,
        }
    }
}

impl SourceControlPanel {
    pub fn reset(&mut self, folder: Option<PathBuf>) {
        self.git = folder.as_ref().map(|f| Arc::new(ProjectGit::new(f)));
        self.root_folder = folder;
        self.state = None;
        self.feedback.clear();
        self.feedback_error = false;
        self.history_view = false;
        self.selection = None;
        self.diff_lines = vec!["Select a file or commit to see its diff.".into()];
        self.commit_message.clear();
        self.new_branch_name.clear();
        self.remote_name = "origin".into();
        self.remote_url.clear();
    }

    pub fn open_panel(&mut self, ctx: &egui::Context, folder: PathBuf, has_unsaved: bool) {
        if self.root_folder.as_ref() != Some(&folder) || self.git.is_none() {
            self.git = Some(Arc::new(ProjectGit::new(&folder)));
        }
        self.root_folder = Some(folder);
        self.open = true;
        self.run_op(ctx, None, has_unsaved);
    }

    /// Poll background Git worker; returns true if workspace files should be reconciled.
    pub fn poll(&mut self, ctx: &egui::Context) -> bool {
        let mut should_reconcile = false;
        let mut received = Vec::new();
        if let Some(rx) = &self.rx {
            while let Ok(msg) = rx.try_recv() {
                received.push(msg);
            }
        }
        for msg in received {
            match msg {
                GitReply::Status {
                    status,
                    feedback,
                    failed,
                    reconcile,
                    clear_commit_msg,
                } => {
                    self.running = false;
                    self.feedback = feedback;
                    self.feedback_error = failed;
                    if clear_commit_msg {
                        self.commit_message.clear();
                    }
                    if let Ok(st) = status {
                        let current_ref = if st.branch.is_empty() {
                            String::new()
                        } else {
                            format!("refs/heads/{}", st.branch)
                        };
                        self.selected_branch_ref = current_ref;
                        if self.selected_remote.is_empty()
                            || !st.remotes.contains(&self.selected_remote)
                        {
                            self.selected_remote = st
                                .remote
                                .clone()
                                .or_else(|| {
                                    st.remotes
                                        .iter()
                                        .find(|r| r.as_str() == "origin")
                                        .cloned()
                                })
                                .or_else(|| st.remotes.first().cloned())
                                .unwrap_or_default();
                        }
                        if self.author_name.is_empty() {
                            self.author_name = st.author.clone();
                        }
                        if self.author_email.is_empty() {
                            self.author_email = st.email.clone();
                        }
                        self.state = Some(Arc::new(st));
                        if let Some(sel) = self.selection.clone() {
                            self.request_diff(ctx, sel);
                        }
                    }
                    if reconcile {
                        should_reconcile = true;
                    }
                }
                GitReply::Diff { request_id, result } => {
                    if request_id == self.diff_request_id {
                        self.diff_lines = match result {
                            Ok(patch) if !patch.is_empty() => {
                                patch.lines().take(4000).map(str::to_string).collect()
                            }
                            Ok(_) => vec!["Git reported no line changes.".into()],
                            Err(e) => vec![e],
                        };
                    }
                }
            }
        }
        should_reconcile
    }

    fn run_op(&mut self, ctx: &egui::Context, action: Option<GitAction>, has_unsaved: bool) {
        if self.running {
            return;
        }
        let Some(folder) = self.root_folder.clone() else {
            return;
        };
        let git = self
            .git
            .get_or_insert_with(|| Arc::new(ProjectGit::new(&folder)))
            .clone();
        let needs_saved = matches!(
            action,
            Some(GitAction::Stage { .. } | GitAction::SwitchBranch { .. } | GitAction::Pull { .. })
        );
        if needs_saved && has_unsaved {
            self.feedback = "Close Source Control and save your source edits first.".into();
            self.feedback_error = true;
            return;
        }

        let (progress, success_msg, may_change_worktree, is_commit) = match &action {
            None => ("Reading Git status…", "", false, false),
            Some(GitAction::Init) => ("Initializing repository…", "Repository initialized.", false, false),
            Some(GitAction::Stage { .. }) => ("Staging changes…", "Changes staged.", false, false),
            Some(GitAction::Unstage { .. }) => ("Unstaging changes…", "Changes unstaged.", false, false),
            Some(GitAction::Commit { .. }) => ("Creating commit…", "Commit created.", false, true),
            Some(GitAction::SaveIdentity { .. }) => {
                ("Saving commit identity…", "Commit identity saved for this repository.", false, false)
            }
            Some(GitAction::CreateBranch { .. }) => ("Creating branch…", "Branch created.", false, false),
            Some(GitAction::SwitchBranch { .. }) => ("Switching branches…", "Branch switched.", true, false),
            Some(GitAction::SaveRemote { .. }) => ("Saving remote…", "Remote saved.", false, false),
            Some(GitAction::Fetch { .. }) => ("Fetching remote…", "Fetch complete.", false, false),
            Some(GitAction::Pull { .. }) => ("Pulling upstream changes…", "Pull complete.", true, false),
            Some(GitAction::Push { .. }) => ("Pushing commits…", "Push complete.", false, false),
        };

        let prev_head = self.state.as_ref().map(|s| s.head.clone()).unwrap_or_default();
        self.running = true;
        self.feedback = progress.into();
        self.feedback_error = false;

        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let ctx = ctx.clone();

        thread::spawn(move || {
            let mut failure: Option<String> = None;
            let mut clear_msg = false;
            if let Some(act) = action {
                match git.update(act) {
                    Ok(()) => {
                        if is_commit {
                            clear_msg = true;
                        }
                    }
                    Err(err) => failure = Some(err),
                }
            }
            let status = git.status();
            let reconcile = may_change_worktree
                && failure.is_none()
                && status
                    .as_ref()
                    .map(|s| s.head != prev_head)
                    .unwrap_or(false);
            let (fb, failed) = match (&failure, &status) {
                (Some(err), _) => (err.clone(), true),
                (None, Err(err)) => (err.clone(), true),
                (None, Ok(_)) => (
                    if !success_msg.is_empty() {
                        success_msg.to_string()
                    } else if has_unsaved {
                        "Save your source edits before staging, switching branches, or pulling."
                            .to_string()
                    } else {
                        String::new()
                    },
                    false,
                ),
            };
            let _ = tx.send(GitReply::Status {
                status,
                feedback: fb,
                failed,
                reconcile,
                clear_commit_msg: clear_msg,
            });
            ctx.request_repaint();
        });
    }

    fn request_diff(&mut self, ctx: &egui::Context, sel: DiffSelection) {
        let Some(folder) = self.root_folder.clone() else {
            return;
        };
        let git = self
            .git
            .get_or_insert_with(|| Arc::new(ProjectGit::new(&folder)))
            .clone();
        self.diff_request_id += 1;
        let req_id = self.diff_request_id;
        self.selection = Some(sel.clone());
        self.diff_lines = vec!["Loading diff…".into()];

        let (tx, rx) = mpsc::channel();
        // If no op is running, attach this receiver directly
        if !self.running {
            self.rx = Some(rx);
        }
        let ctx = ctx.clone();
        thread::spawn(move || {
            let result = git.diff(&sel.area, &sel.path);
            let _ = tx.send(GitReply::Diff {
                request_id: req_id,
                result,
            });
            ctx.request_repaint();
        });
    }

    pub fn show(&mut self, ctx: &egui::Context, palette: &Palette, has_unsaved: bool) {
        if !self.open {
            return;
        }
        let mut is_open = self.open;
        let mut pending_action: Option<Option<GitAction>> = None;
        let mut pending_diff: Option<DiffSelection> = None;

        egui::Window::new("Source Control")
            .open(&mut is_open)
            .collapsible(false)
            .resizable(true)
            .default_size(Vec2::new(920.0, 620.0))
            .min_size(Vec2::new(620.0, 420.0))
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                // Header info + Refresh button
                ui.horizontal(|ui| {
                    if let Some(st) = &self.state {
                        if st.state == "ready" {
                            let cur = if st.branch.is_empty() {
                                "Detached HEAD"
                            } else {
                                &st.branch
                            };
                            let tracking = if !st.upstream.is_empty() {
                                format!(
                                    " · {} · {} ahead, {} behind",
                                    st.upstream, st.ahead, st.behind
                                )
                            } else {
                                String::new()
                            };
                            let head_note = if st.head.is_empty() {
                                " · No commits yet"
                            } else {
                                ""
                            };
                            ui.label(
                                RichText::new(format!(
                                    "{cur}{head_note}{tracking} · {}",
                                    st.name
                                ))
                                .color(palette.muted)
                                .size(12.0),
                            );
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(!self.running, egui::Button::new("Refresh"))
                            .clicked()
                        {
                            pending_action = Some(None);
                        }
                    });
                });

                if !self.feedback.is_empty() {
                    let color = if self.feedback_error {
                        palette.error
                    } else {
                        palette.muted
                    };
                    ui.label(RichText::new(&self.feedback).color(color).size(12.0));
                }
                ui.separator();

                let Some(st) = self.state.clone() else {
                    ui.label("Loading repository status…");
                    return;
                };

                if st.state != "ready" {
                    ui.add_space(12.0);
                    ui.label(
                        "Initialize a Git repository in this project folder to start tracking changes.",
                    );
                    ui.add_space(8.0);
                    if ui
                        .add_enabled(
                            !self.running,
                            egui::Button::new(
                                RichText::new("Initialize repository").color(palette.on_green),
                            )
                            .fill(palette.green),
                        )
                        .clicked()
                    {
                        pending_action = Some(Some(GitAction::Init));
                    }
                    return;
                }

                // Branch & Remote Toolbar
                ui.add_enabled_ui(!self.running, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Branch:");
                        let selected_label = st
                            .branches
                            .iter()
                            .find(|b| b.r#ref == self.selected_branch_ref)
                            .map(|b| b.name.as_str())
                            .unwrap_or(if st.branch.is_empty() {
                                "Detached HEAD"
                            } else {
                                &st.branch
                            });
                        egui::ComboBox::from_id_salt("git_branch_combo")
                            .selected_text(selected_label)
                            .width(170.0)
                            .show_ui(ui, |ui| {
                                for b in &st.branches {
                                    let prefix = if b.local { "" } else { "[remote] " };
                                    ui.selectable_value(
                                        &mut self.selected_branch_ref,
                                        b.r#ref.clone(),
                                        format!("{prefix}{}", b.name),
                                    );
                                }
                            });
                        let current_ref = if st.branch.is_empty() {
                            String::new()
                        } else {
                            format!("refs/heads/{}", st.branch)
                        };
                        if ui
                            .add_enabled(
                                !self.selected_branch_ref.is_empty()
                                    && self.selected_branch_ref != current_ref,
                                egui::Button::new("Switch"),
                            )
                            .clicked()
                        {
                            pending_action = Some(Some(GitAction::SwitchBranch {
                                r#ref: self.selected_branch_ref.clone(),
                            }));
                        }

                        ui.separator();
                        ui.label("Remote:");
                        egui::ComboBox::from_id_salt("git_remote_combo")
                            .selected_text(if self.selected_remote.is_empty() {
                                "No remotes"
                            } else {
                                &self.selected_remote
                            })
                            .width(110.0)
                            .show_ui(ui, |ui| {
                                for r in &st.remotes {
                                    ui.selectable_value(
                                        &mut self.selected_remote,
                                        r.clone(),
                                        r,
                                    );
                                }
                            });
                        if ui
                            .add_enabled(!self.selected_remote.is_empty(), egui::Button::new("Fetch"))
                            .clicked()
                        {
                            pending_action = Some(Some(GitAction::Fetch {
                                remote: self.selected_remote.clone(),
                            }));
                        }
                        if ui
                            .add_enabled(
                                !st.branch.is_empty() && st.target.is_some(),
                                egui::Button::new("Pull"),
                            )
                            .clicked()
                        {
                            pending_action = Some(Some(GitAction::Pull {
                                remote: (!self.selected_remote.is_empty())
                                    .then(|| self.selected_remote.clone()),
                            }));
                        }
                        let can_push = !st.branch.is_empty()
                            && !st.head.is_empty()
                            && (st.remote.as_ref().is_some_and(|r| st.remotes.contains(r))
                                || !self.selected_remote.is_empty());
                        if ui
                            .add_enabled(can_push, egui::Button::new("Push"))
                            .clicked()
                        {
                            pending_action = Some(Some(GitAction::Push {
                                remote: (!self.selected_remote.is_empty())
                                    .then(|| self.selected_remote.clone()),
                            }));
                        }
                    });

                    // Collapsible Settings (New branch / Remote / Identity)
                    ui.horizontal_wrapped(|ui| {
                        ui.collapsing("New branch", |ui| {
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.new_branch_name)
                                        .hint_text("revise-methods")
                                        .desired_width(150.0),
                                );
                                if ui.button("Create and switch").clicked()
                                    && !self.new_branch_name.trim().is_empty()
                                {
                                    let name = self.new_branch_name.trim().to_string();
                                    self.new_branch_name.clear();
                                    pending_action = Some(Some(GitAction::CreateBranch { name }));
                                }
                            });
                        });
                        ui.collapsing("Remote settings", |ui| {
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.remote_name)
                                        .hint_text("origin")
                                        .desired_width(80.0),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.remote_url)
                                        .hint_text("https://github.com/owner/project.git")
                                        .desired_width(240.0),
                                );
                                if ui.button("Save remote").clicked() {
                                    pending_action = Some(Some(GitAction::SaveRemote {
                                        name: self.remote_name.trim().to_string(),
                                        url: self.remote_url.trim().to_string(),
                                    }));
                                }
                            });
                        });
                        ui.collapsing("Commit identity", |ui| {
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.author_name)
                                        .hint_text("Name")
                                        .desired_width(130.0),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.author_email)
                                        .hint_text("email@example.com")
                                        .desired_width(170.0),
                                );
                                if ui.button("Save").clicked() {
                                    pending_action = Some(Some(GitAction::SaveIdentity {
                                        name: self.author_name.clone(),
                                        email: self.author_email.clone(),
                                    }));
                                }
                            });
                        });
                    });

                    ui.separator();

                    // Main Inspector: Left lists + Right diff
                    let inspector_height = (ui.available_height() - 68.0).max(180.0);
                    ui.allocate_ui(Vec2::new(ui.available_width(), inspector_height), |ui| {
                        ui.columns(2, |cols| {
                            // Left: Changes / History
                            cols[0].horizontal(|ui| {
                                if ui.selectable_label(!self.history_view, "Changes").clicked() {
                                    self.history_view = false;
                                }
                                if ui.selectable_label(self.history_view, "History").clicked() {
                                    self.history_view = true;
                                }
                            });
                            cols[0].separator();
                            ScrollArea::vertical()
                                .id_salt("git_left_scroll")
                                .max_height(inspector_height - 32.0)
                                .show(&mut cols[0], |ui| {
                                    if !self.history_view {
                                        let staged: Vec<_> = st
                                            .changes
                                            .iter()
                                            .filter(|c| c.area == "staged")
                                            .collect();
                                        let working: Vec<_> = st
                                            .changes
                                            .iter()
                                            .filter(|c| c.area == "working")
                                            .collect();

                                        ui.horizontal(|ui| {
                                            ui.strong("Staged");
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui
                                                        .add_enabled(
                                                            !staged.is_empty(),
                                                            egui::Button::new("Unstage all").small(),
                                                        )
                                                        .clicked()
                                                    {
                                                        pending_action =
                                                            Some(Some(GitAction::Unstage {
                                                                path: None,
                                                            }));
                                                    }
                                                },
                                            );
                                        });
                                        if staged.is_empty() {
                                            ui.label(
                                                RichText::new("No staged changes")
                                                    .color(palette.muted)
                                                    .size(12.0),
                                            );
                                        }
                                        for c in &staged {
                                            let label = match &c.original {
                                                Some(o) => format!("{o} → {}", c.path),
                                                None => c.path.clone(),
                                            };
                                            let selected = self.selection.as_ref().is_some_and(|s| {
                                                s.area == "staged" && s.path == c.path
                                            });
                                            ui.horizontal(|ui| {
                                                if ui
                                                    .selectable_label(
                                                        selected,
                                                        format!("{}  {label}", c.code),
                                                    )
                                                    .clicked()
                                                {
                                                    pending_diff = Some(DiffSelection {
                                                        area: "staged".into(),
                                                        path: c.path.clone(),
                                                        label: label.clone(),
                                                    });
                                                }
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(egui::Align::Center),
                                                    |ui| {
                                                        if ui.small_button("−").clicked() {
                                                            pending_action =
                                                                Some(Some(GitAction::Unstage {
                                                                    path: Some(c.path.clone()),
                                                                }));
                                                        }
                                                    },
                                                );
                                            });
                                        }

                                        ui.add_space(10.0);
                                        ui.horizontal(|ui| {
                                            ui.strong("Working tree");
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui
                                                        .add_enabled(
                                                            !working.is_empty(),
                                                            egui::Button::new("Stage all").small(),
                                                        )
                                                        .clicked()
                                                    {
                                                        pending_action =
                                                            Some(Some(GitAction::Stage {
                                                                path: None,
                                                            }));
                                                    }
                                                },
                                            );
                                        });
                                        if working.is_empty() {
                                            ui.label(
                                                RichText::new("No working tree changes")
                                                    .color(palette.muted)
                                                    .size(12.0),
                                            );
                                        }
                                        for c in &working {
                                            let label = match &c.original {
                                                Some(o) => format!("{o} → {}", c.path),
                                                None => c.path.clone(),
                                            };
                                            let selected = self.selection.as_ref().is_some_and(|s| {
                                                s.area == "working" && s.path == c.path
                                            });
                                            ui.horizontal(|ui| {
                                                if ui
                                                    .selectable_label(
                                                        selected,
                                                        format!("{}  {label}", c.code),
                                                    )
                                                    .clicked()
                                                {
                                                    pending_diff = Some(DiffSelection {
                                                        area: "working".into(),
                                                        path: c.path.clone(),
                                                        label: label.clone(),
                                                    });
                                                }
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(egui::Align::Center),
                                                    |ui| {
                                                        if ui.small_button("+").clicked() {
                                                            pending_action =
                                                                Some(Some(GitAction::Stage {
                                                                    path: Some(c.path.clone()),
                                                                }));
                                                        }
                                                    },
                                                );
                                            });
                                        }
                                    } else {
                                        if st.history.is_empty() {
                                            ui.label(
                                                RichText::new("No commits yet")
                                                    .color(palette.muted)
                                                    .size(12.0),
                                            );
                                        }
                                        for commit in &st.history {
                                            let short = &commit.hash[..commit.hash.len().min(8)];
                                            let selected = self.selection.as_ref().is_some_and(|s| {
                                                s.area == "commit" && s.path == commit.hash
                                            });
                                            let title = format!(
                                                "{}\n{} · {} · {}",
                                                commit.subject, short, commit.author, commit.date
                                            );
                                            if ui.selectable_label(selected, title).clicked() {
                                                pending_diff = Some(DiffSelection {
                                                    area: "commit".into(),
                                                    path: commit.hash.clone(),
                                                    label: format!("{short} · {}", commit.subject),
                                                });
                                            }
                                        }
                                    }
                                });

                            // Right: Diff viewer
                            let diff_title = self
                                .selection
                                .as_ref()
                                .map(|s| s.label.as_str())
                                .unwrap_or("Diff");
                            cols[1].strong(diff_title);
                            cols[1].separator();
                            ScrollArea::both()
                                .id_salt("git_diff_scroll")
                                .max_height(inspector_height - 32.0)
                                .show_rows(
                                    &mut cols[1],
                                    16.0,
                                    self.diff_lines.len(),
                                    |ui, row_range| {
                                        for line in &self.diff_lines[row_range] {
                                            let (fg, bg) = if line.starts_with('+')
                                                && !line.starts_with("+++")
                                            {
                                                (palette.active_ink, Some(palette.green_soft))
                                            } else if line.starts_with('-')
                                                && !line.starts_with("---")
                                            {
                                                (palette.error, Some(palette.error_surface))
                                            } else if line.starts_with("@@") {
                                                (palette.syntax_name, None)
                                            } else {
                                                (palette.ink, None)
                                            };
                                            let mut rt = RichText::new(line)
                                                .monospace()
                                                .size(11.5)
                                                .color(fg);
                                            if let Some(bg_c) = bg {
                                                rt = rt.background_color(bg_c);
                                            }
                                            ui.label(rt);
                                        }
                                    },
                                );
                        });
                    });

                    ui.separator();
                    // Commit form
                    let has_staged = st.changes.iter().any(|c| c.area == "staged");
                    let has_conflict = st.changes.iter().any(|c| c.code == 'U');
                    ui.horizontal(|ui| {
                        ui.label("Commit message:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.commit_message)
                                .hint_text("Describe what changed")
                                .desired_width((ui.available_width() - 175.0).max(160.0)),
                        );
                        let can_commit =
                            has_staged && !has_conflict && !self.commit_message.trim().is_empty();
                        let btn = egui::Button::new(
                            RichText::new("Commit staged changes").color(if can_commit {
                                palette.on_green
                            } else {
                                Color32::GRAY
                            }),
                        )
                        .fill(if can_commit {
                            palette.green
                        } else {
                            palette.hover
                        });
                        if ui.add_enabled(can_commit, btn).clicked() {
                            pending_action = Some(Some(GitAction::Commit {
                                message: self.commit_message.clone(),
                            }));
                        }
                    });
                });
            });

        self.open = is_open;
        if let Some(act) = pending_action {
            self.run_op(ctx, act, has_unsaved);
        }
        if let Some(sel) = pending_diff {
            self.request_diff(ctx, sel);
        }
    }
}
