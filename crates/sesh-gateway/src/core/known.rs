//! Who the person knows (specs/088, ADR 0084): a question the core
//! answers for a feature, from another feature that holds the person's
//! contacts, without either naming the other.
//!
//! - A feature that keeps the person's contacts declares [`Knows`]
//!   (`Feature::knows`). Only the core calls it, with a `Cx` of that
//!   feature, as `Actor::Core`, for the same owner: it reaches its own
//!   service with its own grant. No grant crosses features.
//! - A feature asks [`Cx::known`] with addresses it already holds and
//!   gets back one yes or no for each: nothing else of a contact.
//! - The core asks only a feature the asking `Cx`'s agent is granted.
//!   With no agent, no such feature, or a failure (the person hasn't
//!   connected it, the service is down), the answer is `None`, and the
//!   asker shows what it would without it.

use super::cx::{Actor, AgentId, Cx, Owner, Refusal};
use super::data::Scope;
use super::declare::Feature;
use super::kernel::Kernel;
use futures_util::future::BoxFuture;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// The most addresses one question holds; the rest go unasked.
pub const KNOWN_MAX: usize = 8;

/// What a feature holding the person's contacts answers for the core.
pub trait Knows: Sync {
    /// For each of `addresses` (at most [`KNOWN_MAX`]), whether it is one
    /// of the person's contacts' addresses, in the same order.
    fn known<'a>(
        &'a self,
        cx: &'a mut Cx<'_>,
        addresses: &'a [String],
    ) -> BoxFuture<'a, Result<Vec<bool>, Refusal>>;
}

impl Kernel {
    /// Asks the first feature `agent` is granted that declares
    /// [`Knows`] which of `addresses` are `owner`'s contacts. `None` when
    /// nothing can answer.
    pub(crate) async fn known(
        &self,
        owner: &Owner,
        agent: &AgentId,
        addresses: &[String],
    ) -> Option<Vec<bool>> {
        let addresses = &addresses[..addresses.len().min(KNOWN_MAX)];
        if addresses.is_empty() {
            return Some(vec![]);
        }
        let granted = self.directory.agent(&agent.0)?;
        let (f, knows): (&'static Feature, _) = self
            .registry
            .iter()
            .copied()
            .filter(|f| granted.features.iter().any(|g| g == f.id))
            .find_map(|f| f.keeps.knows.map(|k| (f, k)))?;
        let mut conn = self.pool.conn().await.ok()?;
        let tx = conn.begin(Scope::owner(owner.as_str()).ok()?).await.ok()?;
        let actor = Actor::Core {
            owner: owner.clone(),
        };
        let added = Arc::new(AtomicBool::new(false));
        let r = {
            let mut cx = Cx::new(self, f, owner, &actor, tx.rows(), self.now(), added);
            knows.known(&mut cx, addresses).await
        };
        // It only reads: nothing it did is kept.
        let _ = tx.rollback().await;
        r.ok().filter(|v| v.len() == addresses.len())
    }
}

impl Cx<'_> {
    /// Which of `addresses` are the person's contacts, one answer each, as
    /// a feature the agent is granted keeps them; `None` when none can say.
    /// Only the first [`KNOWN_MAX`] are asked.
    pub async fn known(&self, addresses: &[String]) -> Option<Vec<bool>> {
        let agent = self.agent.as_ref()?;
        self.kernel().known(self.owner, &agent.id, addresses).await
    }
}
