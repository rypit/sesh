//! The features (specs/037, ADR 0043 d1, d10).
//!
//! The rule: [`REGISTRY`] is the one list of features; no other table
//! lists them. A feature is one folder, `features/<id>/`, with one
//! declaration (a `static` [`Feature`] in its `mod.rs`), named for what it
//! does. It names no other feature except through what that one declares
//! as its interface, and it is removed by deleting its folder and its line
//! here.

use crate::core::declare::Feature;

pub mod browser;
pub mod docs;
pub mod files;
pub mod goal;
pub mod library;
pub mod memory;
pub mod news;
pub mod places;
pub mod schedule;
pub mod weather;
pub mod web;
pub mod wiki;

/// Every feature the gateway serves, in the order they are listed to
/// agents, people and the operator.
pub static REGISTRY: &[&Feature] = &[
    &memory::MEMORY,
    &library::LIBRARY,
    &web::WEB,
    &wiki::WIKI,
    &weather::WEATHER,
    &places::PLACES,
    &news::NEWS,
    &docs::DOCS,
    &files::FILES,
    &browser::BROWSER,
    &schedule::SCHEDULE,
    &goal::GOAL,
];

#[cfg(test)]
mod tests {
    use super::REGISTRY;

    use crate::core::declare::{Ask, Does};

    /// L-RUN-028: every change says whether its reply confirms it (a
    /// `Change` can't be declared without it, and a read has no such
    /// word), and no browser change is marked as confirming. A change to
    /// sesh's own record of a run (`counts: false`) never asks, offers no
    /// rule and is safe to repeat.
    #[test]
    fn every_change_says_whether_its_reply_confirms_it() {
        let mut changes = 0;
        for f in REGISTRY {
            for a in f.actions {
                let Does::Change(c) = &a.does else { continue };
                changes += 1;
                if f.id == "browser" {
                    assert!(!c.confirms, "{}.{} confirms", f.id, a.id);
                }
                if !c.counts {
                    assert!(
                        matches!(c.ask, Ask::Never) && !c.standing && c.repeat_safe,
                        "{}.{}",
                        f.id,
                        a.id
                    );
                }
            }
        }
        assert!(changes > 0);
        let confirms = |feature: &str, action: &str| {
            REGISTRY
                .iter()
                .find(|f| f.id == feature)
                .and_then(|f| f.actions.iter().find(|a| a.id == action))
                .and_then(|a| match &a.does {
                    Does::Change(c) => Some(c.confirms),
                    Does::Read => None,
                })
        };
        assert_eq!(confirms("goal", "start"), Some(true));
        assert_eq!(confirms("schedule", "propose"), Some(true));
        assert_eq!(confirms("goal", "status"), None, "a read says nothing");
    }
}
