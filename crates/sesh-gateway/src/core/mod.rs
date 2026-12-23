//! The core (specs/037, ADR 0043): exactly what a feature declares into.
//! The kernel and runs, the card model, the index, file references, hooks
//! and deferred work, the ports and the shared seams.
//!
//! The rule: nothing in `core/` names a feature. It owns exactly what a
//! feature declares into ([`declare`]); a thing only one feature uses
//! stays in that feature's folder (`features/<id>/`). The shape to build
//! is `specs/037-features-and-core/contracts/core.md`.

pub mod agents;
pub mod alerts;
pub mod answers;
pub mod asks;
pub mod audit;
pub mod blobs;
pub mod cards;
pub mod channel;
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
pub mod secret_scan;
pub mod sessions;
pub mod shown;
pub mod tables;
pub mod takes;
#[cfg(test)]
pub(crate) mod testing;
pub mod text;
pub mod topics;
