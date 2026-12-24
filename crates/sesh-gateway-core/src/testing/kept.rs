//! What another crate's tests call of the core's own that an ordinary
//! build keeps to itself (specs/116 contracts/test-kit.md). Each is here
//! because a named test uses it, and passes on no more than that test
//! needs.

use crate::cards::model::Card;
use crate::cards::model::words::Words;
use crate::cards::{Texts, ask};
use crate::cx::{AgentId, Owner};
use crate::declare::{Action, Feature, Sample};
use crate::kernel::Kernel;

/// Which of `addresses` the core learns are `owner`'s contacts
/// (`Kernel::known`), for the test of the feature that answers
/// (`google_contacts`).
pub async fn known(
    k: &Kernel,
    owner: &Owner,
    agent: &AgentId,
    addresses: &[String],
) -> Option<Vec<bool>> {
    k.known(owner, agent, addresses).await
}

/// A waiting ask's sample card as the gallery draws it, for a feature's
/// test that its real ask's card is its sample's (`schedule`).
pub fn sample_ask(f: &Feature, a: &Action, s: &Sample, t: &Texts) -> Option<Card> {
    crate::cards::sample_ask(f, a, s, t, ask::Settled::Pending)
}

/// The sample of a list of `a`'s changes on the list card, for the tests
/// of a real feature's rows (`sesh-features`' `together/lists.rs`).
pub fn sample_list(f: &Feature, a: &Action, t: &Texts) -> Option<Card> {
    crate::cards::sample_list(f, a, t)
}

/// Fixed words as a card draws them, for the tests that every ask's
/// card carries its declared words (`sesh-features`'
/// `together/cards.rs`).
pub fn html(w: &Words) -> String {
    w.html()
}
