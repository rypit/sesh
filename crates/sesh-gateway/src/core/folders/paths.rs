//! A folder path, checked before the disk (specs/108 FR-005,
//! contracts/folder.md). A path is relative to one top folder the action
//! allows; its segments are short lower-case names, at most four with
//! the top folder, the last ending `.md`; `profile.md` only at
//! `memory/`'s top. Nothing here reads the disk: a path that passes
//! names a file under the person's own folder and nothing else.

/// The most segments of a path, the top folder counted.
pub const MAX_DEPTH: usize = 4;
/// The most characters of one segment.
pub const MAX_SEGMENT: usize = 48;

/// Why a path was refused, in the core's words (never the path).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathError {
    /// Empty, absolute, `..`, a character outside `[a-z0-9_-.]`, or a
    /// segment too long.
    Shape,
    /// More than [`MAX_DEPTH`] segments.
    Deep,
    /// Not a Markdown file.
    NotMarkdown,
    /// `profile.md` below `memory/`'s top.
    Profile,
    /// A top folder the action doesn't allow.
    Top,
}

impl PathError {
    pub fn words(self) -> &'static str {
        match self {
            PathError::Shape => {
                "A path is lower-case letters, digits, '-' and '_', in folders joined by '/', ending in '.md'."
            }
            PathError::Deep => "A path is at most three folders deep.",
            PathError::NotMarkdown => "A file's name ends in '.md'.",
            PathError::Profile => "profile.md is only at the top of the memory folder.",
            PathError::Top => "That folder isn't one this can change.",
        }
    }
}

fn segment_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_SEGMENT
        && s != "."
        && s != ".."
        && !s.starts_with('.')
        && s.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_' || b == b'.'
        })
}

/// `rel` under top folder `top`, checked: the full path (`top/rel`).
pub fn check(top: &str, rel: &str) -> Result<String, PathError> {
    if !segment_ok(top) || top.contains('.') {
        return Err(PathError::Top);
    }
    if rel.is_empty() || rel.starts_with('/') || rel.ends_with('/') || rel.contains('\\') {
        return Err(PathError::Shape);
    }
    let segs: Vec<&str> = rel.split('/').collect();
    if segs.iter().any(|s| !segment_ok(s)) {
        return Err(PathError::Shape);
    }
    // A folder's name has no dot; only the file's has one, before "md".
    let (last, dirs) = segs.split_last().expect("not empty");
    if dirs.iter().any(|d| d.contains('.')) {
        return Err(PathError::Shape);
    }
    if segs.len() + 1 > MAX_DEPTH {
        return Err(PathError::Deep);
    }
    let Some(stem) = last.strip_suffix(".md") else {
        return Err(PathError::NotMarkdown);
    };
    if stem.is_empty() || stem.contains('.') {
        return Err(PathError::Shape);
    }
    if *last == "profile.md" && !(top == "memory" && dirs.is_empty()) {
        return Err(PathError::Profile);
    }
    Ok(format!("{top}/{rel}"))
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
    fn a_path_outside_the_shape_is_refused_before_the_disk() {
        // FR-005: each of these is refused by its shape alone.
        for (rel, why) in [
            ("../profile.md", PathError::Shape),
            ("people/../../x.md", PathError::Shape),
            ("/etc/passwd.md", PathError::Shape),
            ("people//dad.md", PathError::Shape),
            ("People/Dad.md", PathError::Shape),
            ("people/dad.md/", PathError::Shape),
            (".git/config.md", PathError::Shape),
            ("people\\dad.md", PathError::Shape),
            ("a.b/dad.md", PathError::Shape),
            ("dad..md", PathError::Shape),
            ("a/b/c/d.md", PathError::Deep),
            ("dad.txt", PathError::NotMarkdown),
            ("people/profile.md", PathError::Profile),
            ("", PathError::Shape),
        ] {
            assert_eq!(check("memory", rel), Err(why), "{rel}");
        }
        assert!(
            check("files", "x.md").is_ok(),
            "a top is the caller's to allow"
        );
        assert_eq!(check("Memory", "x.md"), Err(PathError::Top));
        assert_eq!(check("..", "x.md"), Err(PathError::Top));
        assert_eq!(check("skills", "profile.md"), Err(PathError::Profile));
        let long = format!("{}.md", "a".repeat(MAX_SEGMENT));
        assert_eq!(check("memory", &long), Err(PathError::Shape));
    }

    #[test]
    fn a_path_in_the_shape_names_its_file() {
        assert_eq!(check("memory", "profile.md").unwrap(), "memory/profile.md");
        assert_eq!(
            check("memory", "people/dad.md").unwrap(),
            "memory/people/dad.md"
        );
        assert_eq!(
            check("memory", "a/b/rentals_2026-12.md").unwrap(),
            "memory/a/b/rentals_2026-12.md"
        );
        assert_eq!(digest("memory/profile.md").len(), 32);
        assert_ne!(digest("memory/a.md"), digest("memory/b.md"));
    }
}
