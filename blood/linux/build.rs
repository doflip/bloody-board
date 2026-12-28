use std::path::PathBuf;
use std::process::Command;

fn git_output(dir: &std::path::Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git").current_dir(dir).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

fn detect_blood_build() -> String {
    let mut candidates = Vec::new();
    if let Some(bin) = std::env::var_os("BLOOD_BIN") {
        candidates.push(PathBuf::from(bin));
    }
    candidates.push(PathBuf::from("blood"));
    if let Some(home) = std::env::var_os("HOME") {
        candidates.push(PathBuf::from(home).join(".blood/bin/blood"));
    }

    for candidate in candidates {
        if let Ok(output) = Command::new(&candidate).arg("--version").output()
            && output.status.success()
        {
            let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !text.is_empty() {
                return text.strip_prefix("blood ").unwrap_or(&text).trim().to_string();
            }
        }
    }
    "unknown".to_string()
}

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let core_target = manifest.join("../core/target");
    println!("cargo:rustc-link-search=native={}", core_target.display());
    println!("cargo:rustc-link-arg=-Wl,-rpath,{}", core_target.display());
    println!("cargo:rerun-if-changed=../core/target/libbloody_board_core.so");
    println!("cargo:rerun-if-env-changed=BLOOD_BIN");

    if let Some(head_path) = git_output(&manifest, &["rev-parse", "--git-path", "HEAD"]) {
        println!("cargo:rerun-if-changed={head_path}");
    }
    if let Some(sym_ref) = git_output(&manifest, &["symbolic-ref", "-q", "HEAD"])
        && let Some(ref_path) = git_output(&manifest, &["rev-parse", "--git-path", &sym_ref])
    {
        println!("cargo:rerun-if-changed={ref_path}");
    }

    let pkg_version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.1.0".to_string());
    let app_version = match git_output(&manifest, &["rev-parse", "--short", "HEAD"]) {
        Some(sha) => format!("{pkg_version}+{sha}"),
        None => pkg_version,
    };
    let blood_build = detect_blood_build();

    println!("cargo:rustc-env=BLOODY_BOARD_VERSION={app_version}");
    println!("cargo:rustc-env=BLOOD_BUILD={blood_build}");
}
