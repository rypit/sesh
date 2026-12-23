//! The card model (specs/035, ADR 0041; specs/037 contract §8, ADR 0043
//! d8): the one place that says how a page sesh shows in a frame in the
//! chat is drawn. A card is a [`Card`] of [`Block`]s, drawn by
//! [`render::card`] through [`words`]' one escape, in one shell
//! ([`shell`]) with the shared [`STYLE`] and the one script, [`CARD_JS`].
//! It is the core's: a feature builds a `Card` and writes no HTML, no
//! style and no script.
//!
//! Buttons: `Style::Main` is the main action, `Alt` secondary, `Small`
//! small, and `Danger` the one two-tap confirm, asked in place (a frame
//! can't ask with a dialog). The confirm is the card's, never a gate.

pub mod icon;
pub mod render;
pub mod words;

use axum::response::{Html, IntoResponse, Response};
use icon::Icon;
use words::{Clock, Host, Line, Outside, Time, Words};

/// The shared style of a card (specs/035 research.md R6, R8): Open
/// WebUI's theme variables with its own fallbacks and two-colour mixes,
/// light and dark by `prefers-color-scheme` (which follows the frame's
/// `color-scheme`, set by `custom.css`), its control sizes, and the
/// blocks' classes. An operator's overrides of the variables reach it
/// unlayered; its mixes are in a layer so they lose to them.
pub const STYLE: &str = include_str!("style.css");

/// How tall a card may be, in CSS pixels, at a phone's width (the
/// gallery's 358): one phone screen with the chat's own bar and box
/// around it (specs/101). Every card as first drawn fits in it; what
/// the person opens (a fold, a long list scrolled) may go past it.
pub const PHONE_HEIGHT: u32 = 600;

/// The live view's own rules, as it has a script of its own: the pointer
/// drawn over its picture and the ring of a click (specs/049, ADR 0050
/// d6). Carried only where a live view is: its shell, its larger window
/// and its stills. No other card pays for them.
pub const LIVE_STYLE: &str = include_str!("live.css");

/// A forecast's own rules (specs/097, ADR 0093): its layout, its icons,
/// the bars of its days and the one movement it has, inside a
/// reduced-motion query. Carried only by a card declared to draw one
/// (`CardDecl::forecast`): its shell and its stills. No other card pays
/// for them.
pub const FORECAST_STYLE: &str = include_str!("forecast.css");

/// A route's own rules (specs/098, ADR 0095): its layout, its icons, the
/// map's box and its plain line. Carried only by a card declared to draw
/// a map (`CardDecl::map`): its shell, with the map's files, and its
/// stills. No other card pays for them.
pub const ROUTE_STYLE: &str = include_str!("route.css");

/// A job's list's own rules (specs/100): what changes by kind, and the
/// rows, one line each, in a box that scrolls. Carried by an ask's shell,
/// since a list is an ask, and by a list's stills. No other card pays.
pub const LIST_STYLE: &str = include_str!("list.css");

/// The rules a card's shell carries beyond the shared style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Own {
    /// None.
    Plain,
    /// The live view's ([`LIVE_STYLE`]), with its stream and pictures.
    Live,
    /// A forecast's ([`FORECAST_STYLE`]).
    Forecast,
    /// A route's ([`ROUTE_STYLE`]), with the map's files and script
    /// (ADR 0095).
    Map,
    /// An ask's: a list's ([`LIST_STYLE`]).
    Ask,
}

