//! A card's look (specs/034, ADR 0040): the one place that says how a
//! page sesh shows in a frame in the chat looks. Every card carries
//! `LEGACY_STYLE` (the frame rule, the base style and the buttons) and adds
//! only rules of its own after it; `pages::tests::
//! every_frame_in_the_chat_is_a_card` checks every framed page for it.
//!
//! Buttons: a plain `button` is the main action, `.alt` is secondary,
//! `.sm` is small, and `.danger`, then `.sure-go` on the second tap, mark
//! a thing that can't be undone (a frame can't ask with a dialog).
//!
//! specs/035 (ADR 0041): every card becomes a `Card` of `Block`s, drawn
//! by `render` through `words`' one escape. The constants and functions
//! below the model are today's, kept until the last card moves onto it.

use super::*;

// The model is used by the cards as they move onto it (specs/035 Phase 7).
#[allow(dead_code)]
pub(crate) mod fixtures;
pub(crate) mod icon;
#[allow(dead_code)]
pub(crate) mod render;
#[allow(dead_code)]
pub(crate) mod words;

/// A field's value, by a name that doesn't meet `serde_json::Value`.
#[allow(unused_imports)]
pub(crate) use model::Value as FieldValue;
#[allow(unused_imports)]
pub(crate) use model::*;

/// The shared style of a card on the model (research.md R6, R8): Open
/// WebUI's theme variables with its own fallbacks and two-colour mixes,
/// light and dark by `prefers-color-scheme` (which follows the frame's
/// `color-scheme`, set by `custom.css`), its control sizes, and the
/// blocks' classes. An operator's overrides of the variables reach it
/// unlayered; its mixes are in a layer so they lose to them.
#[allow(dead_code)]
pub(crate) const STYLE: &str = include_str!("style.css");

/// The theme variables a card's style reads from Open WebUI's, by name.
/// Must equal `webui::THEME_VARS` in `crates/sesh-cli/src/webui.rs`
/// (specs/035 T026), which `sesh doctor`'s `webui-features` checks
/// against the running Open WebUI; Open WebUI v0.13.5's `tailwind.css`.
#[allow(dead_code)]
pub(crate) const THEME_VARS: &[&str] = &[
    "--app-base-0",
    "--app-base-50",
    "--app-base-100",
    "--app-base-200",
    "--app-base-300",
    "--app-base-400",
    "--app-base-500",
    "--app-base-600",
    "--app-base-700",
    "--app-base-800",
    "--app-base-850",
    "--app-base-900",
    "--app-base-950",
    "--app-base-1000",
    "--app-bg",
    "--app-fg",
    "--app-font-family",
];

/// A card as data (specs/035 data-model.md): its label, its blocks and
/// whether it reloads itself. `render::card` draws it, through the one
/// escape; every word on it is a `Words` but the `Outside` text in its
/// marked places.
#[allow(dead_code)]
mod model {
    use super::icon::Icon;
    use super::words::{Line, Outside, Time, Words};
    use sesh_core::FieldKind;

    pub struct Card {
        /// The icon before the label: the kind's, or an approval's
        /// connector's (FR-031); never from outside text.
        pub icon: Icon,
        /// The small grey label above the title: "Memory", "Calendar".
        pub label: Words,
        pub blocks: Vec<Block>,
        /// Reload the card every so many seconds while it is open.
        pub poll: Option<u16>,
        /// Buttons a finger can hit: 36 pixels, not Open WebUI's 28 (the
        /// memory card, specs/031 SC-005).
        pub touch: bool,
    }

    impl Card {
        /// A card of `kind`, with its icon.
        pub fn new(kind: CardKind, label: impl Into<Words>) -> Self {
            Card {
                icon: kind.icon(),
                label: label.into(),
                blocks: Vec::new(),
                poll: None,
                touch: false,
            }
        }

        /// An approval card, with the icon of the connector that asks
        /// (its stored name, matched against fixed names).
        pub fn approval(connector: &str, label: impl Into<Words>) -> Self {
            Card {
                icon: Icon::of_connector(connector),
                ..Card::new(CardKind::Approval, label)
            }
        }

