//! A path in a person's folder, checked before the disk (specs/119
//! FR-002, contracts/folder.md "A path"). A path is relative to the
//! folder: at most five pieces joined by `/`, each a plain name that
//! starts with a letter or a digit, so no piece is `.`, `..` or `.git`
//! and none can leave the folder. Nothing here reads the disk: a path
//! that passes names a file under the person's own folder and nothing
//! else. Which place of the folder a feature may reach is the store's
//! to say (`Folder`), not this module's.

/// The most pieces of a path.
pub const MAX_PIECES: usize = 5;
/// The most characters of one piece.
pub const MAX_PIECE: usize = 80;
/// The most characters of a whole path.
pub const MAX_PATH: usize = 200;

/// Why a path was refused, in the core's words (never the path).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathError {
    /// Empty, absolute, too long, or a piece that is not a plain name.
    Shape,
    /// More than [`MAX_PIECES`] pieces.
    Deep,
}

impl PathError {
    pub fn words(self) -> &'static str {
        match self {
            PathError::Shape => {
                "A path is plain names (letters, digits, '.', '-' and '_', each starting with a letter or a digit) joined by '/'."
            }
            PathError::Deep => "A path is at most five names deep.",
        }
    }
}

/// Whether `s` is one piece of a path: `[A-Za-z0-9][A-Za-z0-9._-]{0,79}`.
pub fn piece_ok(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= MAX_PIECE
        && b[0].is_ascii_alphanumeric()
        && b.iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
}

/// `path`, checked: its pieces.
pub fn check(path: &str) -> Result<Vec<&str>, PathError> {
    if path.is_empty() || path.len() > MAX_PATH {
        return Err(PathError::Shape);
    }
    let pieces: Vec<&str> = path.split('/').collect();
    if pieces.iter().any(|p| !piece_ok(p)) {
        return Err(PathError::Shape);
    }
    if pieces.len() > MAX_PIECES {
        return Err(PathError::Deep);
    }
    Ok(pieces)
}

/// A directory prefix, checked: `""` (the whole folder, the core's own),
/// or a path ending in `/`.
pub fn check_prefix(prefix: &str) -> Result<(), PathError> {
    if prefix.is_empty() {
        return Ok(());
    }
    let Some(dir) = prefix.strip_suffix('/') else {
        return Err(PathError::Shape);
    };
    check(dir).map(|_| ())
}

/// The most characters of a name made from offered words ([`slug`]).
pub const MAX_SLUG: usize = 40;

/// The plain name offered words make: their letters and digits in lower
/// case, every other run of characters one `-`, at most [`MAX_SLUG`]
/// long. Words that leave nothing are named by a digest of themselves,
/// so any words make a name, the same one each time; a slug makes
/// itself.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in name.trim().chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            if gap && !out.is_empty() {
                out.push('-');
            }
            gap = false;
            out.push(c);
        } else {
            gap = true;
        }
    }
    if out.len() > MAX_SLUG {
        out.truncate(MAX_SLUG);
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() {
        return format!("n-{}", &digest(name.trim())[..12]);
    }
    out
}

/// A path's digest, as the tables and the audit hold it: never the path.
pub fn digest(path: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(path.as_bytes())
        .iter()
        .take(16)
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_spelling_of_leaving_the_folder_is_refused_before_the_disk() {
        // specs/119 T006 (FR-002): each of these is refused by its shape
        // alone, whatever is on the disk.
        let long = "a".repeat(MAX_PATH + 1);
        let long_piece = "a".repeat(MAX_PIECE + 1);
        for path in [
            "",
            "..",
            "../memory/MEMORY.md",
            "memory/../../other/MEMORY.md",
            "memory/./MEMORY.md",
            "/etc/passwd",
            "/memory/MEMORY.md",
            "memory//MEMORY.md",
            "memory/",
            "memory\\MEMORY.md",
            "memory%2f..%2fx.md",
            "memory%2Fx.md",
            "memory/x.md\0",
            "memory/\0/x.md",
            "memory/ x.md",
            "memory/x y.md",
            "memory/café.md",
            ".git",
            ".git/config",
            "memory/.git/config",
            "memory/.hidden.md",
            "-x.md",
            "_x.md",
            long.as_str(),
            long_piece.as_str(),
        ] {
            assert_eq!(check(path), Err(PathError::Shape), "{path:?}");
        }
        assert_eq!(check("a/b/c/d/e/f.md"), Err(PathError::Deep));
        assert!(check("a/b/c/d/f.md").is_ok(), "five pieces");
        assert!(check(&"a".repeat(MAX_PIECE)).is_ok());
    }

    #[test]
    fn a_path_in_the_shape_names_its_pieces() {
        assert_eq!(
            check("memory/people/sam.md").unwrap(),
            vec!["memory", "people", "sam.md"]
        );
        assert_eq!(check("memory/MEMORY.md").unwrap().len(), 2);
        assert!(check("memory/daily-notes/2026/12/2026-12-24.md").is_ok());
        assert!(check("schedules/ended/bike-check-2026-12-24/log.md").is_ok());
        assert!(check_prefix("").is_ok());
        assert!(check_prefix("memory/").is_ok());
        assert!(check_prefix("memory/people/").is_ok());
        assert_eq!(check_prefix("memory"), Err(PathError::Shape));
        assert_eq!(check_prefix("../"), Err(PathError::Shape));
        assert_eq!(check_prefix(".git/"), Err(PathError::Shape));
    }

    #[test]
    fn hostile_words_make_a_plain_name() {
        // specs/119 T006: a name a person or an agent offers, whatever
        // it holds, is one plain piece.
        for (name, want) in [
            ("Saturday hike", "saturday-hike"),
            ("  Saturday   HIKE ", "saturday-hike"),
            ("saturday-hike", "saturday-hike"),
            ("../../etc/passwd", "etc-passwd"),
            (".git", "git"),
            ("Sam O'Neil <script>", "sam-o-neil-script"),
            ("Wochenendeinkauf für Mama", "wochenendeinkauf-f-r-mama"),
            ("--a--", "a"),
        ] {
            assert_eq!(slug(name), want, "{name}");
            assert_eq!(slug(&slug(name)), want, "made again from itself");
            assert!(piece_ok(&format!("{}.md", slug(name))));
        }
        // Cut short, never ending in a dash.
        let long = slug(&"abc def ".repeat(20));
        assert!(long.len() <= MAX_SLUG && !long.ends_with('-'), "{long}");
        // Words with nothing a name keeps are named by their digest: the
        // same words the same name, other words another.
        let a = slug("周末远足");
        assert!(a.starts_with("n-") && a.len() == 14, "{a}");
        assert_eq!(slug("周末远足"), a);
        assert_ne!(slug("週末の買い物"), a);
        assert_eq!(slug(&a), a);
        assert!(piece_ok(&a));
        assert!(piece_ok(&slug("")));
    }

    #[test]
    fn a_digest_is_stable_and_never_the_path() {
        let d = digest("memory/people/sam.md");
        assert_eq!(d.len(), 32);
        assert_eq!(d, digest("memory/people/sam.md"));
        assert_ne!(d, digest("memory/people/sam2.md"));
        assert!(!d.contains("sam"));
    }
}
