//! Compiles in this command's build stamp (specs/123, research R3):
//! `SESH_BUILD` when given (as `make setup` gives it), else what
//! `scripts/build-stamp.sh` prints, else `none`. Never fails the build.

use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=SESH_BUILD");
    let manifest = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
    let root = Path::new(&manifest).join("../..");
    for watched in [".git/HEAD", ".git/index", "scripts/build-stamp.sh"] {
        let p = root.join(watched);
        if p.exists() {
            println!("cargo:rerun-if-changed={}", p.display());
        }
    }
    let stamp = std::env::var("SESH_BUILD")
        .ok()
        .filter(|s| valid(s))
        .or_else(|| {
            let out = Command::new("bash")
                .arg(root.join("scripts/build-stamp.sh"))
                .output()
                .ok()?;
            let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
            (out.status.success() && valid(&s)).then_some(s)
        })
        .unwrap_or_else(|| "none".into());
    println!("cargo:rustc-env=SESH_BUILD={stamp}");
}

/// A stamp's characters: hex, `+`, `-` and the words in it.
fn valid(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 80
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-')
}
