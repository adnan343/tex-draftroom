use std::fs;
use std::path::Path;
use std::process::Command;

use draftroom::git::{GitAction, ProjectGit};

fn git_cmd(cwd: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "core.autocrlf=false", "-C"])
        .arg(cwd)
        .args(args)
        .output()
        .expect("git command failed");
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn git_tracks_literal_paths_and_keeps_staged_and_working_distinct() {
    let parent = tempfile::Builder::new()
        .prefix("draftroom-git-")
        .tempdir()
        .unwrap();
    let folder = parent.path().join("paper draft");
    fs::create_dir_all(&folder).unwrap();
    let project = ProjectGit::new(&folder);

    assert_eq!(project.status().unwrap().state, "uninitialized");
    project.update(GitAction::Init).unwrap();
    project
        .update(GitAction::SaveIdentity {
            name: "Draftroom Test".into(),
            email: "draftroom@example.test".into(),
        })
        .unwrap();

    let file_path = "[draft] café.tex";
    fs::create_dir_all(folder.join("sections")).unwrap();
    fs::write(folder.join(file_path), "First draft\n").unwrap();
    fs::write(folder.join(".gitignore"), "*.aux\n").unwrap();
    fs::write(folder.join("output.aux"), "Generated output\n").unwrap();

    let nested = ProjectGit::new(folder.join("sections"));
    let initial = nested.status().unwrap();
    assert_eq!(initial.branch, "main");
    assert_eq!(initial.head, "");
    let mut paths: Vec<String> = initial.changes.iter().map(|c| c.path.clone()).collect();
    paths.sort();
    assert_eq!(paths, vec![".gitignore".to_string(), file_path.to_string()]);
    assert!(nested.diff("working", file_path).unwrap().contains("+First draft"));

    nested
        .update(GitAction::Stage {
            path: Some(file_path.into()),
        })
        .unwrap();
    nested
        .update(GitAction::Unstage {
            path: Some(file_path.into()),
        })
        .unwrap();
    assert_eq!(fs::read_to_string(folder.join(file_path)).unwrap(), "First draft\n");
    assert_eq!(git_cmd(&folder, &["ls-files"]), "");

    project.update(GitAction::Stage { path: None }).unwrap();
    fs::write(folder.join(file_path), "Second draft\n").unwrap();
    assert!(project.diff("staged", file_path).unwrap().contains("+First draft"));
    assert!(project.diff("working", file_path).unwrap().contains("+Second draft"));

    project
        .update(GitAction::Commit {
            message: "Write the first draft".into(),
        })
        .unwrap();
    let after = project.status().unwrap();
    assert_eq!(after.history[0].subject, "Write the first draft");
    assert_eq!(after.history[0].author, "Draftroom Test");
    assert_eq!(after.changes.len(), 1);
    assert_eq!(after.changes[0].path, file_path);
    assert_eq!(after.changes[0].code, 'M');
    assert_eq!(after.changes[0].area, "working");
    assert!(
        project
            .diff("commit", &after.history[0].hash)
            .unwrap()
            .contains("+First draft")
    );

    fs::write(folder.join(file_path), "First draft\n").unwrap();
    git_cmd(&folder, &["mv", "--", file_path, "renamed draft.tex"]);
    let st = project.status().unwrap();
    let rename = st.changes.iter().find(|c| c.area == "staged").unwrap();
    assert_eq!(rename.original.as_deref(), Some(file_path));
    assert_eq!(rename.code, 'R');
    assert!(
        project
            .diff("staged", &rename.path)
            .unwrap()
            .contains("rename from ")
    );
    project
        .update(GitAction::Unstage {
            path: Some(rename.path.clone()),
        })
        .unwrap();
    assert_eq!(git_cmd(&folder, &["diff", "--cached"]), "");
    assert_eq!(
        fs::read_to_string(folder.join(&rename.path)).unwrap(),
        "First draft\n"
    );
}

