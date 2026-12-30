//! Puts the icons into the Windows program.

use std::{env, path::Path, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-changed=installer/windows/bolo.rc");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = env::var("OUT_DIR").unwrap();
    let object = Path::new(&out).join("bolo-resources.o");
    let made = ["x86_64-w64-mingw32-windres", "windres"]
        .iter()
        .any(|tool| {
            Command::new(tool)
                .args(["installer/windows/bolo.rc", "-O", "coff", "-o"])
                .arg(&object)
                .status()
                .is_ok_and(|done| done.success())
        });
    assert!(made, "windres is needed for the icons");
    println!("cargo:rustc-link-arg-bins={}", object.display());
}