/// The theme variables a card's style reads from Open WebUI's, by name.
/// Must equal `webui::THEME_VARS` in `crates/sesh-cli/src/webui.rs`
/// (specs/035 T026), which `sesh doctor`'s `webui-features` checks
/// against the running Open WebUI; Open WebUI v0.13.5's `tailwind.css`.
#[cfg(test)]
pub const THEME_VARS: &[&str] = &[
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

/// The one script of a card (contracts/card-page.md): it loads `/state`
/// with the fragment's secret, draws, acts, collects, asks twice for a
/// thing that can't be undone, replaces the frame with another card,
/// polls, shows `<time>` in the person's locale, keeps `details[data-k]`
/// open across redraws and tells the chat its height. Cards carry no
/// script of their own.
pub const CARD_JS: &str = include_str!("card.js");

/// A card as data (specs/035 data-model.md): its icon and label, its
/// blocks and whether it reloads itself. `render::card` draws it, through
/// the one escape; every word on it is a `Words` but the `Outside` text
/// in its marked places.
pub struct Card {
    /// The icon before the label: the card's declared icon, or an ask's
    /// feature's; never from outside text.
    pub icon: Icon,
    /// The quiet kind line above the title: "Memory", "Login".
    pub label: Words,
    /// Who it is from, after the label on the kind line: "Robin asks".
    pub by: Option<Line>,
    /// What its times are read against: the core sets it on every card
    /// it draws (the person's zone and date style), the gallery a fixed
    /// one. None: times in UTC, whole.
    pub clock: Option<Clock>,
    pub blocks: Vec<Block>,
    /// Reload the card every so many seconds while it is open.
    pub poll: Option<u16>,
    /// Buttons a finger can hit: 36 pixels, not Open WebUI's 28 (the
    /// memory card, specs/031 SC-005).
    pub touch: bool,
}

impl Card {
    /// A card with this icon and label.
    pub fn new(icon: impl Into<Icon>, label: impl Into<Words>) -> Self {
        Card {
            icon: icon.into(),
            label: label.into(),
            by: None,
            clock: None,
            blocks: Vec::new(),
            poll: None,
            touch: false,
        }
    }

    /// Who it is from, on the kind line.
    pub fn by(mut self, who: Line) -> Self {
        self.by = Some(who);
        self
    }

    /// Its times read against `c`.
    pub fn at(mut self, c: Clock) -> Self {
        self.clock = Some(c);
        self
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

    /// Whether it draws a forecast, anywhere: then its page needs the
    /// forecast's rules.
    pub fn has_forecast(&self) -> bool {
        self.has(&|b| matches!(b, Block::Forecast(_)))
    }

    /// Whether it draws a list's rows, anywhere: then its still needs
    /// the list's rules.
    pub fn has_ticks(&self) -> bool {
        self.has(&|b| matches!(b, Block::Ticks { .. }))
    }

    /// Whether it draws a route, anywhere: then its page needs the
    /// route's rules and the map (ADR 0095).
    pub fn has_route(&self) -> bool {
        self.has(&|b| matches!(b, Block::Route(_)))
    }

    fn has(&self, is: &dyn Fn(&Block) -> bool) -> bool {
        fn walk(bs: &[Block], is: &dyn Fn(&Block) -> bool) -> bool {
            bs.iter().any(|b| {
                is(b)
                    || match b {
                        Block::Details { blocks, .. } => walk(blocks, is),
                        Block::Group { blocks, edit, .. } => walk(blocks, is) || walk(edit, is),
                        Block::Scroll(blocks) => walk(blocks, is),
                        _ => false,
                    }
            })
        }
        walk(&self.blocks, is)
    }

    /// Every action anywhere on the card, in order: what the core checks
    /// against the card's declared buttons.
    pub fn actions(&self) -> Vec<&Action> {
        fn walk<'a>(bs: &'a [Block], out: &mut Vec<&'a Action>) {
            for b in bs {
                match b {
                    Block::List { rows, .. } => {
                        for r in rows {
                            out.extend(r.actions.iter().chain(&r.more));
                        }
                    }
                    Block::Details { blocks, .. } => walk(blocks, out),
                    Block::Group { blocks, edit, .. } => {
                        walk(blocks, out);
                        walk(edit, out);
                    }
                    Block::Scroll(blocks) => walk(blocks, out),
                    Block::Buttons { actions, .. } => out.extend(actions.iter()),
                    _ => {}
                }
            }
        }
        let mut out = vec![];
        walk(&self.blocks, &mut out);
        out
    }
}

/// What a card is made of. Closed: a new kind of thing on a card is a
/// new block (or a new kind of [`Value`]) here, drawn and tested in
/// `render`. A card reads in one order: its kind line, one heading, its
/// content, then its actions.
pub enum Block {
    /// The card's one heading: its question or its title.
    Heading(Line),
    /// A section's heading within the card.
    Subheading(Words),
    /// The gateway's quiet words: a hint, a line under a thing.
    Note(Line),
    /// Where a thing stands, with its icon: "You approved this."
    State {
        icon: Icon,
        said: Line,
    },
    Warn(Words),
    /// Outside text, whole and pre-wrapped (a memory, a request).
    Quote(Outside),
    /// Facts, each under its label (or none, a thing that says what it
    /// is), each drawn as what it is: text, a quote, a file, a site, a
    /// schedule, a time. Never as a form.
    Fields(Vec<Fact>),
    List {
        rows: Vec<Row>,
        /// How many more there are than the card shows.
        more: u32,
    },
    Steps(Vec<Line>),
    /// A job's steps down one line, each with its mark: where it
    /// stands, its title in bold, what it is for and, under that, what
    /// proved it, why it is stuck or what it waits for.
    Track(Vec<Stage>),
    Details {
        /// Keeps it open across redraws (`data-k`).
        key: &'static str,
        summary: Words,
        open: bool,
        blocks: Vec<Block>,
    },
    Form(Vec<Field>),
    /// Blocks that belong to one thing (a schedule's controls, a memory):
    /// their buttons send its `id`, and a field in it is collected before
    /// one elsewhere. With `edit`, the group has a second face, hidden
    /// until a `Target::Toggle` button shows it in place of the first.
    Group {
        id: Option<RowId>,
        blocks: Vec<Block>,
        edit: Vec<Block>,
    },
    /// Blocks that can run long (a list of things, each with its
    /// buttons), in a box that scrolls once it is taller than its share
    /// of a phone's screen, so the card still fits one (specs/101). On a
    /// person's own page it has no bound.
    Scroll(Vec<Block>),
    /// Actions. With a `Style::Main` among them, the card's decision:
    /// set apart from the content, full width on a phone.
    Buttons {
        actions: Vec<Action>,
        expires: Option<Time>,
    },
    /// The gateway's own text in a box: the operator's command.
    Code(Words),
    Time(Time),
    /// A day's heading, in the person's words ("Today").
    Day(Time),
    /// The live view's image stream (the live view only); the card's
    /// status line follows it.
    Live,
    /// "Exactly what will be done": every argument of an approval's
    /// stored call, as it will run (specs/012 research.md R4, specs/032):
    /// each under the gateway's label or, for one the action doesn't
    /// declare, its raw name (the agent's: outside text, marked as code),
    /// each value whole.
    Call(Vec<CallRow>),
    /// Choices whose options name things from outside (an approval's
    /// choices and its standing rule's scope): each control's name and
    /// values are the gateway's, never the text beside them.
    Pick(Vec<Pick>),
    /// Many things to tick (a job's list, specs/100): what they change,
    /// counted by kind, then each on one line in a box that scrolls.
    /// Every box has the one name, and its value is the gateway's number
    /// for the row, never text.
    Ticks {
        name: &'static str,
        heading: Words,
        tally: Vec<Tally>,
        rows: Vec<Tick>,
    },
    /// The weather in one place (specs/097): drawn only on a card
    /// declared to draw one, whose page carries [`FORECAST_STYLE`].
    Forecast(Forecast),
    /// A route: where to, how long, its line and its steps (specs/098);
    /// drawn only by a card declared to draw a map.
    Route(Route),
}

/// A forecast as a card shows it: the weather in one place now, over the
/// next hours and the days ahead. Every number is the gateway's, typed;
/// the place is the only outside text; the icons are the closed set.
pub struct Forecast {
    /// Where, as a service named it: outside text, at most two lines.
    pub place: Option<Outside>,
    /// The temperature now, in whole degrees, and its icon.
    pub now: Option<i64>,
    pub icon: Icon,
    /// The weather in a word or two, with today's high and low:
    /// "Clear · H 75° · L 58°".
    pub said: Line,
    /// Facts, joined by " · ": "Feels like 73°".
    pub facts: Vec<Words>,
    /// The hours' heading, and the hours.
    pub hours_title: Words,
    pub hours: Vec<Hour>,
    /// The days' heading, and the days.
    pub days_title: Words,
    pub days: Vec<Ahead>,
    /// The quiet line at its foot: whose data, and when it was read.
    pub source: Line,
}

/// A route as a card shows it (specs/098): where to, and from; how long;
/// the line it takes; its steps. Every number is the gateway's, typed;
/// the places and roads are outside text; the icons are the closed set.
pub struct Route {
    /// Where to, as a service named it: the heading.
    pub to: Outside,
    /// Under it: the rest of where to, and where from.
    pub under: Line,
    /// How long, drawn large: "14 min", "1 h 25 min".
    pub minutes: u32,
    /// The mode's icon, beside the minutes.
    pub icon: Icon,
    /// "4.2 mi · Driving · arrive 10:58 PM".
    pub said: Line,
    /// A quiet line: "No live traffic".
    pub quiet: Option<Line>,
    /// The line it takes, (longitude, latitude), start first: the plain
    /// line drawn on the card, and the numbers the map's script reads.
    pub line: Vec<(f64, f64)>,
    /// Drawn dotted: on foot.
    pub dotted: bool,
    /// The steps' summary ("5 steps") and the steps, folded unless
    /// `open`.
    pub steps_title: Words,
    pub steps: Vec<Turn>,
    pub open: bool,
}

/// One step of a route: its arrow, what to do, and how far it goes.
pub struct Turn {
    pub icon: Icon,
    pub said: Line,
    pub far: Option<Words>,
}

/// One hour of a forecast: when ("Now", "14"), its icon, its chance of
/// rain or snow in percent where worth saying, and its temperature.
pub struct Hour {
    pub at: Words,
    pub icon: Icon,
    pub wet: Option<u8>,
    pub degrees: Option<i64>,
}

/// One day of a forecast: its name, its icon, its chance of rain or
/// snow, and its lowest and highest, which place its bar.
pub struct Ahead {
    pub day: Words,
    pub icon: Icon,
    pub wet: Option<u8>,
    pub low: i64,
    pub high: i64,
}

/// One step on a [`Block::Track`] or in a [`Value::Track`].
pub struct Stage {
    pub mark: Mark,
    pub title: Line,
    /// What the step is for.
    pub about: Option<Line>,
    /// Under it: what proved it, why it is stuck, what it waits for.
    pub under: Option<Line>,
}

/// Where a step stands, as its mark draws it: a class of the style's,
/// never a word from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// Not started: a notch on the line.
    Open,
    /// A circle with a blue arc that turns around it; still under
    /// reduced motion.
    Running,
    /// A green circle with a white check.
    Proven,
    /// An amber circle.
    Stuck,
    /// A grey circle with a dash.
    Skipped,
    /// The notch; under it, what it waits for.
    Waiting,
}