        pub fn touch(mut self) -> Self {
            self.touch = true;
            self
        }

        pub fn with(mut self, b: Block) -> Self {
            self.blocks.push(b);
            self
        }

        pub fn poll(mut self, secs: u16) -> Self {
            self.poll = Some(secs);
            self
        }
    }

    /// What a card is made of. Closed: a new kind of thing on a card is
    /// a new block here, drawn and tested in `render`.
    pub enum Block {
        Heading(Line),
        Subheading(Words),
        Note(Line),
        Warn(Words),
        /// Outside text, whole and pre-wrapped (a memory, a request).
        Quote(Outside),
        Fields(Vec<(Words, Value)>),
        List {
            rows: Vec<Row>,
            /// How many more there are than the card shows.
            more: u32,
        },
        Steps(Vec<Line>),
        Details {
            /// Keeps it open across redraws (`data-k`).
            key: &'static str,
            summary: Words,
            open: bool,
            blocks: Vec<Block>,
        },
        Form(Vec<Field>),
        /// Blocks that belong to one thing (a schedule's controls, a
        /// memory): their buttons send its `id`, and a field in it is
        /// collected before one elsewhere. With `edit`, the group has a
        /// second face, hidden until a `Target::Toggle` button shows it
        /// in place of the first.
        Group {
            id: Option<RowId>,
            blocks: Vec<Block>,
            edit: Vec<Block>,
        },
        Buttons {
            actions: Vec<Action>,
            expires: Option<Time>,
        },
        /// The gateway's own text in a box: the operator's command.
        Code(Words),
        Time(Time),
        /// A day's heading, in the person's locale.
        Day(Time),
        /// The live view's image stream (the live view only).
        Live,
        /// An approval's stored call (specs/012 research.md R4, specs/032):
        /// each label as the gateway stored it when the request was made
        /// (an extra argument's name is the agent's, so it is marked as
        /// one), each value whole. `full` is the details' list, every
        /// value in its box; otherwise the summary, a long text quoted.
        Call {
            rows: Vec<CallRow>,
            full: bool,
        },
        /// Choices whose options name things from outside (an approval's
        /// choices and its standing rule's scope, specs/022 R10, specs/015):
        /// each control's name and values are the gateway's, never the
        /// text beside them.
        Pick(Vec<Pick>),
    }

    pub struct CallRow {
        pub label: Outside,
        /// An argument the method declares no label for.
        pub extra: bool,
        pub kind: FieldKind,
        /// One a line: a list's items, or the one value.
        pub value: Vec<Outside>,
    }

    pub struct Pick {
        /// The control's name, which an action collects.
        pub name: &'static str,
        pub label: Line,
        pub input: PickInput,
    }

    pub enum PickInput {
        Tick {
            checked: bool,
        },
        /// One of these: its value, its label, and whether it is chosen.
        One(Vec<(&'static str, Line, bool)>),
    }

    pub enum Value {
        Outside(Outside),
        Words(Words),
        Time(Time),
    }

    pub struct Row {
        pub title: Line,
        pub sub: Option<Line>,
        pub actions: Vec<Action>,
        /// What the row's buttons send back as `id`.
        pub id: Option<RowId>,
    }

    /// A row's id as the handler gave it (a fact's id, a schedule's id, a
    /// site): letters, digits and `-_.:` only, so it is safe in an
    /// attribute as it is.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct RowId(String);

    impl RowId {
        pub fn new(s: &str) -> Option<Self> {
            (!s.is_empty()
                && s.len() <= 200
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':')))
            .then(|| RowId(s.to_string()))
        }

        pub fn as_str(&self) -> &str {
            &self.0
        }
    }

    pub struct Field {
        /// The control's id and name, which an action collects.
        pub id: &'static str,
        pub label: Words,
        pub input: Input,
    }

    pub enum Input {
        Text {
            value: Option<Outside>,
            max: u32,
        },
        Password {
            max: u32,
        },
        /// `HH:MM`, or empty.
        Time {
            value: Option<(u8, u8)>,
        },
        Number {
            value: i64,
            min: i64,
            max: i64,
        },
        Checkbox {
            checked: bool,
        },
        /// One of `group`; its value is the field's id.
        Radio {
            group: &'static str,
            checked: bool,
        },
        TextArea {
            value: Option<Outside>,
            max: u32,
        },
    }

