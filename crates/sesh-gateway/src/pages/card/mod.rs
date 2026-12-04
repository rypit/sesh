//! The cards of the pages that are not ported yet (specs/034, specs/035):
//! their kinds, addresses and shells, on the core's card model
//! (`core::cards::model`, specs/037), which is the one copy. These go as
//! their features are ported (ADR 0043 d21).

use super::*;

pub(crate) mod fixtures;

#[cfg(test)]
pub(crate) use crate::core::cards::model::CARD_JS;
pub(crate) use crate::core::cards::model::{
    Action, Block, CallRow, Card, Field, Input, Pick, PickInput, Row, RowId, STYLE, Style, Target,
    icon, render, words,
};
use icon::Icon;

/// Every kind of card (data-model.md `CardKind`): its framed
/// prefixes, its grant and how long the grant lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardKind {
    Approval,
    Note,
    Memory,
    Schedules,
    Logins,
    SiteLogin,
    TaskLogin,
    Live,
}

impl CardKind {
    pub const ALL: [CardKind; 8] = [
        CardKind::Approval,
        CardKind::Note,
        CardKind::Memory,
        CardKind::Schedules,
        CardKind::Logins,
        CardKind::SiteLogin,
        CardKind::TaskLogin,
        CardKind::Live,
    ];

    /// Its addresses' prefixes; the first is where a new one goes.
    /// The schedules card's second is the address older messages hold.
    pub const fn prefixes(self) -> &'static [&'static str] {
        match self {
            CardKind::Approval => &["/card/"],
            CardKind::Note => &["/note/"],
            CardKind::Memory => &["/memory-card/"],
            CardKind::Schedules => &["/schedules-card/", "/frame/"],
            CardKind::Logins => &["/logins-card/"],
            CardKind::SiteLogin => &["/credential-card/"],
            CardKind::TaskLogin => &["/task-login/"],
            CardKind::Live => &["/live/"],
        }
    }

    pub const fn prefix(self) -> &'static str {
        self.prefixes()[0]
    }

    /// Its icon (FR-031). An approval's is its connector's
    /// (`Card::approval`); this is the one it shows otherwise.
    pub fn icon(self) -> Icon {
        match self {
            CardKind::Approval => Icon::VerifiedUser,
            CardKind::Note | CardKind::Memory => Icon::Psychology,
            CardKind::Schedules => Icon::EventRepeat,
            CardKind::Logins => Icon::Key,
            CardKind::SiteLogin => Icon::Password,
            CardKind::TaskLogin => Icon::LockOpen,
            CardKind::Live => Icon::Language,
        }
    }

    /// What opens it.
    pub fn grant(self) -> &'static str {
        match self {
            CardKind::Approval => "approval card",
            CardKind::Note => "none (counts in the query)",
            CardKind::Memory => "page grant, Memories",
            CardKind::Schedules | CardKind::TaskLogin => "page grant, Schedules",
            CardKind::Logins => "page grant, Logins",
            CardKind::SiteLogin => "one-time form",
            CardKind::Live => "live grant",
        }
    }

    /// How long its grant lasts, in seconds, where the card says:
    /// `None` for one that lasts until decided or for the session.
    pub fn lifetime(self) -> Option<u64> {
        match self {
            CardKind::Memory => Some(crate::pages::my_memories::CARD_SECS),
            CardKind::Logins => Some(crate::pages::logins_card::LOGINS_SECS),
            CardKind::Schedules | CardKind::TaskLogin => Some(crate::schedule::store::GRANT_SECS),
            CardKind::SiteLogin => Some(crate::pages::credential_card::CARD_SECS),
            CardKind::Approval | CardKind::Note | CardKind::Live => None,
        }
    }
}

/// A card's address: the approvals listener, the kind's prefix, the
/// rest of its path (the grant, and for some a segment or a query),
/// and the secret in the fragment, never in the request.
pub fn address(base: &str, kind: CardKind, rest: &str, secret: &str) -> String {
    let base = base.trim_end_matches('/');
    let prefix = kind.prefix();
    if secret.is_empty() {
        format!("{base}{prefix}{rest}")
    } else {
        format!("{base}{prefix}{rest}#{secret}")
    }
}

impl From<CardKind> for Icon {
    fn from(k: CardKind) -> Icon {
        k.icon()
    }
}

impl Card {
    /// An approval card, with the icon of the connector that asks (its
    /// stored name, matched against fixed names).
    pub fn approval(connector: &str, label: impl Into<words::Words>) -> Self {
        Card::new(of_connector(connector), label)
    }
}

/// An approval card's icon, by the connector that asks (FR-031): the
/// connector's own name as the gateway stored it, matched against fixed
/// names; anything else is the approval's own.
pub fn of_connector(connector: &str) -> Icon {
    match connector {
        "browser" => Icon::Language,
        "schedule" => Icon::EventRepeat,
        "feeds" => Icon::RssFeed,
        _ => Icon::VerifiedUser,
    }
}