#[test]
fn git_publishes_tracks_remotes_and_pulls_fast_forward_only() {
    let parent = tempfile::Builder::new()
        .prefix("draftroom-git-net-")
        .tempdir()
        .unwrap();
    let folder = parent.path().join("paper draft");
    let remote = parent.path().join("upstream.git");
    let other = parent.path().join("collaborator");
    fs::create_dir_all(&folder).unwrap();
    git_cmd(parent.path(), &["init", "--bare", remote.to_str().unwrap()]);

    let project = ProjectGit::new(&folder);
    project.update(GitAction::Init).unwrap();
    project
        .update(GitAction::SaveIdentity {
            name: "Draftroom Test".into(),
            email: "draftroom@example.test".into(),
        })
        .unwrap();
    project
        .update(GitAction::SaveRemote {
            name: "origin".into(),
            url: remote.to_string_lossy().into_owned(),
        })
        .unwrap();
    fs::write(folder.join("main.tex"), "First draft\n").unwrap();
    project.update(GitAction::Stage { path: None }).unwrap();
    project
        .update(GitAction::Commit {
            message: "Initial draft".into(),
        })
        .unwrap();
    project
        .update(GitAction::Push {
            remote: Some("origin".into()),
        })
        .unwrap();
    assert_eq!(project.status().unwrap().upstream, "origin/main");

    git_cmd(
        parent.path(),
        &["clone", remote.to_str().unwrap(), other.to_str().unwrap()],
    );
    git_cmd(&other, &["config", "user.name", "Draftroom Test"]);
    git_cmd(&other, &["config", "user.email", "draftroom@example.test"]);
    git_cmd(&other, &["switch", "-c", "review"]);
    fs::write(other.join("review.tex"), "Review comments\n").unwrap();
    git_cmd(&other, &["add", "review.tex"]);
    git_cmd(&other, &["commit", "-m", "Add review"]);
    git_cmd(&other, &["push", "origin", "review"]);

    project
        .update(GitAction::Fetch {
            remote: "origin".into(),
        })
        .unwrap();
    project
        .update(GitAction::SwitchBranch {
            r#ref: "refs/remotes/origin/review".into(),
        })
        .unwrap();
    assert_eq!(project.status().unwrap().upstream, "origin/review");
    assert_eq!(
        fs::read_to_string(folder.join("review.tex"))
            .unwrap()
            .replace("\r\n", "\n"),
        "Review comments\n"
    );
    project
        .update(GitAction::SwitchBranch {
            r#ref: "refs/heads/main".into(),
        })
        .unwrap();
    assert!(!folder.join("review.tex").exists());

    git_cmd(&other, &["switch", "main"]);
    fs::write(other.join("main.tex"), "Collaborator revision\n").unwrap();
    git_cmd(&other, &["commit", "-am", "Revise draft"]);
    git_cmd(&other, &["push", "origin", "main"]);
    project.update(GitAction::Pull { remote: None }).unwrap();
    assert_eq!(
        fs::read_to_string(folder.join("main.tex"))
            .unwrap()
            .replace("\r\n", "\n"),
        "Collaborator revision\n"
    );

    fs::write(folder.join("main.tex"), "Local revision\n").unwrap();
    project
        .update(GitAction::Stage {
            path: Some("main.tex".into()),
        })
        .unwrap();
    project
        .update(GitAction::Commit {
            message: "Edit locally".into(),
        })
        .unwrap();
    fs::write(other.join("main.tex"), "Another collaborator revision\n").unwrap();
    git_cmd(&other, &["commit", "-am", "Edit upstream"]);
    git_cmd(&other, &["push", "origin", "main"]);
    let err = project.update(GitAction::Pull { remote: None }).unwrap_err();
    assert!(err.to_ascii_lowercase().contains("fast-forward"), "Got: {err}");
    let diverged = project.status().unwrap();
    assert_eq!(diverged.ahead, 1);
    assert_eq!(diverged.behind, 1);
}

#[test]
fn git_reports_merge_conflicts_and_stages_resolution() {
    let parent = tempfile::Builder::new()
        .prefix("draftroom-git-conflict-")
        .tempdir()
        .unwrap();
    let folder = parent.path().join("paper draft");
    fs::create_dir_all(&folder).unwrap();
    let project = ProjectGit::new(&folder);
    project.update(GitAction::Init).unwrap();
    project
        .update(GitAction::SaveIdentity {
            name: "Draftroom Test".into(),
            email: "draftroom@example.test".into(),
        })
        .unwrap();
    fs::write(folder.join("main.tex"), "Initial source\n").unwrap();
    project.update(GitAction::Stage { path: None }).unwrap();
    project
        .update(GitAction::Commit {
            message: "Initial draft".into(),
        })
        .unwrap();
    project
        .update(GitAction::CreateBranch {
            name: "revision".into(),
        })
        .unwrap();
    fs::write(folder.join("main.tex"), "Revision source\n").unwrap();
    project.update(GitAction::Stage { path: None }).unwrap();
    project
        .update(GitAction::Commit {
            message: "Revise draft".into(),
        })
        .unwrap();
    project
        .update(GitAction::SwitchBranch {
            r#ref: "refs/heads/main".into(),
        })
        .unwrap();
    fs::write(folder.join("main.tex"), "Main branch source\n").unwrap();
    project.update(GitAction::Stage { path: None }).unwrap();
    project
        .update(GitAction::Commit {
            message: "Edit main draft".into(),
        })
        .unwrap();

    let merge_status = Command::new("git")
        .args(["-C", folder.to_str().unwrap(), "merge", "revision"])
        .status()
        .unwrap();
    assert!(!merge_status.success());

    let st = project.status().unwrap();
    assert_eq!(st.changes.len(), 1);
    assert_eq!(st.changes[0].path, "main.tex");
    assert_eq!(st.changes[0].code, 'U');
    assert_eq!(st.changes[0].area, "working");

    fs::write(folder.join("main.tex"), "Reconciled source\n").unwrap();
    project
        .update(GitAction::Stage {
            path: Some("main.tex".into()),
        })
        .unwrap();
    project
        .update(GitAction::Commit {
            message: "Resolve the two drafts".into(),
        })
        .unwrap();
    let parents = git_cmd(&folder, &["rev-list", "--parents", "-1", "HEAD"]);
    assert_eq!(parents.split_whitespace().count(), 3);
    assert!(project.status().unwrap().changes.is_empty());
}