    pub struct Action {
        /// The handler's `action` value, unchanged from today's cards.
        pub verb: &'static str,
        pub label: Words,
        pub style: Style,
        pub target: Target,
    }

    pub enum Style {
        Main,
        Alt,
        Small,
        /// The one two-tap confirm: the first tap asks `ask` in place,
        /// with `go` and `keep`.
        Danger {
            ask: Words,
            go: Words,
            keep: Words,
        },
    }

    pub enum Target {
        /// Post to the card's own handler, `path` after the card's
        /// address (empty: the address itself), with these fields.
        Post {
            path: &'static str,
            collect: &'static [&'static str],
        },
        /// Post to `path` as above; the answer's `replace` address, which
        /// must be a card of `kind`, becomes the frame's. An empty `path`
        /// posts nothing: the frame goes to `kind` with the same grant.
        Replace { path: &'static str, kind: CardKind },
        /// Post nothing: show the other face of the button's `Group`
        /// (a memory's editor, and back), in place.
        Toggle,
    }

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
        Google,
        Live,
        Agenda,
        Draft,
    }

    impl CardKind {
        pub const ALL: [CardKind; 11] = [
            CardKind::Approval,
            CardKind::Note,
            CardKind::Memory,
            CardKind::Schedules,
            CardKind::Logins,
            CardKind::SiteLogin,
            CardKind::TaskLogin,
            CardKind::Google,
            CardKind::Live,
            CardKind::Agenda,
            CardKind::Draft,
        ];

        /// Its addresses' prefixes; the first is where a new one goes.
        /// The schedules card's second is the address older messages hold.
        pub fn prefixes(self) -> &'static [&'static str] {
            match self {
                CardKind::Approval => &["/card/"],
                CardKind::Note => &["/note/"],
                CardKind::Memory => &["/memory-card/"],
                CardKind::Schedules => &["/schedules-card/", "/frame/"],
                CardKind::Logins => &["/logins-card/"],
                CardKind::SiteLogin => &["/credential-card/"],
                CardKind::TaskLogin => &["/task-login/"],
                CardKind::Google => &["/google-card/"],
                CardKind::Live => &["/live/"],
                CardKind::Agenda => &["/agenda-card/"],
                CardKind::Draft => &["/draft-card/"],
            }
        }

        pub fn prefix(self) -> &'static str {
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
                CardKind::Google => Icon::AddLink,
                CardKind::Live => Icon::Language,
                CardKind::Agenda => Icon::CalendarMonth,
                CardKind::Draft => Icon::EditNote,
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
                CardKind::Google => "consent link",
                CardKind::Live => "live grant",
                CardKind::Agenda => "page grant, Agenda",
                CardKind::Draft => "draft grant: owner, agent, draft id",
            }
        }

        /// How long its grant lasts, in seconds, where the card says:
        /// `None` for one that lasts until decided, the session, or the
        /// consent link's own time.
        pub fn lifetime(self) -> Option<u64> {
            match self {
                CardKind::Memory => Some(crate::pages::my_memories::CARD_SECS),
                CardKind::Logins => Some(crate::pages::logins_card::LOGINS_SECS),
                CardKind::Schedules | CardKind::TaskLogin => {
                    Some(crate::schedule::store::GRANT_SECS)
                }
                CardKind::SiteLogin => Some(crate::pages::credential_card::CARD_SECS),
                CardKind::Agenda | CardKind::Draft => Some(3600),
                CardKind::Approval | CardKind::Note | CardKind::Google | CardKind::Live => None,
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
}

/// The fragments, as literals, so `LEGACY_STYLE` is one constant and the frame
/// rule is written once.
macro_rules! frame {
    () => {
        "#card{border:1px solid #d4d4dc;border-radius:12px;padding:14px 16px}"
    };
}

macro_rules! base {
    () => {
        "body{font:14px system-ui;margin:2px}\
.who{font-size:13px;opacity:.7;margin:0 0 2px}h1{font-size:20px;margin:0 0 8px;overflow-wrap:anywhere}\
.note{font-size:13px;opacity:.8;margin:0 0 10px}bdi{unicode-bidi:isolate}\
details{font-size:13px;margin-top:10px}details>summary{opacity:.75;cursor:pointer}\
.row{display:flex;flex-wrap:wrap;gap:8px;align-items:center;margin:14px 0 2px}\
.item{display:flex;flex-wrap:wrap;align-items:center;gap:8px 10px;padding:9px 0;border-top:1px solid #8883}.item small{display:block;font-size:12px;opacity:.7}\
.item .sp,.item .sure{margin-left:auto;display:flex;flex-wrap:wrap;gap:6px;align-items:center}.item [hidden]{display:none}\
.exp{font-size:13px;opacity:.7;margin-left:auto}#result{font-size:14px;margin:8px 0 0}\
@media(prefers-color-scheme:dark){body{background:#111;color:#eee}}"
    };
}

macro_rules! buttons {
    () => {
        "button{display:inline-block;box-sizing:border-box;min-height:40px;border-radius:9px;padding:8px 18px;font-size:15px;font-weight:600;\
border:1px solid #1b1b1f;background:#1b1b1f;color:#fff;text-decoration:none;line-height:22px}\
button.alt{background:transparent;color:inherit;border-color:#9a9aa6;font-weight:400}\
button.sm{min-height:32px;padding:4px 12px;font-size:13px}button.danger{background:transparent;color:#a3261a;border-color:#d9a19b;font-weight:400}\
button.sure-go{background:#a3261a;border-color:#a3261a;color:#fff}\
@media(prefers-color-scheme:dark){button{background:#ececf1;color:#171717;border-color:#ececf1}\
button.alt{background:transparent;color:inherit;border-color:#777}button.danger{background:transparent;color:#ff9d92;border-color:#7a3a34}\
button.sure-go{background:#c0392b;border-color:#c0392b;color:#fff}}"
    };
}

/// The frame every card is drawn in: its border, corners and padding,
/// on `#card`. Pages carry it inside `LEGACY_STYLE`; the tests look for it.
#[cfg(test)]
pub(crate) const LEGACY_FRAME: &str = frame!();

/// The buttons alone, for a window a card opens (the live view's), so
/// it keeps the cards' buttons and colours.
pub(crate) const BUTTONS: &str = buttons!();

/// A card's whole shared style: the frame, the base (body, headings,
/// `.who`, `.note`, rows, `.item` rows, `details`, `#result`, `.exp`,
/// dark colours) and the buttons.
pub(crate) const LEGACY_STYLE: &str = concat!(frame!(), base!(), buttons!());

/// What every card's script starts with: one way to ask the gateway,
/// a line for what happened, and the frame's height. The card tells the
/// chat a number and nothing else, and acts on nothing the chat sends.
#[allow(dead_code)] // goes with T038
pub(super) const BASE_JS: &str = r#"async function post(url, body) {
  const r = await fetch(url, {method: "POST", headers: {"content-type": "application/json"}, body: JSON.stringify(body)});
  return [r.status, await r.json().catch(() => ({}))];
}
const tell = () => { if (parent !== window) parent.postMessage({type: "iframe:height", height: Math.ceil(document.body.getBoundingClientRect().height) + 16}, "*"); };
const say = (m) => { document.getElementById("result").textContent = m || ""; };
new ResizeObserver(tell).observe(document.body);"#;

