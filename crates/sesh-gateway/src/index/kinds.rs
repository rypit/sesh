//! The kinds of thing the index holds (specs/027 research.md R8). A kind
//! is code, never configuration (constitution VI): the feature that owns
//! it registers it here.

/// One registered kind.
pub struct Kind {
    pub name: &'static str,
    /// Seconds an item of this kind stays indexed unless its `put` says
    /// otherwise; `None` never expires.
    pub ttl: Option<u64>,
    /// How an agent reads around a result, given the item's reference and
    /// the passage's first character; `None` when the passage is the
    /// whole thing.
    pub read: Option<fn(&str, usize) -> String>,
    /// Whether agents may name it in `library.search`.
    pub searchable: bool,
}

/// A fact an agent remembered (specs/011): the passage is the fact.
pub const MEMORY: Kind = Kind {
    name: "memory",
    ttl: None,
    read: None,
    searchable: true,
};

/// One of the person's files (specs/028): its name is the title, its
/// description and subjects the short fields, its text the body.
pub const FILE: Kind = Kind {
    name: "file",
    ttl: None,
    read: Some(|r, from| format!("files.read({{ref: \"{r}\", from: {from}}})")),
    searchable: true,
};

/// The fixture `sesh search check` indexes for its questions, in a
/// scratch owner, for an hour at most.
pub const CHECK: Kind = Kind {
    name: "check",
    ttl: Some(3600),
    read: None,
    searchable: false,
};

/// Every kind. A row whose kind isn't here can't be written.
pub static KINDS: &[Kind] = &[
    MEMORY,
    FILE,
    CHECK,
    #[cfg(test)]
    tests::NOTE,
    #[cfg(test)]
    tests::SCRAP,
];

pub fn get(name: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|k| k.name == name)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A test kind with a way to read around a passage.
    pub const NOTE: Kind = Kind {
        name: "note",
        ttl: None,
        read: Some(|r, from| format!("notes.read({{ref: \"{r}\", from: {from}}})")),
        searchable: true,
    };
    /// A test kind whose items expire by default.
    pub const SCRAP: Kind = Kind {
        name: "scrap",
        ttl: Some(60),
        read: None,
        searchable: true,
    };

    #[test]
    fn kinds_are_registered_by_name_once() {
        for k in KINDS {
            assert_eq!(KINDS.iter().filter(|o| o.name == k.name).count(), 1);
            assert!(
                !k.name.is_empty() && k.name.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
                "{}",
                k.name
            );
            assert_eq!(get(k.name).map(|g| g.name), Some(k.name));
        }
        assert!(get("nothing").is_none());
        assert!(get("memory").is_some_and(|k| k.ttl.is_none() && k.searchable));
        // The check's fixture never outlives its run by long, and agents
        // can't ask for it.
        assert!(get("check").is_some_and(|k| k.ttl.is_some() && !k.searchable));
    }
}
