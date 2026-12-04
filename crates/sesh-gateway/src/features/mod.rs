//! The features (specs/037, ADR 0043 d1, d10).
//!
//! The rule: [`REGISTRY`] is the one list of features; no other table
//! lists them. A feature is one folder, `features/<id>/`, with one
//! declaration (a `static` [`Feature`] in its `mod.rs`), named for what it
//! does. It names no other feature except through what that one declares
//! as its interface, and it is removed by deleting its folder and its line
//! here.

use crate::core::declare::Feature;

pub mod docs;
pub mod files;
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
    &schedule::SCHEDULE,
];