/// A card whose script fills it: `#body` says "Loading…" until it does.
/// It holds nothing of the request: its script asks with the secret in
/// the frame's own address. No cookie, no stored state. `style` is the
/// card's own rules, after the shared ones.
#[allow(dead_code)] // goes with T038
pub(super) fn legacy_shell(title: &str, style: &str, script: &str) -> Response {
    legacy_page(title, style, "Loading…", script)
}

/// A card with `body` (the gateway's own HTML, escaped where it must
/// be) in `#body`, then `#result`, and `BASE_JS` before `script`.
#[allow(dead_code)] // goes with T038
pub(super) fn legacy_page(title: &str, style: &str, body: &str, script: &str) -> Response {
    let nonce = sesh_core::util::random_hex(16).unwrap_or_default();
    let html = format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'>\
<title>{title}</title><style>{LEGACY_STYLE}{style}</style>\
<div id=card><div id=body>{body}</div><p id=result></p></div><script nonce={nonce}>{BASE_JS}\n{script}</script>"
    );
    (super::my_schedules::headers(&nonce, true), Html(html)).into_response()
}

/// The one script of a card on the model (contracts/card-page.md): it
/// loads `/state` with the fragment's secret, draws, acts, collects,
/// asks twice for a thing that can't be undone, replaces the frame with
/// another card, polls, shows `<time>` in the person's locale, keeps
/// `details[data-k]` open across redraws and tells the chat its height.
/// Cards carry no script of their own (spec FR-008).
#[allow(dead_code)]
pub(crate) const CARD_JS: &str = include_str!("card.js");

