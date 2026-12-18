//! What the core tells an agent about a card, for a reply that is read
//! and for one that may be heard (specs/095 FR-019 to FR-023, ADR 0091).
//!
//! A card is never read aloud. Where replies are only read, the person
//! sees the card beside the reply, so the agent is told not to describe
//! it. Where a reply may be heard (`[gateway] spoken`), the reply is all
//! a listener gets: the agent is told to say what a shown card shows,
//! and that a card is waiting and what it is for.
//!
//! Each [`Said`] is the core's fixed text, one for each case. The spoken
//! one adds nothing to what the agent knows of a card: that stays a show
//! action's bounded result (`core/shown.rs`), the agent's own call for
//! an ask, and a login's host. What the person types into a card, and
//! what a login, connect or confirmation card holds, reaches no agent.
//! Nothing a person says approves anything: only the card's button does
//! (ADR 0068), and the spoken words say so.

/// One thing the core says about a card, both ways.
pub struct Said {
    /// For a reply that is read: what the core said before specs/095.
    pub written: &'static str,
    /// For a reply that may be heard.
    pub spoken: &'static str,
}

impl Said {
    pub const fn pick(&self, spoken: bool) -> &'static str {
        if spoken { self.spoken } else { self.written }
    }
}

/// A card shown with a chat's reply.
pub const SHOWN: Said = Said {
    written: "Shown to the person with this reply. Don't describe or repeat it.",
    spoken: "Shown to the person on a card with this reply; a card is not read aloud. Say in a sentence what it shows, and don't read it out in full.",
};

/// A login asked for; the slot is the site's host.
pub const LOGIN: Said = Said {
    written: "The person has been asked for a login for {}. Don't describe what they are shown.",
    spoken: "The person has been asked for a login for {} on a card; a card is not read aloud. Tell them the card is waiting for their login for that site. Never ask them to say a password or a code, and don't describe what the card holds.",
};

/// An ask the person hasn't answered within the hold.
pub const ASKED: Said = Said {
    written: "The person has been asked. Don't make the call again, and don't describe what they are shown.",
    spoken: "The person has been asked on a card; a card is not read aloud. Don't make the call again. Tell them in a sentence what you asked to do and that it waits for their answer on the card. Nothing they say approves it.",
};

/// The same call again while its ask still waits.
pub const STILL_ASKED: Said = Said {
    written: "This is still waiting for the person's answer. Don't make the call again, and don't describe what they are shown.",
    spoken: "This is still waiting for the person's answer on its card. Don't make the call again. Tell them it waits for their answer on the card. Nothing they say approves it.",
};

/// A service asks the person to confirm a call themselves.
pub const CONFIRM: Said = Said {
    written: "The service asks your owner to confirm this themselves. They have been asked; nothing is done until they answer. Don't make the call again, don't try another way, and don't describe what they are shown.",
    spoken: "The service asks your owner to confirm this themselves. They have been asked on a card; a card is not read aloud, and nothing is done until they answer there. Don't make the call again and don't try another way. Tell them a card is waiting for them to confirm this, and don't read out what it holds.",
};

/// A feature's grant is missing: the person is asked to connect.
pub const CONNECT: Said = Said {
    written: "This needs your owner to connect their account first. They have been asked. Make the call again once you are told they connected; don't describe what they are shown.",
    spoken: "This needs your owner to connect their account first. They have been asked on a card; a card is not read aloud. Tell them a card is waiting for them to connect their account, and don't describe what it holds. Make the call again once you are told they connected.",
};

/// Every one, for the checks.
pub const ALL: [(&str, &Said); 6] = [
    ("shown", &SHOWN),
    ("login", &LOGIN),
    ("asked", &ASKED),
    ("still_asked", &STILL_ASKED),
    ("confirm", &CONFIRM),
    ("connect", &CONNECT),
];

#[cfg(test)]
mod tests;
