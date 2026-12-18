//! A wait step that looks (specs/093 FR-025, FR-026): one read on a
//! timer until it brings something.

use super::Limits;
use super::store::{Job, Step};
use crate::core::cx::{Cx, Refusal};
use crate::core::runs::Due;

/// Moves a wait step that looks: `None` while it waits.
pub async fn wait(
    _cx: &Cx<'_>,
    _l: &Limits,
    _job: &Job,
    _step: &Step,
) -> Result<Option<Due>, Refusal> {
    Ok(None)
}