/// A card's shell (contracts/card-page.md): the shared style, the card
/// with its label and "Loading…" drawn by the renderer, and `CARD_JS`
/// with this answer's nonce, its only script. After the shared style,
/// the operator's stylesheet (`/theme.css`, ADR 0041), so it can
/// override Open WebUI's variables for cards as for Open WebUI. It holds nothing of the
/// request: the script asks with the secret in the frame's own address.
/// `kind` decides the policy: only the live view shows images (`blob:`).
#[allow(dead_code)]
pub(super) fn page(kind: CardKind, label: impl Into<words::Words>) -> Response {
    shell(kind, label.into(), "", false)
}

/// The same shell as a page of its own, never framed (the memories and
/// schedules pages, which take the cards' blocks so a rule stays in one
/// place): the card fills the page, with no frame around it.
pub(super) fn full_page(kind: CardKind, label: impl Into<words::Words>) -> Response {
    shell(kind, label.into(), "", true)
}

/// The live view's shell (spec FR-008's one exception): the card's
/// shell, with the view's own stream script (`stream`, a fixed file)
/// before `CARD_JS` in the same nonce'd script, and a policy that lets it
/// open its stream (`ws:`/`wss:`) and show the frames (`blob:`). The
/// stream runs only from events, so it may use `CARD_JS`'s `say`.
pub(crate) fn live_page(label: impl Into<words::Words>, stream: &'static str) -> Response {
    shell(CardKind::Live, label.into(), stream, false)
}

