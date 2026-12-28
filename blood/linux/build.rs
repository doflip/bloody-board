use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let core_target = manifest.join("../core/target");
    println!("cargo:rustc-link-search=native={}", core_target.display());
    println!("cargo:rustc-link-arg=-Wl,-rpath,{}", core_target.display());
    println!("cargo:rerun-if-changed=../core/target/libbloody_board_core.so");
}
