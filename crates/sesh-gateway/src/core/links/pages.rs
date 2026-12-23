//! A checked reply written for the person (specs/090 FR-006, FR-008):
//! each stopped address gives way to its page's address, a grant made
//! for the owner of the run. The check itself is [`super::check`] and
//! [`super::Stream`]; this is where the kernel comes in.

use super::{Judge, Piece, Stream, replacement};
use crate::core::cx::{AgentId, Owner, RunId};
use crate::core::kernel::Kernel;
use std::collections::{BTreeMap, HashMap};
use url::Url;

/// The most pages one reply makes: past it, a stopped address is shown
/// as its site alone (a reply can't fill the grants table).
pub(in crate::core) const PAGES_MAX: usize = 64;

/// One reply's pages, by address and reasons: a link written twice
/// leads to one page.
pub(in crate::core) struct Pages {
    owner: Owner,
    agent: Option<AgentId>,
    run: RunId,
    made: HashMap<(String, String), Option<String>>,
}

impl Pages {
    pub(in crate::core) fn new(owner: Owner, agent: Option<AgentId>, run: RunId) -> Pages {
        Pages {
            owner,
            agent,
            run,
            made: HashMap::new(),
        }
    }
}

impl Kernel {
    /// `f` with the judge of `run`'s addresses.
    pub(in crate::core) fn with_judge<R>(&self, run: RunId, f: impl FnOnce(&Judge) -> R) -> R {
        let seen = |k: &str| self.reads.seen(run.0, k);
        let j = Judge {
            seen: &seen,
            own: Url::parse(&self.settings.cards_base).ok(),
            bad: &self.settings.bad_sites,
        };
        f(&j)
    }

    /// The pieces of a checked reply, written: each stopped address as
    /// its page's address (FR-006), or its site alone without one (FR-009).
    pub(in crate::core) async fn write_pieces(
        &self,
        pages: &mut Pages,
        pieces: Vec<Piece>,
    ) -> String {
        let mut out = String::new();
        for p in pieces {
            match p {
                Piece::Text(t) => out.push_str(&t),
                Piece::Stop { stopped, label } => {
                    let k = (
                        stopped.address.clone(),
                        super::Reason::codes(&stopped.reasons),
                    );
                    let page = match pages.made.get(&k) {
                        Some(p) => p.clone(),
                        None => {
                            let p = if pages.made.len() < PAGES_MAX {
                                self.grant_link(&pages.owner, pages.agent.as_ref(), &stopped)
                                    .await
                            } else {
                                None
                            };
                            pages.made.insert(k, p.clone());
                            p
                        }
                    };
                    out.push_str(&replacement(label.as_deref(), page.as_deref()));
                }
            }
        }
        out
    }

    /// A whole reply, checked and written (a background run's result, a
    /// chat's reply that wasn't streamed).
    pub(in crate::core) async fn checked_reply(&self, pages: &mut Pages, text: &str) -> String {
        if text.is_empty() {
            return String::new();
        }
        let pieces = self.with_judge(pages.run, |j| super::check(text, j));
        self.write_pieces(pages, pieces).await
    }
}

/// A streamed reply's fields, each checked as it streams: by choice and
/// by field (`content`, `reasoning_content`).
#[derive(Default)]
pub(in crate::core) struct Streams {
    each: BTreeMap<(i64, &'static str), Stream>,
}

/// The fields of a reply that are checked.
pub(in crate::core) const FIELDS: [&str; 2] = ["content", "reasoning_content"];

/// The most choices one streamed reply is checked for: a chat has one,
/// and each one's held text is kept until the reply ends, so a runtime
/// that names a new choice in every event is kept nothing for past this.
pub(in crate::core) const CHOICES_MAX: usize = 8;

impl Streams {
    /// `chunk` of `field` of choice `index`: what can go now. None for
    /// a choice past [`CHOICES_MAX`]: its text is checked by nothing, so
    /// none of it may go.
    pub(in crate::core) fn push(
        &mut self,
        k: &Kernel,
        run: RunId,
        index: i64,
        field: &'static str,
        chunk: &str,
    ) -> Option<Vec<Piece>> {
        let known = self.each.contains_key(&(index, field));
        if !known && self.each.len() >= CHOICES_MAX * FIELDS.len() {
            return None;
        }
        let s = self.each.entry((index, field)).or_default();
        Some(k.with_judge(run, |j| s.push(chunk, j)))
    }

    /// `chunk` of `field` of choice `index` as its last: what was held
    /// and it, released as the end. None as for [`push`](Self::push).
    pub(in crate::core) fn end(
        &mut self,
        k: &Kernel,
        run: RunId,
        index: i64,
        field: &'static str,
        chunk: &str,
    ) -> Option<Vec<Piece>> {
        let known = self.each.contains_key(&(index, field));
        if !known && self.each.len() >= CHOICES_MAX * FIELDS.len() {
            return None;
        }
        let s = self.each.entry((index, field)).or_default();
        Some(k.with_judge(run, |j| s.end(chunk, j)))
    }

    /// Everything held for choice `index` (all choices: `None`), as the
    /// reply ends, by field.
    pub(in crate::core) fn finish(
        &mut self,
        k: &Kernel,
        run: RunId,
        index: Option<i64>,
    ) -> Vec<(i64, &'static str, Vec<Piece>)> {
        let mut out = Vec::new();
        for ((i, f), s) in self.each.iter_mut() {
            if index.is_some_and(|x| x != *i) {
                continue;
            }
            let p = k.with_judge(run, |j| s.finish(j));
            if !p.is_empty() {
                out.push((*i, *f, p));
            }
        }
        out
    }
}