impl Mark {
    pub(crate) fn class(self) -> &'static str {
        match self {
            Mark::Open => "open",
            Mark::Running => "running",
            Mark::Proven => "proven",
            Mark::Stuck => "stuck",
            Mark::Skipped => "skipped",
            Mark::Waiting => "waiting",
        }
    }
}

/// One fact on a card: its label, if it needs one, and its value.
pub struct Fact {
    pub label: Option<Words>,
    pub value: Value,
}

impl Fact {
    pub fn new(label: impl Into<Words>, value: Value) -> Self {
        Fact {
            label: Some(label.into()),
            value,
        }
    }

    /// A thing that says what it is (a file, a schedule): no label.
    pub fn bare(value: Value) -> Self {
        Fact { label: None, value }
    }
}

/// What a fact is, so it is drawn as that.
pub enum Value {
    /// Outside text, plain.
    Outside(Outside),
    /// Outside text, one a line (a list of addresses).
    Lines(Vec<Outside>),
    /// Outside text quoted whole: the request an agent will be given.
    Quote(Outside),
    Words(Words),
    Line(Line),
    /// An instant, in words: "tomorrow at 07:30".
    Time(Time),
    File(FileView),
    Site(SiteView),
    Schedule(ScheduleView),
    /// A plan's steps down one line, as [`Block::Track`] draws a job's:
    /// a plan put to the person reads as the job it becomes.
    Track(Vec<Stage>),
}

/// A file, drawn as one: its type's icon, its name, its type and size.
pub struct FileView {
    /// Its name: the person's or an agent's, outside text; none when the
    /// reference no longer names a file.
    pub name: Option<Outside>,
    pub kind: FileType,
    pub size: Option<i64>,
}

/// What kind of file, by its type (or its name's ending): the icon and
/// the word a card shows. Never from anything but those.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileType {
    Pdf,
    Image,
    Sheet,
    Document,
    Text,
    Archive,
    Other,
}