/// The cards' old buttons, for the one window a card opens that is not
/// a card (the live view's control window), so it keeps their look.
pub(crate) const BUTTONS: &str = "button{display:inline-block;box-sizing:border-box;min-height:40px;border-radius:9px;padding:8px 18px;font-size:15px;font-weight:600;\
border:1px solid #1b1b1f;background:#1b1b1f;color:#fff;text-decoration:none;line-height:22px}\
button.alt{background:transparent;color:inherit;border-color:#9a9aa6;font-weight:400}\
button.sm{min-height:32px;padding:4px 12px;font-size:13px}button.danger{background:transparent;color:#a3261a;border-color:#d9a19b;font-weight:400}\
button.sure-go{background:#a3261a;border-color:#a3261a;color:#fff}\
@media(prefers-color-scheme:dark){button{background:#ececf1;color:#171717;border-color:#ececf1}\
button.alt{background:transparent;color:inherit;border-color:#777}button.danger{background:transparent;color:#ff9d92;border-color:#7a3a34}\
button.sure-go{background:#c0392b;border-color:#c0392b;color:#fff}}";

/// A card's shell (contracts/card-page.md): the core's, with the kind's
/// icon (none for an approval until its secret is proved).
pub(super) fn page(kind: CardKind, label: impl Into<words::Words>) -> Response {
    shell(kind, label.into(), "", false)
}

/// The same shell as a page of its own, never framed.
pub(super) fn full_page(kind: CardKind, label: impl Into<words::Words>) -> Response {
    shell(kind, label.into(), "", true)
}

/// The live view's shell: its stream script before `CARD_JS`.
pub(crate) fn live_page(label: impl Into<words::Words>, stream: &'static str) -> Response {
    shell(CardKind::Live, label.into(), stream, false)
}

fn shell(kind: CardKind, label: words::Words, stream: &str, full: bool) -> Response {
    let icon = (kind != CardKind::Approval).then(|| kind.icon());
    crate::core::cards::model::shell(icon, label, stream, full, kind == CardKind::Live)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_approval_shell_holds_an_empty_icon_until_its_card_is_drawn() {
        let r = page(CardKind::Approval, "Memory");
        let body = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
        let html = String::from_utf8(body.to_vec()).unwrap();
        assert!(
            html.contains(&format!("<p class=who>{}Memory</p>", icon::BLANK)),
            "{html}"
        );
        let r = page(CardKind::Logins, "Memory");
        let body = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
        let html = String::from_utf8(body.to_vec()).unwrap();
        assert!(html.contains(&CardKind::Logins.icon().html()), "{html}");
    }

    #[test]
    fn each_kind_of_card_has_its_icon() {
        let want = [
            (CardKind::Approval, Icon::VerifiedUser),
            (CardKind::Note, Icon::Psychology),
            (CardKind::Memory, Icon::Psychology),
            (CardKind::Schedules, Icon::EventRepeat),
            (CardKind::Logins, Icon::Key),
            (CardKind::SiteLogin, Icon::Password),
            (CardKind::TaskLogin, Icon::LockOpen),
            (CardKind::Live, Icon::Language),
        ];
        assert_eq!(want.len(), CardKind::ALL.len());
        for (k, i) in want {
            assert_eq!(k.icon(), i, "{k:?}");
        }
    }

    #[test]
    fn an_approval_shows_the_icon_of_the_connector_that_asks() {
        for (c, i) in [
            ("browser", Icon::Language),
            ("schedule", Icon::EventRepeat),
            ("feeds", Icon::RssFeed),
            ("docs", Icon::VerifiedUser),
            ("testgate", Icon::VerifiedUser),
            ("mail", Icon::VerifiedUser),
            ("Feeds", Icon::VerifiedUser),
            ("feeds ", Icon::VerifiedUser),
            ("<b>feeds", Icon::VerifiedUser),
            ("", Icon::VerifiedUser),
        ] {
            assert_eq!(of_connector(c), i, "{c:?}");
        }
    }

    #[test]
    fn every_kind_of_card_is_framed_at_its_prefixes_and_addressed_one_way() {
        for k in CardKind::ALL {
            for p in k.prefixes() {
                let framed = FRAMED_CARDS.contains(p) || FRAMED_TREES.contains(p);
                assert!(framed, "{k:?} {p}");
            }
            assert!(!k.grant().is_empty());
        }
        for p in FRAMED_CARDS.iter().chain(FRAMED_TREES) {
            assert!(
                CardKind::ALL.iter().any(|k| k.prefixes().contains(p)),
                "{p} has no kind"
            );
        }
        assert_eq!(CardKind::Memory.lifetime(), Some(3600));
        assert_eq!(CardKind::Schedules.lifetime(), Some(30 * 86_400));
        assert_eq!(CardKind::SiteLogin.lifetime(), Some(900));
        assert_eq!(CardKind::Approval.lifetime(), None);
        assert_eq!(
            address("https://sesh.example/", CardKind::Memory, "g1", "s3"),
            "https://sesh.example/memory-card/g1#s3"
        );
        assert_eq!(
            address("https://sesh.example", CardKind::Schedules, "g1?s=x", "s3"),
            "https://sesh.example/schedules-card/g1?s=x#s3"
        );
        assert_eq!(
            address("https://sesh.example", CardKind::Note, "g1?added=1", ""),
            "https://sesh.example/note/g1?added=1"
        );
    }
}
