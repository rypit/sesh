//! Seam: macOS's Time Machine, through `tmutil` (specs/082 FR-005).
//! It only reads: whether a path is left out of the machine's backups.

use std::path::Path;
use std::process::Command;

pub trait TimeMachine {
    /// Whether Time Machine leaves `path` out of its backups. `None` off
    /// macOS, without `tmutil`, or when its answer can't be read.
    fn excluded(&self, path: &Path) -> Option<bool>;
}

pub struct Tmutil;

impl TimeMachine for Tmutil {
    fn excluded(&self, path: &Path) -> Option<bool> {
        if !cfg!(target_os = "macos") {
            return None;
        }
        let out = Command::new("tmutil")
            .arg("isexcluded")
            .arg(path)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        excluded(&String::from_utf8_lossy(&out.stdout))
    }
}

/// `tmutil isexcluded`'s answer: `[Excluded]` or `[Included]` before the
/// path; anything else is unread.
pub fn excluded(stdout: &str) -> Option<bool> {
    let first = stdout.trim_start();
    if first.starts_with("[Excluded]") {
        Some(true)
    } else if first.starts_with("[Included]") {
        Some(false)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tmutils_answer() {
        assert_eq!(excluded("[Excluded]    /Users/ana/sesh\n"), Some(true));
        assert_eq!(excluded("[Included]    /Users/ana/sesh\n"), Some(false));
        assert_eq!(excluded(""), None);
        assert_eq!(excluded("tmutil: no such file\n"), None);
    }

    #[test]
    fn off_macos_it_says_nothing() {
        if !cfg!(target_os = "macos") {
            assert_eq!(Tmutil.excluded(Path::new("/")), None);
        }
    }
}