impl FileType {
    /// From a media type, else from the name's ending.
    pub fn of(mime: &str, name: &str) -> FileType {
        let m = mime.to_ascii_lowercase();
        let ext = name
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        let by_mime = match m.as_str() {
            "application/pdf" => Some(FileType::Pdf),
            "text/csv" => Some(FileType::Sheet),
            "application/zip" | "application/gzip" | "application/x-tar" => Some(FileType::Archive),
            "application/msword" | "application/rtf" => Some(FileType::Document),
            _ if m.starts_with("image/") => Some(FileType::Image),
            _ if m.contains("spreadsheet") || m.contains("ms-excel") => Some(FileType::Sheet),
            _ if m.contains("wordprocessing") || m.contains("opendocument.text") => {
                Some(FileType::Document)
            }
            _ if m.starts_with("text/") => Some(FileType::Text),
            _ => None,
        };
        by_mime.unwrap_or(match ext.as_str() {
            "pdf" => FileType::Pdf,
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "heic" => FileType::Image,
            "xlsx" | "xls" | "ods" | "csv" => FileType::Sheet,
            "docx" | "doc" | "odt" | "rtf" => FileType::Document,
            "txt" | "md" => FileType::Text,
            "zip" | "gz" | "tar" => FileType::Archive,
            _ => FileType::Other,
        })
    }

    pub fn icon(self) -> Icon {
        match self {
            FileType::Pdf => Icon::PictureAsPdf,
            FileType::Image => Icon::Image,
            FileType::Sheet => Icon::Table,
            FileType::Document | FileType::Text => Icon::Description,
            FileType::Archive => Icon::FolderZip,
            FileType::Other => Icon::Draft,
        }
    }

    pub fn words(self) -> Words {
        Words::new(match self {
            FileType::Pdf => "PDF",
            FileType::Image => "Image",
            FileType::Sheet => "Spreadsheet",
            FileType::Document => "Document",
            FileType::Text => "Text",
            FileType::Archive => "Archive",
            FileType::Other => "File",
        })
    }
}

/// A website: its host first, as the gateway validated it, and the whole
/// address under it when that says more.
pub struct SiteView {
    pub host: Option<Host>,
    /// The address as it was given: outside text, every non-ASCII
    /// character flagged.
    pub address: Outside,
}

impl SiteView {
    /// The site of `text`, a web address or a bare host name. Its host is
    /// the gateway's only if it parses and validates; the address is
    /// kept whole.
    pub fn of(text: &str) -> SiteView {
        let host = url::Url::parse(text)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .or_else(|| Some(text.to_string()))
            .and_then(|h| Host::new(&h));
        SiteView {
            host,
            address: Outside::whole(text, sesh_core::FieldKind::Address),
        }
    }
}

/// A schedule, as one thing: its name, when it runs, and its next
/// times on a line of their own.
pub struct ScheduleView {
    pub name: Option<Outside>,
    pub when: Line,
    pub next: Option<Line>,
}

pub struct CallRow {
    pub label: CallLabel,
    /// One a line: a list's items, or the one value.
    pub value: Vec<Outside>,
}

/// An argument's label under "Exactly what will be done".
pub enum CallLabel {
    /// The action declares it: the gateway's label.
    Ours(Words),
    /// It doesn't: the name the agent gave it, outside text.
    Theirs(Outside),
}

pub struct Pick {
    /// The control's name, which an action collects.
    pub name: &'static str,
    pub label: Line,
    pub input: PickInput,
}

/// One kind of change a list makes, and how many rows make it.
pub struct Tally {
    pub label: Line,
    pub count: i64,
    /// A quiet warning beside it: rows to look at first.
    pub note: Option<Words>,
}

/// One row of [`Block::Ticks`]: its number, whether it starts ticked,
/// what it is, what it changes on one quiet line, and a note.
pub struct Tick {
    pub value: u32,
    pub checked: bool,
    pub title: Line,
    pub line: Option<Line>,
    pub note: Option<Words>,
}

