//! The core (specs/037, ADR 0043; a crate of its own since specs/116,
//! ADR 0110): exactly what a feature declares into. The kernel and runs,
//! the card model, the index, file references, hooks and deferred work,
//! the ports and the shared seams.
//!
//! The rule: nothing here names a feature, in code or in tests, and this
//! crate is built from none. It owns exactly what a feature declares
//! into ([`declare`]); a thing only one feature uses stays in that
//! feature's crate (`crates/features/<id>/`). The shape to build is
//! `specs/037-features-and-core/contracts/core.md`. Documents and checks
//! call a file here `core/<path>`.
//!
//! The test kit ([`testing`]) and the test-only items other crates'
//! tests use are behind the cargo feature `testing`, which only a
//! crate's `[dev-dependencies]` switch on
//! (`specs/116-feature-crates/contracts/test-kit.md`).

#![forbid(unsafe_code)]

pub mod agents;
pub mod alerts;
pub mod answers;
pub mod asks;
pub mod audit;
pub mod blobs;
pub mod cards;
pub mod channel;
pub mod chats;
pub mod commands;
pub mod confirm;
pub mod credentials;
pub mod cx;
pub mod data;
pub mod declare;
pub mod deferred;
pub mod directory;
pub mod effects;
pub mod egress;
pub mod folders;
pub mod grants;
pub mod hooks;
pub mod index;
pub mod input;
pub mod kernel;
pub mod known;
pub mod links;
pub mod lists;
pub mod mcp_out;
pub mod notify;
pub mod operations;
pub mod outside;
pub mod policy;
pub mod ports;
pub mod refs;
pub mod relay;
pub mod rest_out;
pub mod runs;
pub mod seams;
pub mod sent;
pub mod sessions;
pub mod shown;
pub mod signin;
pub mod tables;
pub mod takes;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod text;
pub mod whereabouts;
