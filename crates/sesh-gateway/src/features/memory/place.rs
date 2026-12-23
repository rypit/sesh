//! Where a memory path is (specs/108 FR-072, contracts/topics.md): the
//! person's own `memory/`, or a topic's. The one module that reads the
//! three forms of a path:
//!
//! - `deals.md`, `people/dad.md`: the person's own;
//! - `topic/deals.md`: the topic of the chat the call is in;
//! - `topics/<slug>/deals.md`: a topic by name, as a search and the card
//!   show a topic's file.
//!
//! A topic is named by an Open WebUI chat's name, made into a slug by
//! the core; nothing here reads a name.

use super::TOP;
use crate::core::cx::{Actor, Cx, Refusal};
use crate::core::declare::Words;
use crate::core::folders::{Folder, paths};

/// The folder name that means the chat's own topic.
pub const HERE: &str = "topic";

const NO_TOPIC: Words = Words::new(
    "This chat has no topic yet (a chat's name is its topic, and this one has none), so nothing is under topic/. Name the file without topic/ to keep it in the person's own memory.",
);
const BAD_TOPIC: Words = Words::new(
    "A topic's file is topics/<topic>/<file>.md, as a search shows it; this chat's own topic is topic/<file>.md.",
);
const OTHER_TOPIC: Words = Words::new(
    "Another topic's notes change only in a chat of that name; nothing was changed. This chat's are under topic/, the person's own have no folder before them.",
);

/// A memory file's place: the topic it is in, if any, and its path under
/// that `memory/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub topic: Option<String>,
    pub rel: String,
}

impl Place {
    /// The place a reference names (`topics/<slug>/<rel>`, or a path of
    /// the person's own): how the index, the card and the operator's
    /// list name a file.
    pub fn of_reference(r: &str) -> Place {
        match paths::split_topic(r) {
            Some((slug, rel)) => Place {
                topic: Some(slug.to_string()),
                rel: rel.to_string(),
            },
            None => Place {
                topic: None,
                rel: r.to_string(),
            },
        }
    }

    /// Its reference: its path, its topic first if it is in one.
    pub fn reference(&self) -> String {
        paths::reference(self.topic.as_deref(), &self.rel)
    }

    /// The folder handle where it is.
    pub fn folder<'a>(&self, cx: &'a Cx<'_>) -> Result<Folder<'a>, Refusal> {
        match &self.topic {
            Some(s) => cx.folder().within(s),
            None => Ok(cx.folder()),
        }
    }

    /// Its full path's digest, as a card's row holds it.
    pub fn digest(&self) -> String {
        paths::digest(&paths::placed(
            self.topic.as_deref(),
            &format!("{TOP}/{}", self.rel),
        ))
    }
}

/// The topic of the chat the call is in, if it has one.
pub fn here(cx: &Cx<'_>) -> Option<String> {
    cx.run.as_ref().and_then(|r| r.topic.clone())
}

/// A file's path as the agent in this chat names it: `topic/…` for its
/// chat's topic, else its reference.
pub fn shown(cx: &Cx<'_>, reference: &str) -> String {
    match (paths::split_topic(reference), here(cx)) {
        (Some((slug, rel)), Some(mine)) if slug == mine => format!("{HERE}/{rel}"),
        _ => reference.to_string(),
    }
}

/// The place `path` names, as an action is given it.
pub fn parse(cx: &Cx<'_>, path: &str) -> Result<Place, Refusal> {
    if let Some(rel) = path.strip_prefix(HERE).and_then(|r| r.strip_prefix('/')) {
        let topic = here(cx).ok_or(Refusal::Invalid(NO_TOPIC))?;
        return Ok(Place {
            topic: Some(topic),
            rel: rel.to_string(),
        });
    }
    if path == HERE || path == paths::TOPICS || path.starts_with("topics/") {
        return match paths::split_topic(path) {
            Some(_) => Ok(Place::of_reference(path)),
            None => Err(Refusal::Invalid(BAD_TOPIC)),
        };
    }
    Ok(Place {
        topic: None,
        rel: path.to_string(),
    })
}

/// Whether the caller may change the file at `p`: an agent changes the
/// person's own memory and its chat's topic, never another topic's
/// (FR-075); the person and the operator change any.
pub fn may_change(cx: &Cx<'_>, p: &Place) -> Result<(), Refusal> {
    match (&cx.actor, &p.topic) {
        (Actor::Agent { .. }, Some(t)) if here(cx).as_deref() != Some(t.as_str()) => {
            Err(Refusal::Invalid(OTHER_TOPIC))
        }
        _ => Ok(()),
    }
}