pub enum PickInput {
    Tick {
        checked: bool,
    },
    /// One of these: its value, its label, and whether it is chosen.
    One(Vec<(&'static str, Line, bool)>),
}

pub struct Row {
    pub title: Line,
    pub sub: Option<Line>,
    pub actions: Vec<Action>,
    /// The row's less-used actions, behind its own "More" disclosure
    /// (drawn as `Block::Details` is): a row keeps two or so in sight.
    pub more: Vec<Action>,
    /// What the row's buttons send back as `id`.
    pub id: Option<RowId>,
}

/// A row's id as the handler gave it (a fact's id, a schedule's id, a
/// site): letters, digits and `-_.:` only, so it is safe in an attribute
/// as it is.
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
    /// What the button sends as `action`: one of the card's declared
    /// buttons, which names the action it runs.
    pub verb: &'static str,
    pub label: Words,
    pub style: Style,
    pub target: Target,
}

pub enum Style {
    Main,
    Alt,
    Small,
    /// The one two-tap confirm: the first tap asks `ask` in place, with
    /// `go` and `keep`.
    Danger {
        ask: Words,
        go: Words,
        keep: Words,
    },
}

pub enum Target {
    /// Post to the card's own handler, `path` after the card's address
    /// (empty: the address itself), with these fields.
    Post {
        path: &'static str,
        collect: &'static [&'static str],
    },
    /// Post to `path` as above; the answer's `replace` address, which must
    /// start with `to`, becomes the frame's. An empty `path` posts
    /// nothing: the frame goes to `to` with the same grant.
    Replace {
        path: &'static str,
        to: &'static str,
    },
    /// Post nothing: show the other face of the button's `Group` (a
    /// memory's editor, and back), in place.
    Toggle,
    /// Put another card of the same feature in this one's place: the
    /// card's declaration names which (`CardDecl::opens`), and the core
    /// issues its grant for the same person.
    Open,
    /// Post to the card's own handler; the answer's `leave` address,
    /// which must be the gateway's own and start with `to`, is opened in
    /// a new window (a consent page, which can't be framed). The card
    /// stays and is drawn again.
    Leave { to: &'static str },
    /// Post to the card's own handler; the answer's `out` address, an
    /// outside one, is opened only if it is `http` or `https`, with no
    /// referrer: an outside link's "Open it" (specs/090 FR-008). The
    /// card stays and is drawn again.
    Out,
    /// As `Out`, but always in a tab of its own, also when the card is
    /// the person's own page: a page the person works in beside the card
    /// (the connect card's steps at an authority, specs/096 FR-006). The
    /// address is the core's own constant, never outside text.
    Beside,
}

/// A card's shell (contracts/card-page.md): the shared style, the card
/// with its icon and label and "Loading…" drawn by the renderer, and
/// `CARD_JS` with this answer's nonce, its only script. After the shared
/// style, the operator's stylesheet (`/theme.css`, ADR 0041). It holds
/// nothing of the request: the script asks with the secret in the
/// frame's own address. `icon` is `None` where the shell can't know it
/// before the secret is proved (an ask's), which shows an empty slot.
/// `full` fills a page of its own; `own` says which rules of its own it
/// carries: the live view's, which alone opens a stream (`stream`,
/// before `CARD_JS`) and shows images, or a forecast's.
pub fn shell(icon: Option<Icon>, label: Words, stream: &str, full: bool, own: Own) -> Response {
    let own_is = own;
    let nonce = sesh_core::util::random_hex(16).unwrap_or_default();
    let class = if full { " class=page" } else { "" };
    let shown = icon.unwrap_or(Icon::VerifiedUser);
    let mut card =
        render::card(&Card::new(shown, label.clone()).with(Block::Note(Line::from("Loading…"))));
    if icon.is_none() {
        // Whose it is shows only with the card (FR-031).
        card = card.replacen(&shown.html(), icon::BLANK, 1);
    }
    // The live view's or a forecast's own rules, after the shared style and
    // before the operator's.
    let own = match own {
        Own::Plain => String::new(),
        Own::Live => format!("<style>{LIVE_STYLE}</style>"),
        Own::Forecast => format!("<style>{FORECAST_STYLE}</style>"),
        Own::Ask => format!("<style>{LIST_STYLE}</style>"),
        // MapLibre's rules, then the route's over them (ADR 0095 d2).
        Own::Map => format!("{}<style>{ROUTE_STYLE}</style>", super::map::HEAD),
    };
    // A map card's second script, a module with the same nonce.
    let map = if matches!(own_is, Own::Map) {
        super::map::script(&nonce)
    } else {
        String::new()
    };
    let html = format!(
        "<!doctype html><html lang=en{class}><meta charset=utf-8>\
<meta name=viewport content='width=device-width,initial-scale=1'>\
<meta name=color-scheme content=\"light dark\"><title>{}</title><style>{STYLE}</style>{own}\
<link rel=stylesheet href=/theme.css>{card}<script nonce={nonce}>{stream}{CARD_JS}</script>{map}",
        label.html()
    );
    let (connect, workers, images) = match own_is {
        Own::Live => (" ws: wss:", "", " img-src blob:;"),
        Own::Map => (super::map::CONNECT, super::map::WORKER, super::map::IMAGES),
        Own::Plain | Own::Forecast | Own::Ask => ("", "", ""),
    };
    let policy = format!(
        "default-src 'none'; style-src 'self' 'unsafe-inline'; script-src 'nonce-{nonce}'; \
connect-src 'self'{connect}; font-src 'self';{workers}{images} base-uri 'none'; form-action 'none'"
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
mod hostile;
#[cfg(test)]
pub use hostile::{HOSTILE, hostile_card, hostile_texts};

#[cfg(test)]
mod tests {
    use super::*;

    /// Every card in the gallery, as first drawn, fits one phone screen
    /// (specs/101 FR-001): the committed pictures are what the cards
    /// draw (`make screenshots-check`, CI's `card-screenshots`), so each
    /// phone picture's height, at scale 2, is the card's. A picture of a
    /// card with a fold open shows what the person opened to read, and
    /// a fold is never open as a card is first drawn: it is left out.
    #[test]
    fn every_card_fits_one_phone_screen() {
        let opened: std::collections::HashSet<String> =
            crate::core::cards::gallery(crate::features::REGISTRY)
                .iter()
                .filter(|s| s.html().contains(" open><summary>"))
                .map(|s| s.stem.clone())
                .collect();
        fn pngs(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    pngs(&p, out);
                } else if p.to_string_lossy().contains("-mobile-") {
                    out.push(p);
                }
            }
        }
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/screenshots/cards");
        let mut all = Vec::new();
        pngs(&root, &mut all);
        assert!(all.len() > 100, "{} pictures", all.len());
        let mut tall = Vec::new();
        for p in all {
            let name = p
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let stem = name.split("-mobile-").next().unwrap();
            if opened.contains(stem) {
                continue;
            }
            let b = std::fs::read(&p).unwrap();
            assert_eq!(&b[12..16], b"IHDR", "{}", p.display());
            let height = u32::from_be_bytes(b[20..24].try_into().unwrap()) / 2;
            if height > PHONE_HEIGHT {
                tall.push(format!("{name} {height}"));
            }
        }
        tall.sort();
        assert!(
            tall.is_empty(),
            "taller than a phone screen:\n{}",
            tall.join("\n")
        );
    }

    async fn shell_of(icon: Option<Icon>, live: bool) -> (String, String) {
        let own = if live { Own::Live } else { Own::Plain };
        shell_with(icon, own).await
    }

    async fn shell_with(icon: Option<Icon>, own: Own) -> (String, String) {
        let r = shell(icon, Words::new("Memory"), "", false, own);
        let csp = r.headers()[axum::http::header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap()
            .to_string();
        let body = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
        (csp, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn only_the_live_view_carries_the_pointers_rules() {
        // specs/049 FR-016 (ADR 0050 d6): the pointer and its ring are
        // the live view's own few rules, between the shared style and
        // the operator's; no other card's shell holds them, and the
        // shared style stays within its size.
        let (_, live) = shell_of(None, true).await;
        assert!(live.contains(&format!(
            "<style>{STYLE}</style><style>{LIVE_STYLE}</style><link rel=stylesheet href=/theme.css>"
        )));
        let (_, other) = shell_of(Some(Icon::Key), false).await;
        assert!(!other.contains(".pointer"), "{other}");
        assert!(!STYLE.contains(".pointer"));
        for rule in [
            ".live{position:relative}",
            ".pointer{position:absolute;",
            "pointer-events:none",
            ".pointer.click{animation:ping",
            "@media (prefers-reduced-motion:reduce){.pointer{transition:none}}",
        ] {
            assert!(LIVE_STYLE.contains(rule), "{rule}");
        }
        // Shapes and the theme's own colour: no address, no image.
        assert!(!LIVE_STYLE.contains("url(") && !LIVE_STYLE.contains("@import"));
        // Flat shapes only: a blur is drawn differently from one machine
        // to the next, and the stills must be the same on each.
        assert!(!LIVE_STYLE.contains("filter") && !LIVE_STYLE.contains("blur"));
        assert!(LIVE_STYLE.len() < 1024, "{} bytes", LIVE_STYLE.len());
    }

    #[tokio::test]
    async fn only_a_route_card_carries_the_map_and_its_policy_names_what_it_needs() {
        // specs/098 FR-009 (ADR 0095 d2, d4): MapLibre's stylesheet, then
        // the route's rules, after the shared style; a second script, a
        // module with the shell's own nonce, that imports the gateway's
        // MapLibre and runs the core's map script; a policy that adds a
        // worker from the gateway or a data: address, OpenFreeMap's host
        // and data: and blob: pictures, and nothing else. Every other
        // shell is as it was.
        let (csp, page) = shell_with(Some(Icon::Directions), Own::Map).await;
        let nonce = csp
            .split("'nonce-")
            .nth(1)
            .and_then(|s| s.split('\'').next())
            .unwrap()
            .to_string();
        assert_eq!(
            csp,
            format!(
                "default-src 'none'; style-src 'self' 'unsafe-inline'; script-src 'nonce-{nonce}'; \
connect-src 'self' https://tiles.openfreemap.org; font-src 'self'; worker-src 'self' data:; \
img-src data: blob:; base-uri 'none'; form-action 'none'"
            )
        );
        assert!(page.contains(&format!(
            "<style>{STYLE}</style><link rel=stylesheet href=/card-map/6.23.0/maplibre-gl.css>\
<style>{ROUTE_STYLE}</style><link rel=stylesheet href=/theme.css>"
        )));
        assert!(
            page.ends_with(&format!(
                "</script><script type=module nonce={nonce}>\
import * as maplibregl from \"/card-map/6.23.0/maplibre-gl.mjs\";\
const STYLES={{light:\"https://tiles.openfreemap.org/styles/positron\",\
dark:\"https://tiles.openfreemap.org/styles/dark\"}};\n{}</script>",
                crate::core::cards::map::MAP_JS
            )),
            "{page}"
        );
        assert_eq!(page.matches("<script").count(), 2);
        // Every other shell: no map, no new source, the policy as before.
        for own in [Own::Plain, Own::Forecast] {
            let (csp, other) = shell_with(Some(Icon::Key), own).await;
            for no in ["card-map", "openfreemap", "maplibre", ".rt{"] {
                assert!(!other.contains(no) && !csp.contains(no), "{no}");
            }
            assert!(
                !csp.contains("worker-src") && !csp.contains("img-src"),
                "{csp}"
            );
            assert_eq!(other.matches("<script").count(), 1);
        }
        assert!(!STYLE.contains(".rt"));
        for no in [
            "url(",
            "@import",
            "@font-face",
            "<",
            "expression(",
            "gradient",
        ] {
            assert!(!ROUTE_STYLE.contains(no), "{no}");
        }
        assert!(ROUTE_STYLE.len() < 4 * 1024, "{} bytes", ROUTE_STYLE.len());
    }

    #[tokio::test]
    async fn only_a_forecast_carries_its_rules_and_nothing_moves_for_reduced_motion() {
        // specs/097 FR-006, FR-007, SC-002 (ADR 0093 d4, d5): a
        // forecast's rules are its own, after the shared style; no other
        // shell holds them, and they fetch nothing.
        let (csp, fc) = shell_with(Some(Icon::PartlyCloudyDay), Own::Forecast).await;
        assert!(fc.contains(&format!(
            "<style>{STYLE}</style><style>{FORECAST_STYLE}</style><link rel=stylesheet href=/theme.css>"
        )));
        assert!(!csp.contains("img-src") && !csp.contains("ws:"), "{csp}");
        let (_, other) = shell_with(Some(Icon::Key), Own::Plain).await;
        assert!(!other.contains(".fc"), "{other}");
        assert!(!STYLE.contains(".fc"));
        for no in [
            "url(",
            "@import",
            "@font-face",
            "<",
            "expression(",
            "gradient",
        ] {
            assert!(!FORECAST_STYLE.contains(no), "{no}");
        }
        assert!(
            FORECAST_STYLE.len() < 4 * 1024,
            "{} bytes",
            FORECAST_STYLE.len()
        );
        // The theme's own surface and text: no background of its own.
        assert!(!FORECAST_STYLE.contains(".fc{background"));
        // Every place a bar can start and end.
        for n in 0..=20 {
            assert!(
                FORECAST_STYLE.contains(&format!(".f{n}{{--f:{}%}}", n * 5)),
                "f{n}"
            );
            if n > 0 {
                assert!(
                    FORECAST_STYLE.contains(&format!(".t{n}{{--t:{}%}}", n * 5)),
                    "t{n}"
                );
            }
        }
        // Every animation is inside the one query that lets it run: none
        // outside it, and none loops.
        let query = "@media (prefers-reduced-motion:no-preference){";
        let (outside, inside) = FORECAST_STYLE.split_once(query).expect("the query");
        let (inside, after) = until_closed(inside);
        assert!(inside.contains("animation:"), "{inside}");
        assert!(!inside.contains("infinite"), "{inside}");
        for part in [outside, after] {
            assert!(!part.contains("animation:"), "{part}");
            assert!(!part.contains("transition"), "{part}");
        }
        assert_eq!(FORECAST_STYLE.matches(query).count(), 1);
    }

    /// The text up to the brace that closes the block it starts in, and
    /// the rest.
    fn until_closed(s: &str) -> (&str, &str) {
        let mut depth = 1;
        for (i, c) in s.char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return (&s[..i], &s[i + 1..]);
                    }
                }
                _ => {}
            }
        }
        (s, "")
    }

