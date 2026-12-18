#![cfg(unix)]

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use draftroom::full_tex::{FullTexInstaller, InstallPhase};
use draftroom::workspace::{TexOptions, ToolchainSource, tex_platform, toolchain};

#[cfg(unix)]
fn write_executable(path: &std::path::Path, content: &str) {
    use std::os::unix::fs::PermissionsExt;
    fs::write(path, content).unwrap();
    let mut perms = fs::metadata(path).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms).unwrap();
}

#[test]
#[cfg(unix)]
fn full_tex_resumes_and_activates_only_after_success() {
    let Some(platform) = tex_platform() else {
        return;
    };
    let dir = tempfile::Builder::new()
        .prefix("Draftroom full test ")
        .tempdir()
        .unwrap();
    let bundle = dir.path().join("compact");
    let bin = bundle.join("bin").join(platform);
    let db = bundle.join("tlpkg").join("texlive.tlpdb");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(db.parent().unwrap()).unwrap();
    fs::write(&db, "name collection-basic\n").unwrap();
    write_executable(&bin.join("latexmk"), "#!/bin/sh\nexit 0\n");

    let script = r#"#!/bin/sh
echo "$2" >> attempts
if [ ! -f retry ]; then
  echo "Simulated network error" >&2
  exit 1
fi
echo "[1/1, 00:00/00:00] install: scheme-full [1k]"
printf 'name collection-basic\n\nname scheme-full\n' > tlpkg/texlive.tlpdb
exit 0
"#;
    write_executable(&bin.join("tlmgr"), script);

    let managed = dir.path().join("private").join("texlive");
    let states = Arc::new(Mutex::new(Vec::new()));
    let states_clone = states.clone();

    let regional = "https://mirrors.sukhala.in/ctan/systems/texlive/tlnet".to_string();
    let regional_clone = regional.clone();
    let installer = FullTexInstaller::with_options(
        Some(bundle.clone()),
        managed.clone(),
        Duration::from_secs(5),
        Arc::new(move |_| Some(regional_clone.clone())),
        move |s| states_clone.lock().unwrap().push(s),
    );

    assert_eq!(installer.start().unwrap().phase, InstallPhase::Preparing);
    installer.wait();
    assert_eq!(installer.state().phase, InstallPhase::Error);
    assert!(!managed.exists());

    let stage: PathBuf = installer.stage_path().unwrap();
    fs::write(stage.join("retry"), "").unwrap();

    installer.start().unwrap();
    installer.wait();
    assert_eq!(installer.state().phase, InstallPhase::Complete);
    assert!(managed.exists());

    let tools = toolchain(&TexOptions {
        bundle: Some(bundle),
        cache: Some(dir.path().join("cache")),
        managed: Some(managed.clone()),
    });
    assert_eq!(tools.source, Some(ToolchainSource::Managed));
    assert_eq!(fs::read_to_string(&db).unwrap(), "name collection-basic\n");
}
