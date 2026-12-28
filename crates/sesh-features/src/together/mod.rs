//! The tests about the features taken together (specs/116, ADR 0110).
//!
//! Each was a test of the core's that named the real list of features or
//! one real feature; the core's own tests use only its test features
//! (`sesh_gateway_core::testing::probe`). A test here keeps the name and
//! the body it had; what it calls of the core's that an ordinary build
//! keeps private is offered behind the core's `testing` feature.

mod cards;
mod commands;
mod conforms;
mod lists;
mod places;
mod reach;
mod tables;
mod tools;
mod zones;
