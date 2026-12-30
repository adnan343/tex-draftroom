use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    if env::var("PROFILE").as_deref() != Ok("release") {
        return;
    }

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_os == "linux" {
        let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
        let ld_script = out_dir.join("discard-eh.ld");
        // Release builds use panic = "abort"; discarding unused unwind/comment sections
        // saves >1 MB of dead metadata without affecting runtime behavior or debug/test builds.
        fs::write(
            &ld_script,
            "SECTIONS {\n  /DISCARD/ : {\n    *(.eh_frame)\n    *(.eh_frame_hdr)\n    *(.gcc_except_table*)\n    *(.comment)\n    *(.annobin.notes)\n    *(.gnu.build.attributes*)\n  }\n}\nINSERT AFTER .rodata;\n",
        )
        .expect("write linker script");
        println!(
            "cargo:rustc-link-arg-bin=tex-draftroom=-Wl,-T,{}",
            ld_script.display()
        );
        println!("cargo:rustc-link-arg-bin=tex-draftroom=-Wl,--gc-sections");
        println!("cargo:rustc-link-arg-bin=tex-draftroom=-Wl,--as-needed");
        println!("cargo:rustc-link-arg-bin=tex-draftroom=-Wl,--strip-all");

        // Enable Identical Code Folding when the active linker (e.g. rust-lld) supports it.
        if probe_rustc_link_arg(&out_dir, "-Wl,--icf=all") {
            println!("cargo:rustc-link-arg-bin=tex-draftroom=-Wl,--icf=all");
        }
    } else if target_os == "macos" {
        println!("cargo:rustc-link-arg-bin=tex-draftroom=-Wl,-dead_strip");
    } else if target_os == "windows" && target_env == "msvc" {
        println!("cargo:rustc-link-arg-bin=tex-draftroom=/OPT:REF");
        println!("cargo:rustc-link-arg-bin=tex-draftroom=/OPT:ICF");
    }
}

fn probe_rustc_link_arg(out_dir: &PathBuf, arg: &str) -> bool {
    let rustc = env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let src = out_dir.join("probe_icf.rs");
    let bin = out_dir.join("probe_icf_bin");
    if fs::write(&src, "fn main() {}\n").is_err() {
        return false;
    }
    let ok = Command::new(rustc)
        .arg(&src)
        .arg("--crate-type=bin")
        .arg("-o")
        .arg(&bin)
        .arg(format!("-Clink-arg={arg}"))
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let _ = fs::remove_file(&src);
    let _ = fs::remove_file(&bin);
    ok
}
