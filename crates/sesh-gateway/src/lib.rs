//! sesh-gateway: the only way out for agents (constitution II, ADR 0004).
//!
//! Two parts (specs/037, ADR 0043 d1): [`core`], which owns exactly what a
//! feature declares into and names no feature, and [`features`], one
//! folder each, listed once in [`features::REGISTRY`]. The binary builds
//! the core's kernel from its settings and its seams, registers the
//! features and serves the ports (`core::ports`).

#![forbid(unsafe_code)]

pub mod core;
pub mod features;
pub mod forward;
pub mod gate;
pub mod proxy;