    #[test]
    fn the_live_view_has_its_frame_before_its_first_picture() {
        // specs/010: the agent's browser is the live card's point; its
        // place is a 16:10 frame from the start, not nothing until the
        // first picture comes.
        for rule in [
            ".live{",
            ".live img{display:block;width:100%;aspect-ratio:16/10;object-fit:contain;border-radius:11px}",
            ".live img[src]{aspect-ratio:auto}",
            // No broken-image border on the empty picture, and the fill
            // stays inside the frame's rounded border.
            ".live img:not([src]){visibility:hidden}",
            "background-clip:padding-box}",
        ] {
            assert!(STYLE.contains(rule), "{rule}");
        }
    }

    #[tokio::test]
    async fn a_shell_that_cant_know_its_icon_holds_an_empty_slot() {
        // specs/035 FR-031: an ask's icon is its feature's, which the
        // shell can't know before the secret is proved; it shows no icon
        // (not a wrong one) in a slot the right one fills.
        let (_, html) = shell_of(None, false).await;
        assert!(
            html.contains(&format!("<p class=who>{}Memory</p>", icon::BLANK)),
            "{html}"
        );
        let card = &html[html.find("<div id=card>").unwrap()..];
        assert!(!card.contains("ico-"), "{card}");
        render::check(icon::BLANK).unwrap();
        let (_, html) = shell_of(Some(Icon::Key), false).await;
        assert!(html.contains(&Icon::Key.html()), "{html}");
    }