fn shell(kind: CardKind, label: words::Words, stream: &str, full: bool) -> Response {
    let nonce = sesh_core::util::random_hex(16).unwrap_or_default();
    let class = if full { " class=page" } else { "" };
    let card = render::card(
        &Card::new(kind, label.clone()).with(Block::Note(words::Line::from("Loading…"))),
    );
    let html = format!(
        "<!doctype html><html lang=en{class}><meta charset=utf-8>\
<meta name=viewport content='width=device-width,initial-scale=1'>\
<meta name=color-scheme content=\"light dark\"><title>{}</title><style>{STYLE}</style>\
<link rel=stylesheet href=/theme.css>{card}<script nonce={nonce}>{stream}{CARD_JS}</script>",
        label.html()
    );
    let (connect, images) = if kind == CardKind::Live {
        (" ws: wss:", " img-src blob:;")
    } else {
        ("", "")
    };
    let policy = format!(
        "default-src 'none'; style-src 'self' 'unsafe-inline'; script-src 'nonce-{nonce}'; \
connect-src 'self'{connect}; font-src 'self';{images} base-uri 'none'; form-action 'none'"
    );
    (
        [
            (axum::http::header::CONTENT_SECURITY_POLICY, policy),
            (
                axum::http::header::REFERRER_POLICY,
                "no-referrer".to_string(),
            ),
            (axum::http::header::CACHE_CONTROL, "no-store".to_string()),
        ],
        Html(html),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn shell(kind: CardKind) -> (String, String) {
        let r = page(kind, "Memory");
        let csp = r.headers()[axum::http::header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap()
            .to_string();
        let body = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
        (csp, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn the_shell_carries_one_script_the_nonced_card_script() {
        let (csp, html) = shell(CardKind::Memory).await;
        let nonce = csp
            .split("'nonce-")
            .nth(1)
            .and_then(|s| s.split('\'').next())
            .unwrap();
        assert_eq!(nonce.len(), 32, "{csp}");
        assert_eq!(html.matches("<script").count(), 1, "{html}");
        assert!(html.contains(&format!("<script nonce={nonce}>{CARD_JS}</script>")));
        assert!(html.contains("<meta name=color-scheme content=\"light dark\">"));
        assert!(html.contains(&format!("<style>{STYLE}</style>")));
        // The operator's stylesheet (ADR 0041), after the shared style so
        // its overrides win; from the cards' own origin only.
        assert!(html.contains(&format!(
            "<style>{STYLE}</style><link rel=stylesheet href=/theme.css>"
        )));
        assert!(csp.contains("style-src 'self' 'unsafe-inline'"), "{csp}");
        assert!(html.contains(
            "<div id=card><p class=who><span class=\"ico ico-psychology\" aria-hidden=true></span>Memory</p><p class=note>Loading…</p>\
<p id=result role=status></p></div>"
        ));
        assert!(!html.to_ascii_lowercase().contains("<a "));
        assert!(
            !csp.contains("unsafe-eval") && !csp.contains("img-src"),
            "{csp}"
        );
        for d in [
            "default-src 'none'",
            "connect-src 'self'",
            // The icon font, from the cards' own origin (FR-032).
            "font-src 'self'",
            "base-uri 'none'",
            "form-action 'none'",
        ] {
            assert!(csp.contains(d), "{csp}");
        }
        // Who may frame it is said in one place only (pages::who_may_frame).
        assert!(!csp.contains("frame-ancestors"));
        // Two shells never share a nonce.
        let (other, _) = shell(CardKind::Memory).await;
        // A page of its own is the same shell, filling the page.
        let r = full_page(CardKind::Memory, "Memory");
        let body = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
        let body = String::from_utf8(body.to_vec()).unwrap();
        assert!(body.starts_with("<!doctype html><html lang=en class=page>"));
        assert!(STYLE.contains("html.page #card{border:0}"));
        assert_ne!(csp, other);
        // Only the live view shows images, from its own stream.
        let (live, _) = shell(CardKind::Live).await;
        assert!(live.contains("img-src blob:;"), "{live}");
    }

    #[test]
    fn the_theme_variables_are_the_ones_the_doctor_checks() {
        // `webui::THEME_VARS` (sesh-cli) is what `sesh doctor` checks
        // Open WebUI still uses; the cards declare these. One list, twice.
        let cli = include_str!("../../../../sesh-cli/src/webui.rs");
        let start = cli.find("pub const THEME_VARS").expect("webui::THEME_VARS");
        let list = &cli[start..start + cli[start..].find("];").unwrap()];
        let theirs: Vec<&str> = list.split('"').skip(1).step_by(2).collect();
        assert_eq!(
            theirs, THEME_VARS,
            "card::THEME_VARS and webui::THEME_VARS differ"
        );
    }

    #[test]
    fn the_card_script_reads_the_contracts_attributes_and_nothing_from_the_chat() {
        for a in [
            "data-act",
            "dataset.act",
            "dataset.id",
            "dataset.collect",
            "data-danger",
            "dataset.ask",
            "dataset.go",
            "dataset.keep",
            "data-replace",
            "dataset.poll",
            "dataset.at",
            "dataset.style",
            "details[data-k]",
            "iframe:height",
            "/state",
            "here === base ? location.search : \"\"",
            // The schedules card's older address acts at its own.
            ".replace(/^\\/frame\\//, \"/schedules-card/\")",
            // A replace inside a row goes to that row's card.
            "encodeURIComponent(row.dataset.id)",
            // A field in the button's own row or group comes first.
            "value(card, row, name)",
            // A group's second face, shown in place (a memory's editor).
            "data-toggle",
        ] {
            assert!(CARD_JS.contains(a), "{a}");
        }
        // It listens to no message, writes no text as markup but the
        // gateway's own card, and loads nothing.
        for no in [
            "\"message\"",
            "'message'",
            "innerHTML",
            "insertAdjacentHTML",
            "document.write",
            "eval(",
            "Function(",
            "import(",
            "createElement(\"script",
            "localStorage",
            "cookie",
        ] {
            assert!(!CARD_JS.contains(no), "{no}");
        }
        assert_eq!(CARD_JS.matches("outerHTML").count(), 1);
        assert_eq!(CARD_JS.matches("postMessage").count(), 1);
    }

    #[test]
    fn a_card_can_hand_the_script_on_to_the_card_it_shows() {
        // specs/035 T033: a task's login card is opened with the task's
        // grant, and shows a site login card made for it. Its answer
        // names that card's address and secret (`at`), and the script
        // asks there from then on: same origin, a path, never another
        // host or a scheme.
        for a in [
            "t.at",
            "typeof t.at.path === \"string\"",
            "typeof t.at.secret === \"string\"",
            "/^\\/[a-z]/.test(t.at.path)",
            "here + \"/state\"",
            "{secret: key}",
        ] {
            assert!(CARD_JS.contains(a), "{a}");
        }
        assert!(!CARD_JS.contains("base + \"/state\""));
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

    #[test]
    fn the_style_reads_open_webuis_theme_and_stays_small() {
        // specs/035 FR-013..FR-015, research.md R6-R8.
        for v in THEME_VARS {
            assert!(STYLE.contains(v), "{v} is not declared");
        }
        for v in ["--app-bg", "--app-fg", "--app-font-family"] {
            assert!(STYLE.contains(&format!("var({v}")), "{v} is not read");
        }
        // A step the style reads falls back to Open WebUI's own grey.
        for v in THEME_VARS.iter().filter(|v| v.starts_with("--app-base-")) {
            let read = format!("var({v},");
            if STYLE.contains(&read) {
                assert_eq!(STYLE.matches(&read).count(), 1, "{v}");
            } else {
                assert!(
                    !STYLE.contains(&format!("var({v})")),
                    "{v} without its fallback"
                );
            }
        }
        // Every step of the scale is mixed from a two-colour theme, light
        // and dark, as Open WebUI mixes it.
        for v in THEME_VARS.iter().filter(|v| v.starts_with("--app-base-")) {
            assert_eq!(STYLE.matches(&format!("{v}:")).count(), 2, "{v}");
        }
        // 6 KiB, and about 900 bytes for the icons (specs/035 FR-031).
        assert!(STYLE.len() < 7 * 1024, "{} bytes", STYLE.len());
        assert!(STYLE.contains("color-scheme:light dark"));
        assert!(STYLE.contains("html,body{background:var(--bg)"));
        assert!(STYLE.contains("@media (prefers-color-scheme:dark)"));
        // Open WebUI's sizes: buttons 28 pixels, small ones 24, and the
        // memory card's 36 (specs/031 SC-005).
        assert!(STYLE.contains("button{display:inline-flex") && STYLE.contains("min-height:28px"));
        assert!(STYLE.contains("button.sm{min-height:24px"));
        assert!(STYLE.contains("#card.touch button{min-height:36px}"));
        // Usable at 358 pixels: nothing wider than the frame, rows wrap.
        assert!(STYLE.contains("#card{box-sizing:border-box;max-width:100%"));
        assert!(STYLE.contains("overflow-wrap:anywhere"));
        // Every class the renderer writes has a rule.
        for c in [
            ".who",
            ".note",
            ".warn",
            ".quote",
            ".value",
            "dl.fields",
            ".item",
            ".main",
            ".acts",
            ".more",
            ".steps",
            ".row",
            ".exp",
            ".form",
            "label.field",
            "label.check",
            "pre.code",
            ".live",
            "#result",
            ".mk",
            "mark.na",
            "button.alt",
            "button.danger",
            "button.go",
            "button.keep",
            ".ask",
            "h2",
        ] {
            assert!(STYLE.contains(c), "{c}");
        }
        // Nothing it loads but the icon font, from the cards' own origin
        // (FR-032): no other address, no import.
        assert_eq!(STYLE.matches("url(").count(), 1);
        assert!(STYLE.contains("url(/card-icons.woff2)"));
        for no in ["@import", "http"] {
            assert!(!STYLE.contains(no), "{no}");
        }
    }
}
