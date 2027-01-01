//! This build script copies the `memory.x` file from the crate root into
//! a directory where the linker can always find it at build time.
//! For many projects this is optional, as the linker always searches the
//! project root directory -- wherever `Cargo.toml` is. However, if you
//! are using a workspace or have a more complicated build setup, this
//! build script becomes required.
//!
//! It also passes the git commit to the firmware as `GIT_HASH`.

use std::env;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    // Put `memory.x` in our output directory and ensure it's
    // on the linker search path.
    let out = &PathBuf::from(env::var_os("OUT_DIR").unwrap());
    File::create(out.join("memory.x"))
        .unwrap()
        .write_all(include_bytes!("memory.x"))
        .unwrap();
    println!("cargo:rustc-link-search={}", out.display());

    // Everything that ends up in the firmware. A change or a new commit must
    // update the version shown on the display.
    const SOURCES: [&str; 6] = [
        "src",
        "Cargo.toml",
        "Cargo.lock",
        "build.rs",
        "memory.x",
        ".cargo",
    ];
    for path in SOURCES {
        println!("cargo:rerun-if-changed={path}");
    }
    // The log of HEAD changes with every commit, checkout and pull.
    println!("cargo:rerun-if-changed=.git/logs/HEAD");

    let output = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .unwrap();
    let git_hash = String::from_utf8(output.stdout).unwrap();
    let dirty = Command::new("git")
        .args(["status", "--porcelain", "--"])
        .args(SOURCES)
        .output()
        .unwrap();
    let suffix = if dirty.stdout.is_empty() { "" } else { "+dev" };
    println!("cargo:rustc-env=GIT_HASH={}{}", git_hash.trim(), suffix);
}