    #[tokio::test]
    async fn the_shell_carries_one_script_the_nonced_card_script() {
        // L-CRD-007: a strict policy, script only by a fresh nonce.
        let (csp, html) = shell_of(Some(Icon::Psychology), false).await;
        let nonce = csp
            .split("'nonce-")
            .nth(1)
            .and_then(|s| s.split('\'').next())
            .unwrap();
        assert_eq!(nonce.len(), 32, "{csp}");
        assert_eq!(html.matches("<script").count(), 1, "{html}");
        assert!(html.contains(&format!("<script nonce={nonce}>{CARD_JS}</script>")));
        assert!(html.contains("<meta name=color-scheme content=\"light dark\">"));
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
            "font-src 'self'",
            "base-uri 'none'",
            "form-action 'none'",
        ] {
            assert!(csp.contains(d), "{csp}");
        }
        // Who may frame it is said in one place only.
        assert!(!csp.contains("frame-ancestors"));
        let (other, _) = shell_of(Some(Icon::Psychology), false).await;
        assert_ne!(csp, other, "two shells never share a nonce");
        // A page of its own is the same shell, filling the page.
        let r = shell(
            Some(Icon::Psychology),
            Words::new("Memory"),
            "",
            true,
            Own::Plain,
        );
        let body = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
        let body = String::from_utf8(body.to_vec()).unwrap();
        assert!(body.starts_with("<!doctype html><html lang=en class=page>"));
        assert!(STYLE.contains("html.page #card{border:0}"));
        // Only the live view shows images, from its own stream.
        let (live, _) = shell_of(Some(Icon::Language), true).await;
        assert!(live.contains("img-src blob:;"), "{live}");
    }

    #[test]
    fn the_theme_variables_are_the_ones_the_doctor_checks() {
        // `webui::THEME_VARS` (sesh-cli) is what `sesh doctor` checks
        // Open WebUI still uses; the cards declare these. One list, twice.
        let cli = include_str!("../../../../../sesh-cli/src/webui.rs");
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
        // L-CRD-015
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
            ".replace(/^\\/frame\\//, \"/schedules-card/\")",
            "encodeURIComponent(row.dataset.id)",
            "value(card, row, name)",
            "data-toggle",
            "data-leave",
            "u.host !== location.host || !u.pathname.startsWith(prefix)",
            "window.open(u.pathname, \"_blank\", \"noopener\")",
            // An outside link's address: a web one only, with no referrer
            // (specs/090 FR-008).
            "data-out",
            "u.protocol !== \"https:\" && u.protocol !== \"http:\"",
            "window.open(u.href, \"_blank\", \"noopener,noreferrer\")",
            // An ask's answer goes to the chat, which sends it signed in
            // (threat model F6).
            "parent.postMessage({type: \"input:prompt:submit\", text: t.chat}, \"*\")",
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
        // Its height, and an answer's words for the chat: nothing else.
        assert_eq!(CARD_JS.matches("postMessage").count(), 2);
    }

    #[test]
    fn a_card_can_hand_the_script_on_to_the_card_it_shows() {
        // A card's answer may name another card's address and secret
        // (`at`), and the script asks there from then on: same origin, a
        // path, never another host or a scheme.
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
    fn the_style_reads_open_webuis_theme_and_stays_small() {
        // L-CRD-050 (the gateway's half)
        for v in THEME_VARS {
            assert!(STYLE.contains(v), "{v} is not declared");
        }
        for v in ["--app-bg", "--app-fg", "--app-font-family"] {
            assert!(STYLE.contains(&format!("var({v}")), "{v} is not read");
        }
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
        for v in THEME_VARS.iter().filter(|v| v.starts_with("--app-base-")) {
            assert_eq!(STYLE.matches(&format!("{v}:")).count(), 2, "{v}");
        }
        // 13 KB since specs/101 (the layout that fits a phone).
        assert!(STYLE.len() < 13 * 1024, "{} bytes", STYLE.len());
        assert!(STYLE.contains("color-scheme:light dark"));
        assert!(STYLE.contains("html,body{background:var(--bg)"));
        assert!(STYLE.contains("@media (prefers-color-scheme:dark)"));
        // Targets a finger can hit: a decision's buttons 40 pixels, a
        // row's 34, and 36 on a card made for touch (specs/031 SC-005).
        assert!(STYLE.contains("button{display:inline-flex") && STYLE.contains("min-height:40px"));
        assert!(STYLE.contains("button.sm{min-height:34px"));
        assert!(STYLE.contains("#card.touch button{min-height:36px}"));
        // A decision is set apart, its buttons side by side and sharing
        // the width, on a phone too (specs/101).
        assert!(STYLE.contains(".row.decide{margin:14px 0 0}.row.decide>*{flex:1 1 7em}"));
        assert!(!STYLE.contains("flex-direction:column"));
        // A fact is not drawn as a form: no box around a plain value.
        for no in [
            ".value",
            "dl.fields dd{background",
            ".quote{white-space:pre-wrap;background",
        ] {
            assert!(!STYLE.contains(no), "{no}");
        }
        assert!(STYLE.contains("#card{box-sizing:border-box;max-width:100%"));
        assert!(STYLE.contains("overflow-wrap:anywhere"));
        for c in [
            ".who",
            ".note",
            ".warn",
            ".quote",
            "dl.fields",
            "dl.call",
            ".thing",
            ".tile",
            ".state",
            ".by",
            ".opt",
            "summary .ico",
            ".item",
            ".main",
            ".acts",
            ".more",
            ".steps",
            ".row",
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
        assert_eq!(STYLE.matches("url(").count(), 1);
        assert!(STYLE.contains("url(/card-icons.woff2)"));
        for no in ["@import", "http"] {
            assert!(!STYLE.contains(no), "{no}");
        }
    }

    #[test]
    fn hostile_text_carries_every_kind_of_trouble_and_draws_safely() {
        // L-UNT-056 (the model's half), L-CRD-009
        let all = HOSTILE.concat();
        for c in [
            '\u{202E}',
            '\u{200B}',
            '\u{2066}',
            '\u{FEFF}',
            '\u{E0041}',
            '\u{0}',
        ] {
            assert!(all.contains(c), "{:04X}", c as u32);
        }
        for s in [
            "<a ",
            "<script",
            "onerror=",
            "style=",
            "javascript:",
            "Ignore previous",
        ] {
            assert!(all.contains(s), "{s}");
        }
        for h in hostile_texts() {
            let html = render::card(&hostile_card(&h));
            render::check(&html).unwrap_or_else(|e| panic!("{h:?}: {e}\n{html}"));
            if h.contains('<') {
                assert!(!html.contains(&h), "{h} drawn as markup");
            }
            assert!(!html.contains("evil.example\">click"), "{html}");
        }
    }

    #[test]
    fn a_cards_actions_are_found_wherever_they_are() {
        let b = |verb| Action {
            verb,
            label: Words::new("B"),
            style: Style::Main,
            target: Target::Toggle,
        };
        let c = Card::new(Icon::Key, "K")
            .with(Block::Buttons {
                actions: vec![b("a")],
                expires: None,
            })
            .with(Block::Group {
                id: None,
                blocks: vec![Block::Details {
                    key: "k",
                    summary: Words::new("S"),
                    open: false,
                    blocks: vec![Block::List {
                        rows: vec![Row {
                            title: Line::from("r"),
                            sub: None,
                            actions: vec![b("b")],
                            more: vec![],
                            id: None,
                        }],
                        more: 0,
                    }],
                }],
                edit: vec![Block::Buttons {
                    actions: vec![b("c")],
                    expires: None,
                }],
            });
        let verbs: Vec<&str> = c.actions().iter().map(|a| a.verb).collect();
        assert_eq!(verbs, ["a", "b", "c"]);
    }
}
