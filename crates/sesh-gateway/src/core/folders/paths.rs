//! A folder path, checked before the disk (specs/108 FR-005,
//! contracts/folder.md). A path is relative to one top folder the action
//! allows; its segments are short lower-case names, at most four with
//! the top folder, the last ending `.md`. A feature's own rules on its
//! names (memory's `profile.md`) are its own. Nothing here reads the disk: a path that passes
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
    // `topics` under a top folder would read as a topic's file where a
    // reference is all there is (the index).
    if segs.len() > 1 && segs[0] == TOPICS {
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
    Ok(format!("{top}/{rel}"))
}

/// The folder the topics are in (specs/108 US8): `topics/<slug>/<top>/…`.
pub const TOPICS: &str = "topics";

/// Whether `slug` names a topic's folder: what [`slug`] makes.
pub fn topic_ok(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= MAX_SLUG
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// A topic's folder, with its closing `/`.
pub fn topic_root(slug: &str) -> String {
    format!("{TOPICS}/{slug}/")
}

/// The full path of `path` (a checked `top/rel`) in topic `slug`, or in
/// the person's own top folder for `None`.
pub fn placed(topic: Option<&str>, path: &str) -> String {
    match topic {
        Some(s) => format!("{}{path}", topic_root(s)),
        None => path.to_string(),
    }
}

/// A file's reference in the index, under its top folder's kind: its
/// path relative to the top folder, with its topic first if it is in
/// one (`topics/<slug>/<rel>`).
pub fn reference(topic: Option<&str>, rel: &str) -> String {
    placed(topic, rel)
}

/// The topic and the rest of a reference or a path that begins
/// `topics/<slug>/`.
pub fn split_topic(s: &str) -> Option<(&str, &str)> {
    let rest = s.strip_prefix(TOPICS)?.strip_prefix('/')?;
    let (slug, rest) = rest.split_once('/')?;
    (topic_ok(slug) && !rest.is_empty()).then_some((slug, rest))
}

/// The full path a reference under top folder `top` names.
pub fn path_of(top: &str, reference: &str) -> String {
    match split_topic(reference) {
        Some((slug, rel)) => format!("{}{top}/{rel}", topic_root(slug)),
        None => format!("{top}/{reference}"),
    }
}

/// The reference of full path `path` under top folder `top`, if it is
/// under it (in the person's own folder or in a topic).
pub fn reference_of(top: &str, path: &str) -> Option<String> {
    let (topic, rest) = match split_topic(path) {
        Some((slug, rest)) => (Some(slug), rest),
        None => (None, path),
    };
    let rel = rest.strip_prefix(top)?.strip_prefix('/')?;
    (!rel.is_empty()).then(|| reference(topic, rel))
}

/// The top folder a full path is under, whether in a topic or not.
pub fn top_of(path: &str) -> Option<&str> {
    let rest = split_topic(path).map_or(path, |(_, rest)| rest);
    rest.split_once('/').map(|(top, _)| top)
}

/// The most characters of a file name made from a name ([`slug`]).
pub const MAX_SLUG: usize = 40;

/// The file name (without `.md`) a person's name for something makes:
/// its letters and digits in lower case, every other run of characters
/// one `-`, at most [`MAX_SLUG`] long. A name that leaves nothing is
/// named by a digest of itself, so any name makes a file name, the same
/// one each time; a slug makes itself.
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
    fn a_topics_paths_and_references_map_both_ways() {
        // specs/108 plan D15.
        assert!(topic_ok("rentals-2") && topic_ok(&"a".repeat(40)));
        for bad in ["", "Rentals", "a b", "a/b", "a.b", "..", &"a".repeat(41)] {
            assert!(!topic_ok(bad), "{bad:?}");
        }
        assert_eq!(placed(None, "memory/a.md"), "memory/a.md");
        assert_eq!(
            placed(Some("rentals"), "memory/a.md"),
            "topics/rentals/memory/a.md"
        );
        assert_eq!(
            reference(Some("rentals"), "people/dad.md"),
            "topics/rentals/people/dad.md"
        );
        assert_eq!(
            split_topic("topics/rentals/a.md"),
            Some(("rentals", "a.md"))
        );
        for none in [
            "a.md",
            "topics/a.md",
            "topics/Rentals/a.md",
            "topics/rentals/",
            "topic/a.md",
        ] {
            assert_eq!(split_topic(none), None, "{none}");
        }
        for (top, r, path) in [
            ("memory", "a.md", "memory/a.md"),
            ("memory", "people/dad.md", "memory/people/dad.md"),
            (
                "memory",
                "topics/rentals/a.md",
                "topics/rentals/memory/a.md",
            ),
            (
                "notes",
                "topics/rentals/x/a.md",
                "topics/rentals/notes/x/a.md",
            ),
        ] {
            assert_eq!(path_of(top, r), path);
            assert_eq!(reference_of(top, path).as_deref(), Some(r));
            assert_eq!(top_of(path), Some(top));
        }
        assert_eq!(reference_of("memory", "skills/a.md"), None);
        assert_eq!(reference_of("memory", "topics/rentals/skills/a.md"), None);
        // `topics` is no folder under a top folder.
        assert_eq!(
            check("memory", "topics/rentals/a.md"),
            Err(PathError::Shape)
        );
        assert!(check("memory", "topics.md").is_ok());
    }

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
        let long = format!("{}.md", "a".repeat(MAX_SEGMENT));
        assert_eq!(check("memory", &long), Err(PathError::Shape));
    }

    #[test]
    fn a_name_makes_one_file_name() {
        // specs/108 T059 (FR-044): the file name a person's name for a
        // skill or a schedule makes, whatever they typed.
        for (name, want) in [
            ("Saturday hike", "saturday-hike"),
            ("  Saturday   HIKE ", "saturday-hike"),
            ("saturday-hike", "saturday-hike"),
            ("Month-end invoices (2026)", "month-end-invoices-2026"),
            ("dad's_list.md", "dad-s-list-md"),
            ("Wochenendeinkauf für Mama", "wochenendeinkauf-f-r-mama"),
            ("--a--", "a"),
        ] {
            assert_eq!(slug(name), want, "{name}");
            assert_eq!(slug(&slug(name)), want, "made again from itself");
            assert!(check("skills", &format!("{}.md", slug(name))).is_ok());
        }
        // Cut short, never ending in a dash.
        let long = slug(&"abc def ".repeat(20));
        assert!(long.len() <= MAX_SLUG && !long.ends_with('-'), "{long}");
        assert!(check("skills", &format!("{long}.md")).is_ok());
        // A name with nothing a file name keeps is named by its digest:
        // the same name the same file, another name another.
        let a = slug("周末远足");
        assert!(a.starts_with("n-") && a.len() == 14, "{a}");
        assert_eq!(slug("周末远足"), a);
        assert_ne!(slug("週末の買い物"), a);
        assert_eq!(slug(&a), a);
        assert!(check("skills", &format!("{a}.md")).is_ok());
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
