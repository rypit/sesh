//! The agenda card (specs/035 US2): a person's next days of their
//! calendar, in a frame in the chat, opened by a page grant bound to
//! that person and this card, lasting an hour. It reads the calendar as
//! its owner through `connectors/google.rs`, the one module reaching
//! Google, and shows every event's text as outside text.

use super::*;
use crate::schedule::store::Page;

/// How long the card's grant lasts: an hour, like the memory card.
pub const AGENDA_SECS: u64 = 3600;

/// The card's address for `owner`'s next `days` days: a new grant, its
/// secret in the fragment.
pub async fn agenda_card(gw: &Gateway, owner: &str, days: u8) -> Option<String> {
    let (grant, secret) = gw
        .schedules
        .grant_for(owner, Page::Agenda, AGENDA_SECS, approvals::now())
        .await
        .ok()?;
    gw.card_grants.hold_days(&grant, days);
    Some(card::address(
        &gw.settings.approvals_base_url,
        card::CardKind::Agenda,
        &grant,
        &secret,
    ))
}
