//! Sessions (specs/037 contract §7; ADR 0043 d12, d13; ADR 0014): what a
//! feature opens for an agent that outlives a call and carries its own
//! surface, the live view. The core names no feature: what runs in a
//! session's container is the feature's, and how it is driven is the
//! feature's seam.
//!
//! - A feature declares one ([`Session`]): where the agent's container is
//!   (`{agent}` is the agent's id), and its [`Screen`]: the frames the live
//!   view shows, the marks it draws beside them (where the pointer is,
//!   where the session is) and the person's input while they are in
//!   control (specs/049, ADR 0050).
//! - A handler reaches it through `cx.session()` ([`SessionHandle`]): the
//!   container's address for the calling agent, the egress port's address
//!   as the container reaches it, the hosts that port refused for the
//!   agent (`core/egress.rs`), [`SessionHandle::wait`] before it drives
//!   the session, and [`SessionHandle::opened`], the informing effect that
//!   puts the live view on the run (`Effect::OpenSession`).
//! - The live view is the core's own card (`/c/core/live/<grant>`), the
//!   one card with a script of its own (its stream, before the card
//!   script), opened by a grant bound to the person, the agent and the
//!   feature, expiring `Settings::live_secs` after its last use but never
//!   [`LIVE_MAX_SECS`] after it was issued. Its larger window
//!   (`…/control`, never framed) is where the person takes over, by a
//!   control grant of its own that the card's "Open" issues, good for one
//!   window (ADR 0077); both reach `…/ws`, which wants the grant's secret
//!   first and takes control from the grant, never from the window.
//! - Each use of a session by one run is a record with an end
//!   (specs/126, ADR 0119; `life`, the one module that reads and writes
//!   `sessions`): started where a run takes the session
//!   ([`SessionHandle::wait`]), named by everything a live view shows
//!   (the effect, the delivery's key, the grant, the socket), and ended
//!   by one function, [`Kernel::session_end`], when its run is over,
//!   other work takes the session, the person stops it, its screen has
//!   nothing open, or the gateway starts again. At its end the core asks
//!   the screen for the session as it is ([`Screen::last`]) and keeps
//!   its last picture (on the gateway's volume), its site and the
//!   address to start it again from. The card is drawn from the record:
//!   live with "Stop", or ended with the kept picture and "Start
//!   again", which makes it the person's own until they stop it, nobody
//!   watches it, or the agent takes the session again.
//! - A session is one run's at a time (specs/117 FR-015, ADR 0111): an
//!   agent may have several runs in progress, and the run that last
//!   used its session keeps it while that run is in progress. Another
//!   run's call waits (up to `Settings::session_wait`), woken when a
//!   run of the agent ends, and then fails in the core's words. Nothing
//!   has to release it: whether the holder is still in progress is read
//!   from the stored runs.
//! - While the person is in control, the agent's calls wait (up to
//!   `Settings::session_wait`) and then fail in the core's words; the
//!   person's input is taken only from the larger window and only while
//!   its grant is in control; control returns when they give it back,
//!   their window closes, or `Settings::takeover_max` passes. The agent is
//!   then told, in its next result, that its owner took over and gave it
//!   back (a notice), never what they did.
//! - The person's input is a fixed set ([`Input`]): pointer, wheel, text,
//!   keys with modifiers, editing commands, and where to go. A feature
//!   may refuse one in its own words, which only the window that sent it
//!   is told.
//! - Everything in the live view is audited: watching, taking over,
//!   giving back, and the person's input as counts by kind, never what
//!   they typed, where they pointed or where they went.

use super::agents::auth::{LoginLimiter, failed_row};
use super::audit::{Entry, Outcome as Logged, Who};
use super::cards::model::icon::Icon;
use super::cards::model::words::{Host, Line, Outside, Slot, Time, TimeStyle, Words};
use super::cards::model::{Action, Block, Card, Style, Target};
use super::cards::{CORE, CardLink, LIVE, OPENED_ENOUGH, Opened};
use super::cx::{AgentId, Cx, Effect, Owner, Refusal, RunId, SessionRef};
use super::declare::Feature;
pub use super::egress::Until;
use super::kernel::{Kernel, Refused};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{Notify, broadcast};

pub mod life;
use life::{Kept, Left, Why};

/// A session a feature opens for an agent.
pub struct Session {
    /// Where the agent's container is: `host:port`, `{agent}` replaced by
    /// the agent's id. The operator's (or a test's) address for the
    /// feature (`Settings::sessions`) wins.
    pub at: &'static str,
    /// The live view's icon and label, and what it shows: "Robin's
    /// browser".
    pub icon: Icon,
    pub label: Words,
    pub noun: Words,
    /// Its screen.
    pub screen: &'static dyn Screen,
}

/// A session's screen, as the live view uses it: the feature's seam.
pub trait Screen: Sync {
    /// The session at `at`, if one is open: its latest picture, and its
    /// pictures from now on (started for this viewer).
    fn watch<'a>(&'a self, at: &'a str) -> BoxFuture<'a, Option<Watching>>;
    /// A viewer of the session at `at` left.
    fn unwatch<'a>(&'a self, at: &'a str) -> BoxFuture<'a, ()>;
    /// The person's input to the session at `at`, while they are in
    /// control. Refused: in the feature's words, for the person.
    fn input<'a>(&'a self, at: &'a str, input: Input) -> BoxFuture<'a, Result<(), Words>>;
    /// A connection the session's container opens beside its page's own
    /// requests (a WebSocket, which reaches the egress port as SOCKS5):
    /// whether it may go to `host`, once the feature has decided (it may
    /// hold it until the person says; ADR 0070 d1), and until when: the
    /// port closes it when the window it opened under closes (specs/079
    /// FR-004). A session that holds none says no.
    fn send<'a>(&'a self, _at: &'a str, _host: &'a str) -> BoxFuture<'a, Option<Until>> {
        Box::pin(async { None })
    }
    /// The person handed the session at `at` back (their button, their
    /// window closing, or the takeover's time): told before the agent's
    /// calls go on, so what their input allowed ends first (specs/074
    /// FR-006).
    fn handed_back<'a>(&'a self, _at: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async {})
    }
    /// The session at `at` as it is now, taken now (never an earlier
    /// picture): asked once as a session ends (specs/126, ADR 0119 d4).
    /// None if nothing is open there, or the feature keeps nothing.
    fn last<'a>(&'a self, _at: &'a str) -> BoxFuture<'a, Option<Last>> {
        Box::pin(async { None })
    }
    /// The session at `at` is put away, because the person stopped it:
    /// what it showed is no longer open, and what it was allowed to
    /// send ends.
    fn close<'a>(&'a self, _at: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async {})
    }
    /// The person asks for `address` again in the session at `at` (the
    /// address a session of theirs ended on). Checked as an address the
    /// person typed; refused in the feature's words, for the person.
    fn again<'a>(&'a self, _at: &'a str, _address: &'a str) -> BoxFuture<'a, Result<(), Words>> {
        Box::pin(async { Ok(()) })
    }
}

/// A session as it is at its end: outside content, both.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Last {
    /// A JPEG of it, if it has a picture.
    pub picture: Option<Vec<u8>>,
    /// Where it is, if it has an address.
    pub place: Option<String>,
}

/// The most of a last picture kept: a larger one is not kept at all.
pub const PICTURE_MAX: usize = 1024 * 1024;
/// How many last pictures are kept a person; the oldest go first.
pub const PICTURES_MAX: i64 = 200;
/// The core's folder for them on the gateway's volume.
const PICTURES: &str = "sessions";
/// How often the tender looks at the live sessions.
pub const TEND: Duration = Duration::from_secs(2);

/// What the core keeps of `last`: the picture only as bounded JPEG
/// bytes, the place only as a bounded web address, its host only as a
/// valid host name. Nothing of either is read further.
fn left_of(last: Option<Last>) -> (Left, Option<Vec<u8>>) {
    let Some(last) = last else {
        return (Left::default(), None);
    };
    let picture = last
        .picture
        .filter(|p| p.len() <= PICTURE_MAX && p.starts_with(&[0xff, 0xd8, 0xff]));
    let address = last.place.filter(|a| {
        a.len() <= ADDRESS_MAX
            && !a.chars().any(char::is_control)
            && (a.starts_with("https://") || a.starts_with("http://"))
    });
    let (site, address) = match address.as_deref().map(url::Url::parse) {
        Some(Ok(u)) => (
            u.host_str()
                .and_then(Host::new)
                .map(|h| h.as_str().to_string()),
            address,
        ),
        _ => (None, None),
    };
    (
        Left {
            site,
            address,
            picture: picture.is_some(),
        },
        picture,
    )
}

/// What a viewer gets: JPEG pictures, and the marks the live view draws
/// beside them.
pub struct Watching {
    pub first: Option<Vec<u8>>,
    pub frames: broadcast::Receiver<Arc<Vec<u8>>>,
    /// Where the session is now, if it has an address: outside text.
    pub place: Option<String>,
    pub marks: broadcast::Receiver<Mark>,
}

/// What the live view draws beside a session's pictures. Never part of
/// the session itself: nothing is drawn where the session could see it.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    /// The pointer went to a point (a fraction of the picture's width
    /// and height), the agent's or the person's, and whether it pressed
    /// there.
    Pointer { fx: f64, fy: f64, click: bool },
    /// The session is somewhere else: its address, outside text.
    Place(String),
}

/// The person's input, as the core passes it on: a point is a fraction of
/// the picture's width and height; text is cut; a button, a key and an
/// editing command are each one of a fixed set (any other is dropped).
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    /// The pointer moved.
    Move {
        fx: f64,
        fy: f64,
    },
    /// A button went down: `count` is 1 for a click, 2 for the second
    /// press of a double-click, 3 at most.
    Down {
        fx: f64,
        fy: f64,
        button: Button,
        count: u8,
        mods: Mods,
    },
    /// It came up.
    Up {
        fx: f64,
        fy: f64,
        button: Button,
        count: u8,
        mods: Mods,
    },
    Scroll {
        fx: f64,
        fy: f64,
        dx: f64,
        dy: f64,
    },
    Text(String),
    Key {
        key: Key,
        mods: Mods,
    },
    Edit(Edit),
    /// Where the session was before, after, and here again.
    Back,
    Forward,
    Reload,
    /// An address the person typed: cut, and nothing but text until the
    /// feature has checked it.
    Go(String),
}

/// A pointer's button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
}

/// The modifier keys held with a press or a key. `command` is the
/// person's command key (Ctrl, or the command key on a Mac): one
/// modifier, which the session takes as its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub alt: bool,
    pub command: bool,
}

/// The editing commands the live view passes on: a closed list, never
/// "any key with the command key".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    SelectAll,
    Copy,
    Cut,
    Undo,
    Redo,
}

impl Edit {
    pub const ALL: [Edit; 5] = [
        Edit::SelectAll,
        Edit::Copy,
        Edit::Cut,
        Edit::Undo,
        Edit::Redo,
    ];

    /// Its name in a window's message.
    pub fn name(self) -> &'static str {
        match self {
            Edit::SelectAll => "select_all",
            Edit::Copy => "copy",
            Edit::Cut => "cut",
            Edit::Undo => "undo",
            Edit::Redo => "redo",
        }
    }

    fn of(name: &str) -> Option<Edit> {
        Edit::ALL.into_iter().find(|e| e.name() == name)
    }
}

/// The special keys the live view passes on; a printable key arrives as
/// text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Enter,
    Backspace,
    Tab,
    Escape,
    Delete,
    ArrowLeft,
    ArrowUp,
    ArrowRight,
    ArrowDown,
    Home,
    End,
    PageUp,
    PageDown,
}

impl Key {
    pub const ALL: [Key; 13] = [
        Key::Enter,
        Key::Backspace,
        Key::Tab,
        Key::Escape,
        Key::Delete,
        Key::ArrowLeft,
        Key::ArrowUp,
        Key::ArrowRight,
        Key::ArrowDown,
        Key::Home,
        Key::End,
        Key::PageUp,
        Key::PageDown,
    ];

    /// Its name, as a browser's `KeyboardEvent.key` says it.
    pub fn name(self) -> &'static str {
        match self {
            Key::Enter => "Enter",
            Key::Backspace => "Backspace",
            Key::Tab => "Tab",
            Key::Escape => "Escape",
            Key::Delete => "Delete",
            Key::ArrowLeft => "ArrowLeft",
            Key::ArrowUp => "ArrowUp",
            Key::ArrowRight => "ArrowRight",
            Key::ArrowDown => "ArrowDown",
            Key::Home => "Home",
            Key::End => "End",
            Key::PageUp => "PageUp",
            Key::PageDown => "PageDown",
        }
    }

    fn of(name: &str) -> Option<Key> {
        Key::ALL.into_iter().find(|k| k.name() == name)
    }
}

/// The most of one input's text passed on.
pub const TEXT_MAX: usize = 1000;
/// The most of an address passed on, and of one shown.
pub const ADDRESS_MAX: usize = 2048;

/// Outside text on one line: no control characters, at most `max`
/// characters.
fn plain(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(max).collect()
}

/// One message from a live window as the core reads it: `None` for
/// anything it doesn't pass on.
pub fn input_of(v: &Value) -> Option<Input> {
    let at = |k: &str| v[k].as_f64().unwrap_or(0.0).clamp(0.0, 1.0);
    let by = |k: &str| v[k].as_f64().unwrap_or(0.0).clamp(-3000.0, 3000.0);
    let mods = || Mods {
        shift: v["shift"] == true,
        alt: v["alt"] == true,
        command: v["command"] == true,
    };
    let button = || match v["button"].as_str() {
        None | Some("left") => Some(Button::Left),
        Some("right") => Some(Button::Right),
        Some(_) => None,
    };
    let count = || v["count"].as_u64().unwrap_or(1).clamp(1, 3) as u8;
    match v["type"].as_str()? {
        "move" => Some(Input::Move {
            fx: at("fx"),
            fy: at("fy"),
        }),
        "down" => Some(Input::Down {
            fx: at("fx"),
            fy: at("fy"),
            button: button()?,
            count: count(),
            mods: mods(),
        }),
        "up" => Some(Input::Up {
            fx: at("fx"),
            fy: at("fy"),
            button: button()?,
            count: count(),
            mods: mods(),
        }),
        "scroll" => Some(Input::Scroll {
            fx: at("fx"),
            fy: at("fy"),
            dx: by("dx"),
            dy: by("dy"),
        }),
        "text" => {
            let t = plain(v["text"].as_str()?, TEXT_MAX);
            (!t.is_empty()).then_some(Input::Text(t))
        }
        "key" => Key::of(v["key"].as_str()?).map(|key| Input::Key { key, mods: mods() }),
        "edit" => Edit::of(v["edit"].as_str()?).map(Input::Edit),
        "back" => Some(Input::Back),
        "forward" => Some(Input::Forward),
        "reload" => Some(Input::Reload),
        "go" => {
            let a = plain(v["address"].as_str()?.trim(), ADDRESS_MAX);
            (!a.is_empty()).then_some(Input::Go(a))
        }
        _ => None,
    }
}

/// The words of a session's notice: its feature's own noun for it.
/// How long a live view's grant lasts at most, however often it is used:
/// from when it was issued (or `Settings::live_secs`, if that is longer).
pub const LIVE_MAX_SECS: i64 = 12 * 3600;

const IN_CONTROL: Words =
    Words::new("Your owner is in control of this session right now; try again later.");
const IN_USE: Words =
    Words::new("Another of your runs is using this session right now; try again later.");
const STOPPED: Words =
    Words::new("Your owner stopped this browser session; they can start it again from its card.");
const NOT_A_SESSION: Words = Words::new("This feature opens no session.");
const NOT_AN_AGENT: Words = Words::new("A session is an agent's.");
const NOT_STARTED: Words = Words::new("The session could not be started; nothing was done.");
/// What a card is told when its session can't be started again now.
const BUSY: &str = "Your agent's browser is in use right now.";
/// What a card is told of a button it doesn't have in this state.
const NO_BUTTON: &str = "This card has no such button.";

/// Who drives a session now.
#[derive(Clone, Debug, PartialEq)]
enum Control {
    /// The person, through the window opened by this grant, since then;
    /// `from` is the small view's grant that issued it.
    Person {
        grant: String,
        from: Option<String>,
        since: Instant,
    },
}

/// Whose a live session is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Holder {
    /// The run that started it, while that run is in progress.
    Run(RunId),
    /// The person, who started it again: no run holds it.
    Person,
}

/// The live session of one feature's container for one agent.
#[derive(Clone, Debug)]
pub(crate) struct Current {
    pub id: String,
    pub owner: Owner,
    pub holder: Holder,
    /// Which beginning of it this is: a session started again has the
    /// same id, and a window of its earlier time is none of this one's.
    began: u64,
    /// How many windows show it, and since when none does.
    watchers: usize,
    unwatched: Instant,
}

/// Each beginning of a live session, counted.
static BEGAN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// How long a window is given to take what it is sent: one that takes
/// nothing is no longer watching.
const SEND_WAIT: Duration = Duration::from_secs(20);

/// One at a time in a feature's container for an agent.
type Hold = Arc<tokio::sync::Mutex<()>>;

/// The live sessions, by feature and agent: who drives each, which
/// record is live there and whose it is. In memory (a restart ends
/// every session, and hands every one back).
pub struct Live {
    control: Mutex<HashMap<(String, String), Control>>,
    back: Notify,
    /// The live session there, if any (specs/126): a run's while that
    /// run is in progress, or the person's.
    current: Mutex<HashMap<(String, String), Current>>,
    /// The session the container is still as it was left by: the last
    /// to use it, until it is put away or used with no session.
    left: Mutex<HashMap<(String, String), String>>,
    /// One at a time there: a session's start, its end and its start
    /// again each take the hold.
    holds: Mutex<HashMap<(String, String), Hold>>,
    /// Each session's id as it ends, for its open windows.
    ended: broadcast::Sender<String>,
    /// The live view's refused hellos, counted by the minute (#256).
    refused: LoginLimiter,
}

impl Default for Live {
    fn default() -> Live {
        Live {
            control: Mutex::default(),
            back: Notify::default(),
            current: Mutex::default(),
            left: Mutex::default(),
            holds: Mutex::default(),
            ended: broadcast::channel(64).0,
            refused: LoginLimiter::new(u32::MAX, Duration::from_secs(60)),
        }
    }
}

/// What a live grant is about: its feature's session `id`.
fn about_of(feature: &str, id: &str) -> String {
    format!("{feature}/{id}")
}

/// What a window is told of a session that is over.
const OVER: &str = "This session has ended.";

/// What the audit log says of a hello the live view refused.
pub const HELLO_REFUSED: &str = "live view: expired or wrong secret";

/// What the window says when a takeover's row could not be written.
const TAKEOVER_UNAUDITED: &str = "The audit log is unavailable; you have not taken over.";

/// What the window says when a stop's row could not be written.
const STOP_UNAUDITED: &str = "The audit log is unavailable; nothing was stopped.";

/// What the count of a minute's other refused hellos names as its source.
const HELLOS: &str = "the live view";

impl Live {
    fn now(&self, f: &str, agent: &str) -> Option<Control> {
        self.control
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&(f.to_string(), agent.to_string()))
            .cloned()
    }

    fn take(&self, f: &str, agent: &str, grant: &str, from: Option<&str>) {
        self.control
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(
                (f.to_string(), agent.to_string()),
                Control::Person {
                    grant: grant.to_string(),
                    from: from.map(str::to_string),
                    since: Instant::now(),
                },
            );
    }

    /// The live session of `f` for `agent`, if any.
    pub(crate) fn current(&self, f: &str, agent: &str) -> Option<Current> {
        self.current
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&(f.to_string(), agent.to_string()))
            .cloned()
    }

    /// Every live session: its feature, its agent and itself.
    fn currents(&self) -> Vec<(String, String, Current)> {
        self.current
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .map(|((f, a), c)| (f.clone(), a.clone(), c.clone()))
            .collect()
    }

    /// Whether session `id` is the live one of `f` for `agent`.
    fn is_current(&self, f: &str, agent: &str, id: &str) -> bool {
        self.current(f, agent).is_some_and(|c| c.id == id)
    }

    /// Session `id` is the live one of `f` for `agent` from now on, and
    /// what the container is left by.
    fn begin(&self, f: &str, agent: &str, id: &str, owner: &Owner, holder: Holder) {
        let k = (f.to_string(), agent.to_string());
        self.current
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(
                k.clone(),
                Current {
                    id: id.to_string(),
                    owner: owner.clone(),
                    holder,
                    began: BEGAN.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                    watchers: 0,
                    unwatched: Instant::now(),
                },
            );
        self.left
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(k, id.to_string());
    }

    /// Takes session `id` out of the live ones, if it is there: once.
    fn finish(&self, f: &str, agent: &str, id: &str) -> Option<Current> {
        let mut m = self.current.lock().unwrap_or_else(|p| p.into_inner());
        let k = (f.to_string(), agent.to_string());
        match m.get(&k) {
            Some(c) if c.id == id => m.remove(&k),
            _ => None,
        }
    }

    /// The container of `f` for `agent` is no longer as any session
    /// left it (it was put away, or used with no session).
    fn moved(&self, f: &str, agent: &str) {
        self.left
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&(f.to_string(), agent.to_string()));
    }

    /// Whether the container of `f` for `agent` is still as session `id`
    /// left it.
    fn left_by(&self, f: &str, agent: &str, id: &str) -> bool {
        self.left
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&(f.to_string(), agent.to_string()))
            .is_some_and(|l| l == id)
    }

    /// The hold of `f`'s container for `agent`: one at a time there.
    fn hold(&self, f: &str, agent: &str) -> Hold {
        self.holds
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .entry((f.to_string(), agent.to_string()))
            .or_default()
            .clone()
    }

    /// A window shows session `id`: which beginning of it, to say when
    /// it stops; none if the session isn't the live one there.
    fn watch(&self, f: &str, agent: &str, id: &str) -> Option<u64> {
        let mut m = self.current.lock().unwrap_or_else(|p| p.into_inner());
        let c = m
            .get_mut(&(f.to_string(), agent.to_string()))
            .filter(|c| c.id == id)?;
        c.watchers += 1;
        Some(c.began)
    }

    /// A window stopped showing the session that began as `began`: from
    /// when none shows it, it is unwatched.
    fn unwatch(&self, f: &str, agent: &str, began: u64) {
        let mut m = self.current.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(c) = m.get_mut(&(f.to_string(), agent.to_string()))
            && c.began == began
        {
            c.watchers = c.watchers.saturating_sub(1);
            if c.watchers == 0 {
                c.unwatched = Instant::now();
            }
        }
    }

    /// Whether the person's session `id` there has had no window for
    /// `long`, as it stands now.
    fn unwatched_for(&self, f: &str, agent: &str, id: &str, long: Duration) -> bool {
        self.current(f, agent).is_some_and(|c| {
            c.id == id
                && c.holder == Holder::Person
                && c.watchers == 0
                && c.unwatched.elapsed() >= long
        })
    }

    /// Whether the person drives any of `agent`'s sessions now: in
    /// control of one, or holding one they started again.
    fn driven(&self, agent: &str) -> bool {
        self.control
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .keys()
            .any(|(_, a)| a == agent)
            || self
                .current
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .iter()
                .any(|((_, a), c)| a == agent && c.holder == Holder::Person)
    }

    /// Hands control back if `grant` (any grant, when `None`) has it.
    fn give(&self, f: &str, agent: &str, grant: Option<&str>) -> bool {
        let mut m = self.control.lock().unwrap_or_else(|p| p.into_inner());
        let k = (f.to_string(), agent.to_string());
        let mine = matches!(m.get(&k), Some(Control::Person { grant: g, .. }) if grant.is_none_or(|x| x == g));
        if mine {
            m.remove(&k);
            drop(m);
            self.back.notify_waiters();
        }
        mine
    }
}

/// A handler's session, for the calling agent (`cx.session()`).
pub struct SessionHandle<'a> {
    k: &'a Kernel,
    f: &'static Feature,
    agent: Option<AgentId>,
    /// The run the call is in, and the call's own rows to read the
    /// agent's runs with.
    run: Option<RunId>,
    rows: super::data::Rows<'a>,
}

impl<'c> Cx<'c> {
    /// This feature's session, for the agent this is for.
    pub fn session(&self) -> SessionHandle<'c> {
        SessionHandle {
            k: self.kernel(),
            f: self.feature(),
            agent: self.agent.as_ref().map(|a| a.id.clone()),
            run: self.run.as_ref().map(|r| r.id),
            rows: self.rows,
        }
    }
}

impl SessionHandle<'_> {
    fn agent(&self) -> Result<&AgentId, Refusal> {
        self.agent.as_ref().ok_or(Refusal::Invalid(NOT_AN_AGENT))
    }

    /// The agent's container: `host:port`.
    pub fn at(&self) -> Result<String, Refusal> {
        let a = self.agent()?;
        self.k
            .session_at(self.f, &a.0)
            .ok_or(Refusal::Invalid(NOT_A_SESSION))
    }

    /// The egress port's address as the agent's container reaches it.
    pub fn egress(&self) -> Result<String, Refusal> {
        let a = self.agent()?;
        if self.f.reaches.session.is_none() {
            return Err(Refusal::Invalid(NOT_A_SESSION));
        }
        Ok(self.k.settings.egress_at.replace("{agent}", &a.0))
    }

    /// The hosts the egress port refused for the agent since they were
    /// last taken (by this or any call).
    pub fn refused(&self) -> Vec<String> {
        match (&self.agent, self.f.reaches.session) {
            (Some(a), Some(_)) => self.k.egress.take(&a.0),
            _ => vec![],
        }
    }

    /// Waits while the person is in control, then while another run of
    /// the agent that is in progress has the session (up to
    /// `session_wait` in all); a takeover past `takeover_max` is handed
    /// back. Still theirs, or still that run's: refused. From then on
    /// the session is this call's run's: its record is found or started
    /// here (specs/126), the earlier one ended first. A run whose
    /// session the person stopped is refused.
    pub async fn wait(&self) -> Result<(), Refusal> {
        let a = self.agent()?;
        if self.f.reaches.session.is_none() {
            return Err(Refusal::Invalid(NOT_A_SESSION));
        }
        self.k
            .session_wait(self.f.id, a, self.run, &self.rows)
            .await
    }

    /// The live view of this call's run's session (an informing
    /// effect), named by the session's id. None where [`Self::wait`]
    /// gave the run none: a call that runs after its run has ended.
    pub fn opened(&self) -> Result<Option<Effect>, Refusal> {
        let a = self.agent()?;
        if self.f.reaches.session.is_none() {
            return Err(Refusal::Invalid(NOT_A_SESSION));
        }
        Ok(self
            .k
            .live
            .current(self.f.id, &a.0)
            .filter(|c| self.run.is_some_and(|r| c.holder == Holder::Run(r)))
            .map(|c| Effect::OpenSession(SessionRef(c.id))))
    }
}

/// The egress port's gate (ADR 0070): a socket is the session's feature's
/// to allow; each host reached is kept for the run's audit row, by name
/// only while the agent drives (the person's way is counted, never named).
impl super::egress::Gate for Kernel {
    fn socket<'a>(&'a self, agent: &'a str, host: &'a str) -> BoxFuture<'a, Option<Until>> {
        Box::pin(async move {
            for f in self.registry.iter().copied() {
                let (Some(s), Some(at)) = (f.reaches.session, self.session_at(f, agent)) else {
                    continue;
                };
                return s.screen.send(&at, host).await;
            }
            None
        })
    }

    fn reached(&self, agent: &str, host: &str) {
        let named = !self.live.driven(agent);
        self.contacts.note(agent, named.then_some(host));
    }
}

impl Kernel {
    /// Feature `f`'s session container for `agent`.
    pub(crate) fn session_at(&self, f: &Feature, agent: &str) -> Option<String> {
        let s = f.reaches.session?;
        let template = self
            .settings
            .sessions
            .get(f.id)
            .map(String::as_str)
            .unwrap_or(s.at);
        Some(template.replace("{agent}", agent))
    }

    async fn session_wait(
        &self,
        feature: &'static str,
        agent: &AgentId,
        run: Option<RunId>,
        rows: &super::data::Rows<'_>,
    ) -> Result<(), Refusal> {
        let deadline = tokio::time::Instant::now() + self.settings.session_wait;
        let freed = self.places.freed(agent);
        loop {
            // Both armed before anything is read, so a hand-back or a
            // run's end between the read and the wait still wakes this.
            let back = self.live.back.notified();
            tokio::pin!(back);
            back.as_mut().enable();
            let ended = freed.notified();
            tokio::pin!(ended);
            ended.as_mut().enable();
            // The person first.
            let theirs = match self.live.now(feature, &agent.0) {
                None => false,
                Some(Control::Person { since, .. })
                    if since.elapsed() >= self.settings.takeover_max =>
                {
                    self.screen_handed_back(feature, &agent.0).await;
                    if self.live.give(feature, &agent.0, None) {
                        self.session_given_back(agent, feature);
                        self.live_audit(
                            None,
                            feature,
                            "live.hand_back",
                            "the takeover's time ran out",
                            json!({}),
                        )
                        .await;
                    }
                    false
                }
                Some(_) => true,
            };
            // Then the agent's other runs: the session is the run's that
            // last used it, while that run is in progress.
            if !theirs {
                let Some(run) = run else {
                    return Ok(());
                };
                let free = match self.live.current(feature, &agent.0).map(|c| c.holder) {
                    Some(Holder::Run(by)) if by == run => return Ok(()),
                    Some(Holder::Run(by)) => !self.run_goes_on(rows, by, agent).await,
                    Some(Holder::Person) | None => true,
                };
                if free && self.session_take(feature, agent, run, rows).await? {
                    return Ok(());
                }
            }
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            if left.is_zero() {
                return Err(Refusal::Conflict(if theirs { IN_CONTROL } else { IN_USE }));
            }
            // A guard beside the wake-ups, as it was: once a second.
            tokio::select! {
                () = &mut back => {}
                () = &mut ended => {}
                () = tokio::time::sleep(left.min(Duration::from_secs(1))) => {}
            }
        }
    }

    /// Whether `run` is `agent`'s and in progress.
    async fn run_goes_on(&self, rows: &super::data::Rows<'_>, run: RunId, agent: &AgentId) -> bool {
        super::runs::get(rows, run)
            .await
            .ok()
            .flatten()
            .is_some_and(|r| r.agent == *agent && r.running())
    }

    /// `run` takes `feature`'s session of `agent`, under its hold: the
    /// earlier session there is ended first, then the run's own record
    /// is started. False if another run in progress took it meanwhile.
    /// A run that is over (an ask's stored call) gets no record; a run
    /// whose session the person stopped is refused.
    async fn session_take(
        &self,
        feature: &'static str,
        agent: &AgentId,
        run: RunId,
        rows: &super::data::Rows<'_>,
    ) -> Result<bool, Refusal> {
        let hold = self.live.hold(feature, &agent.0);
        let _held = hold.lock().await;
        let earlier = self.live.current(feature, &agent.0);
        match earlier.as_ref().map(|c| c.holder) {
            Some(Holder::Run(by)) if by == run => return Ok(true),
            Some(Holder::Run(by)) if self.run_goes_on(rows, by, agent).await => return Ok(false),
            _ => {}
        }
        if life::stopped_in(rows, feature, run).await? {
            return Err(Refusal::Conflict(STOPPED));
        }
        if let Some(c) = earlier {
            self.session_end_held(feature, &agent.0, &c.id, Why::Finished)
                .await;
        }
        let mine = super::runs::get(rows, run)
            .await?
            .filter(|r| r.agent == *agent && r.running());
        let Some(mine) = mine else {
            // No record for a run that is over: what it does is no
            // session's, and the container is as no session left it.
            self.live.moved(feature, &agent.0);
            return Ok(true);
        };
        let id = sesh_core::util::random_hex(16).map_err(|_| Refusal::Unavailable(NOT_STARTED))?;
        let (i, o, a, chat, now) = (
            id.clone(),
            mine.owner.clone(),
            agent.clone(),
            mine.chat.clone(),
            self.now(),
        );
        self.in_tx(&mine.owner, |rows| {
            Box::pin(async move {
                life::start(&rows, &i, &o, &a, feature, run, chat.as_deref(), now).await
            })
        })
        .await?;
        self.live
            .begin(feature, &agent.0, &id, &mine.owner, Holder::Run(run));
        Ok(true)
    }

    /// Ends session `id` of `feature` for `agent`, if it is the live one
    /// there: the one way a session ends (specs/126, ADR 0119 d3).
    /// Whether this call ended it.
    pub(crate) async fn session_end(&self, feature: &str, agent: &str, id: &str, why: Why) -> bool {
        let hold = self.live.hold(feature, agent);
        let _held = hold.lock().await;
        self.session_end_held(feature, agent, id, why).await
    }

    /// The tender's look (specs/126, ADR 0119 d3): a run's session
    /// whose run is over ends; the person's own ends once nobody has
    /// watched it for long enough. Reads nothing while none is live.
    pub async fn sessions_tend(&self) {
        for (feature, agent, c) in self.live.currents() {
            let why = match c.holder {
                Holder::Run(run) => {
                    let a = AgentId(agent.clone());
                    let goes_on = self
                        .in_tx(&c.owner, |rows| {
                            Box::pin(async move {
                                Ok(super::runs::get(&rows, run)
                                    .await?
                                    .is_some_and(|r| r.agent == a && r.running()))
                            })
                        })
                        .await;
                    match goes_on {
                        Ok(false) => Why::Finished,
                        // Still in progress, or unknown just now: the
                        // next look asks again.
                        _ => continue,
                    }
                }
                Holder::Person => {
                    // Looked at again once the hold is this look's: a
                    // window may have opened while an earlier end ran.
                    let long = self.settings.session_unwatched;
                    let hold = self.live.hold(&feature, &agent);
                    let _held = hold.lock().await;
                    if self.live.unwatched_for(&feature, &agent, &c.id, long) {
                        self.session_end_held(&feature, &agent, &c.id, Why::Unwatched)
                            .await;
                    }
                    continue;
                }
            };
            self.session_end(&feature, &agent, &c.id, why).await;
        }
    }

    /// [`Self::session_end`], for a caller that has the hold: control
    /// is handed back, the screen is asked for the session as it is (and
    /// told to put it away, for a stop), the picture is kept, then the
    /// record, then the session's windows are told and the end noted.
    async fn session_end_held(&self, feature: &str, agent: &str, id: &str, why: Why) -> bool {
        self.session_end_as(feature, agent, id, why, None).await
    }

    /// [`Self::session_end_held`], where the caller asked the screen for
    /// the session as it was (`taken`) before moving it on.
    async fn session_end_as(
        &self,
        feature: &str,
        agent: &str,
        id: &str,
        why: Why,
        taken: Option<Option<Last>>,
    ) -> bool {
        let Some(was) = self.live.finish(feature, agent, id) else {
            return false;
        };
        let f = self.registry.iter().copied().find(|f| f.id == feature);
        if self.live.now(feature, agent).is_some() {
            self.screen_handed_back(feature, agent).await;
            if self.live.give(feature, agent, None)
                && let Some(f) = f
            {
                self.session_given_back(&AgentId(agent.to_string()), f.id);
                self.live_audit(
                    Some(&was.owner),
                    f.id,
                    "live.hand_back",
                    "the session ended",
                    json!({}),
                )
                .await;
            }
        }
        let screen = f.and_then(|f| Some((f.reaches.session?.screen, self.session_at(f, agent)?)));
        let last = match (taken, &screen, why) {
            (Some(last), ..) => last,
            (None, _, Why::Restarted | Why::Lost) | (None, None, _) => None,
            (None, Some((screen, at)), _) => screen.last(at).await,
        };
        if let (Some((screen, at)), Why::Stopped) = (&screen, why) {
            screen.close(at).await;
            self.live.moved(feature, agent);
        }
        let (mut left, picture) = left_of(last);
        let blobs = self.seams.blobs.under(PICTURES);
        match picture {
            Some(bytes) => left.picture = blobs.save(was.owner.as_str(), id, bytes).await.is_ok(),
            // One kept before it was started again is this one's no more.
            None => {
                let _ = blobs.drop_one(was.owner.as_str(), id).await;
            }
        }
        let (i, now, l) = (id.to_string(), self.now(), left.clone());
        let over = self
            .in_tx(&was.owner, |rows| {
                Box::pin(async move {
                    let ended = life::end(&rows, &i, why, now, &l).await?;
                    Ok((ended, life::pictures_over(&rows, PICTURES_MAX).await?))
                })
            })
            .await;
        match over {
            Ok((ended, over)) => {
                // No record took it (its chat or its run went meanwhile):
                // no picture is kept of it either.
                if !ended {
                    let _ = blobs.drop_one(was.owner.as_str(), id).await;
                }
                for gone in over {
                    let _ = blobs.drop_one(was.owner.as_str(), &gone).await;
                }
            }
            Err(e) => {
                tracing::warn!(error = %e, "a session's end could not be recorded");
                let _ = blobs.drop_one(was.owner.as_str(), id).await;
            }
        }
        let _ = self.live.ended.send(id.to_string());
        // A stop's own row was written before it (ADR 0107 d4).
        if why != Why::Stopped {
            let mut e = Entry::new(Who::Core, Logged::Allowed);
            e.owner = Some(was.owner.0.clone());
            e.agent = Some(agent.to_string());
            e.feature = Some(feature.to_string());
            e.action = Some("live.end".into());
            e.reason = Some(why.as_str().into());
            self.audit.note(&e).await;
        }
        true
    }

    /// The gateway started again: every session left live is ended,
    /// with nothing more kept of it (specs/126 FR-002).
    pub(crate) async fn sessions_recover(
        &self,
        rows: &super::data::Rows<'_>,
    ) -> Result<u64, super::data::Error> {
        life::recover(rows, self.now()).await
    }

    /// The live view's address for session `id`, delivered to a run: a
    /// grant bound to the person, the agent and that session, if the
    /// session is the person's and that agent's.
    pub(crate) async fn live_link(
        &self,
        owner: &Owner,
        agent: Option<&AgentId>,
        feature: &str,
        id: &str,
    ) -> Option<CardLink> {
        let f = self.registry.iter().find(|f| f.id == feature)?;
        f.reaches.session?;
        let agent = agent?;
        let kept = self.session(owner, id).await?;
        if kept.feature != f.id || kept.agent != *agent {
            return None;
        }
        self.grant_card(
            owner,
            CORE,
            LIVE,
            Some(&about_of(f.id, &kept.id)),
            Some(agent),
            self.settings.live_secs,
            false,
        )
        .await
        .ok()
    }

    /// `owner`'s session `id`, as its record has it.
    async fn session(&self, owner: &Owner, id: &str) -> Option<Kept> {
        if !(id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())) {
            return None;
        }
        let i = id.to_string();
        self.in_tx(owner, |rows| {
            Box::pin(async move { life::get(&rows, &i).await })
        })
        .await
        .ok()
        .flatten()
    }

    /// The session a live grant opens: its feature, declaration, agent
    /// and record, if the agent is still the person's and the record is
    /// theirs, that agent's and that feature's. Each use moves its expiry
    /// on, never past its cap ([`LIVE_MAX_SECS`] from when it was issued).
    async fn live_of(
        &self,
        o: &Opened,
    ) -> Option<(&'static Feature, &'static Session, String, Kept)> {
        let (feature, id) = o.about.as_deref()?.split_once('/')?;
        let f = self.registry.iter().copied().find(|f| f.id == feature)?;
        let s = f.reaches.session?;
        let agent = o.agent.clone()?;
        let a = self.directory.agent(&agent)?;
        if a.owner != o.owner.0 {
            return None;
        }
        let kept = self.session(&o.owner, id).await?;
        if kept.feature != f.id || kept.agent.0 != agent {
            return None;
        }
        {
            let id = o.grant.clone();
            let until = self.now() + self.settings.live_secs;
            let most = LIVE_MAX_SECS.max(self.settings.live_secs);
            let _ = self
                .in_tx(&o.owner, |rows| {
                    Box::pin(async move {
                        rows.execute(
                            "UPDATE card_grants SET expires_at = LEAST($2, created_at + $3) \
                             WHERE id = $1",
                            &[&id, &until, &most],
                        )
                        .await
                    })
                })
                .await;
        }
        Some((f, s, agent, kept))
    }

    /// The small view's "Open": a control grant for its larger window,
    /// bound to the same person, agent and session, good for one window
    /// (ADR 0077 d3), at most [`super::cards::OPENS_MAX`] of them. Audited
    /// first, as the person's. A control grant issues none.
    pub(crate) async fn live_open(&self, o: &Opened) -> Result<CardLink, Refused> {
        if o.control {
            return Err(Refused {
                status: 400,
                message: "This card has no such button.".into(),
            });
        }
        let (f, _, agent, kept) = self.live_of(o).await.ok_or_else(|| Refused {
            status: 404,
            message: "This live view has ended.".into(),
        })?;
        if !self.live.is_current(f.id, &agent, &kept.id) {
            return Err(Refused {
                status: 404,
                message: OVER.into(),
            });
        }
        let unavailable = || Refused {
            status: 503,
            message: "This live view is unavailable.".into(),
        };
        let mut e = Entry::new(Who::Person, Logged::Allowed);
        e.owner = Some(o.owner.0.clone());
        e.feature = Some(f.id.into());
        e.action = Some("live.open".into());
        e.reason = Some("the larger window's grant issued".into());
        self.audit.write(&e).await.map_err(|_| unavailable())?;
        self.grant_from(
            o,
            CORE,
            LIVE,
            Some(&about_of(f.id, &kept.id)),
            Some(&AgentId(agent)),
            self.settings.live_secs,
            true,
        )
        .await
        .map_err(|_| unavailable())?
        .ok_or_else(|| Refused {
            status: 429,
            message: OPENED_ENOUGH.into(),
        })
    }

    /// The card's "Stop" (specs/126 FR-012, ADR 0119 d6): the session
    /// ends as stopped, its row written first. A session that is over
    /// already is left as it is.
    pub(crate) async fn live_stop(&self, o: &Opened) -> Result<(), Refused> {
        if o.control {
            return Err(Refused {
                status: 400,
                message: NO_BUTTON.into(),
            });
        }
        let (f, _, agent, kept) = self.live_of(o).await.ok_or_else(|| Refused {
            status: 404,
            message: "This live view has ended.".into(),
        })?;
        self.session_stop(&o.owner, f.id, &agent, &kept.id)
            .await
            .map(|_| ())
            .map_err(|_| Refused {
                status: 503,
                message: STOP_UNAUDITED.into(),
            })
    }

    /// The person stops session `id`, from its card or its larger
    /// window: audited as theirs first, and not stopped without that row
    /// (ADR 0107 d4); then ended, the container put away. Whether this
    /// call stopped it.
    async fn session_stop(
        &self,
        owner: &Owner,
        feature: &str,
        agent: &str,
        id: &str,
    ) -> Result<bool, super::audit::Unavailable> {
        let hold = self.live.hold(feature, agent);
        let _held = hold.lock().await;
        if !self.live.is_current(feature, agent, id) {
            return Ok(false);
        }
        let row = Self::live_row(
            Some(owner),
            feature,
            "live.stop",
            "the person stopped the session",
            json!({}),
        );
        self.audit.write(&row).await?;
        Ok(self
            .session_end_held(feature, agent, id, Why::Stopped)
            .await)
    }

    /// The card's "Start again" (specs/126 FR-014, ADR 0119 d7): an
    /// ended session that kept an address is live again, as the
    /// person's, and its card is opened afresh under a new grant. Where
    /// the container is still as the session left it nothing is loaded;
    /// otherwise the screen opens the kept address, and its refusal is
    /// the card's message. Refused, with nothing changed, while a run in
    /// progress has the container or the person is in control of it.
    pub(crate) async fn live_again(&self, o: &Opened) -> Result<CardLink, Refused> {
        let no_button = || Refused {
            status: 400,
            message: NO_BUTTON.into(),
        };
        let unavailable = || Refused {
            status: 503,
            message: "This live view is unavailable.".into(),
        };
        let busy = || Refused {
            status: 409,
            message: BUSY.into(),
        };
        if o.control {
            return Err(no_button());
        }
        let (f, s, agent, kept) = self.live_of(o).await.ok_or_else(|| Refused {
            status: 404,
            message: "This live view has ended.".into(),
        })?;
        let at = self.session_at(f, &agent).ok_or_else(unavailable)?;
        let hold = self.live.hold(f.id, &agent);
        let _held = hold.lock().await;
        // As it stands now that the hold is this press's.
        let kept = self
            .session(&o.owner, &kept.id)
            .await
            .ok_or_else(unavailable)?;
        let Some(address) = kept.address.clone().filter(|_| !kept.live) else {
            return Err(no_button());
        };
        if self.live.now(f.id, &agent).is_some() {
            return Err(busy());
        }
        let other = self.live.current(f.id, &agent);
        if let Some(Holder::Run(run)) = other.as_ref().map(|c| c.holder) {
            let a = AgentId(agent.clone());
            let goes_on = self
                .in_tx(&o.owner, |rows| {
                    Box::pin(async move {
                        Ok(super::runs::get(&rows, run)
                            .await?
                            .is_some_and(|r| r.agent == a && r.running()))
                    })
                })
                .await
                .map_err(|_| unavailable())?;
            if goes_on {
                return Err(busy());
            }
        }
        // The card's new grant first: with none to give (this card has
        // opened enough), nothing is started.
        let link = self
            .grant_from(
                o,
                CORE,
                LIVE,
                Some(&about_of(f.id, &kept.id)),
                Some(&AgentId(agent.clone())),
                self.settings.live_secs,
                false,
            )
            .await
            .map_err(|_| unavailable())?
            .ok_or_else(|| Refused {
                status: 429,
                message: OPENED_ENOUGH.into(),
            })?;
        enum Not {
            Refused(Words),
            Recorded,
        }
        let entry = Self::live_row(
            Some(&o.owner),
            f.id,
            "live.again",
            "the person started the session again",
            json!({}),
        );
        let step = async {
            // The session there now, as it is, before anything moves it.
            let taken = match &other {
                Some(_) => Some(s.screen.last(&at).await),
                None => None,
            };
            // As the session left it only if the screen says so too: a
            // container that started again since has nothing open.
            let as_left = self.live.left_by(f.id, &agent, &kept.id)
                && s.screen
                    .last(&at)
                    .await
                    .and_then(|l| l.place)
                    .is_some_and(|p| p == address);
            if !as_left {
                s.screen.again(&at, &address).await.map_err(Not::Refused)?;
            }
            if let Some(c) = &other {
                self.session_end_as(f.id, &agent, &c.id, Why::Finished, taken)
                    .await;
            }
            let i = kept.id.clone();
            let moved = self
                .in_tx(&o.owner, |rows| {
                    Box::pin(async move { life::again(&rows, &i).await })
                })
                .await;
            if !matches!(moved, Ok(true)) {
                // Loaded, and nobody's: as no session left it.
                self.live.moved(f.id, &agent);
                return Err(Not::Recorded);
            }
            self.live
                .begin(f.id, &agent, &kept.id, &o.owner, Holder::Person);
            Ok(())
        };
        let done = self
            .audit
            .step(entry, step, |r| match r {
                Ok(()) => (Logged::Allowed, None),
                Err(Not::Refused(_)) => (Logged::Refused, Some("the address was refused".into())),
                Err(Not::Recorded) => (
                    Logged::Failed,
                    Some("the session could not be recorded".into()),
                ),
            })
            .await
            .map_err(|_| Refused {
                status: 503,
                message: "The audit log is unavailable; nothing was started.".into(),
            })?;
        match done {
            Ok(()) => {}
            Err(Not::Refused(why)) => {
                return Err(Refused {
                    status: 409,
                    message: why.text(),
                });
            }
            Err(Not::Recorded) => return Err(unavailable()),
        }
        Ok(link)
    }

    /// The session's card, drawn from its record: live, or ended with
    /// where it ended.
    pub(crate) async fn live_card(&self, o: &Opened) -> Result<Card, Refused> {
        let gone = || Refused {
            status: 404,
            message: "This live view has ended.".into(),
        };
        let (f, s, agent, kept) = self.live_of(o).await.ok_or_else(gone)?;
        let kept = self.session_now(f, &agent, kept).await.ok_or_else(gone)?;
        let shown = self
            .agent_of(&o.owner, &agent)
            .map(|a| a.shown)
            .unwrap_or_default();
        Ok(if kept.live {
            draw(s, Some(&shown))
        } else {
            draw_over(s, Some(&shown), &kept)
        })
    }

    /// `kept` as it stands now: a record still live that nothing holds
    /// (the gateway started again without it being ended) is ended here.
    ///
    /// A session that is ending is out of the live ones before its record
    /// says so (its last picture is being taken): this waits for the
    /// container's hold, which every end has, and reads the record again
    /// before it ends anything. `None` if the record can't be read.
    async fn session_now(&self, f: &Feature, agent: &str, kept: Kept) -> Option<Kept> {
        if !kept.live || self.live.is_current(f.id, agent, &kept.id) {
            return Some(kept);
        }
        let hold = self.live.hold(f.id, agent);
        let _held = hold.lock().await;
        let kept = self.session(&kept.owner, &kept.id).await?;
        if !kept.live || self.live.is_current(f.id, agent, &kept.id) {
            return Some(kept);
        }
        let (i, now) = (kept.id.clone(), self.now());
        self.in_tx(&kept.owner, |rows| {
            Box::pin(async move { life::lapse(&rows, &i, now).await })
        })
        .await
        .ok()?;
        self.session(&kept.owner, &kept.id)
            .await
            .filter(|k| !k.live)
    }

    /// Tells a window its session is over: the kept picture, if one is
    /// there, then that it ended; then the socket closes.
    async fn socket_over(&self, socket: &mut WebSocket, owner: &Owner, id: &str) {
        let kept = self
            .seams
            .blobs
            .under(PICTURES)
            .load(owner.as_str(), id)
            .await;
        if let Ok(Some(picture)) = kept {
            let _ = socket.send(Message::Binary(picture.into())).await;
        }
        let _ = send(socket, json!({"type": "ended"})).await;
        let _ = socket.send(Message::Close(None)).await;
    }

    /// Removes the sessions of `owner`'s chat `chat`, with their
    /// pictures: the chat was deleted (specs/126 FR-005).
    pub(crate) async fn sessions_of_chat_gone(&self, owner: &Owner, chat: &str) {
        let c = chat.to_string();
        let gone = self
            .in_tx(owner, |rows| {
                Box::pin(async move { life::of_chat(&rows, &c).await })
            })
            .await
            .unwrap_or_default();
        let blobs = self.seams.blobs.under(PICTURES);
        for id in gone {
            let _ = blobs.drop_one(owner.as_str(), &id).await;
        }
    }

    /// Removes, across owners, the sessions whose run was pruned, with
    /// their pictures (specs/126 FR-005): in the pruning's transaction.
    pub(crate) async fn sessions_of_gone_runs(
        &self,
        rows: &super::data::Rows<'_>,
    ) -> Result<Vec<(String, String)>, super::data::Error> {
        life::of_gone_runs(rows).await
    }

    /// Drops the pictures of sessions removed with their runs, once
    /// that is committed.
    pub(crate) async fn session_pictures_gone(&self, gone: Vec<(String, String)>) {
        let blobs = self.seams.blobs.under(PICTURES);
        for (owner, id) in gone {
            let _ = blobs.drop_one(&owner, &id).await;
        }
    }

    /// A row of the live view's: the person's, by the feature's name.
    fn live_row(
        owner: Option<&Owner>,
        feature: &str,
        action: &str,
        reason: &str,
        args: Value,
    ) -> Entry {
        let mut e = Entry::new(Who::Person, Logged::Allowed);
        e.owner = owner.map(|o| o.0.clone());
        e.feature = Some(feature.into());
        e.action = Some(action.into());
        e.args = args;
        e.reason = Some(reason.into());
        e
    }

    /// Records what already happened in a live view (it was opened, what
    /// the person put in, it was handed back): never a reason to stop.
    async fn live_audit(
        &self,
        owner: Option<&Owner>,
        feature: &str,
        action: &str,
        reason: &str,
        args: Value,
    ) {
        self.audit
            .note(&Self::live_row(owner, feature, action, reason, args))
            .await;
    }
}

/// The live view's card for a session: whose it is, the picture the
/// stream fills, and "Open" for the larger window. `shown` is the agent's
/// display name (the operator's); none says "the agent".
pub(crate) fn draw(s: &Session, shown: Option<&str>) -> Card {
    Card::new(s.icon, s.label.clone())
        .with(Block::Heading(head(s, shown)))
        .with(Block::Live)
        .with(Block::Note(Line::from(
            "Open it to watch closely or take over.",
        )))
        .with(Block::Buttons {
            actions: vec![
                Action {
                    verb: "open",
                    label: Words::new("Open"),
                    style: Style::Main,
                    // The stream posts it, for the window's own grant, and
                    // opens the window (ADR 0077 d3).
                    target: Target::Post {
                        path: "",
                        collect: &[],
                    },
                },
                Action {
                    verb: "stop",
                    label: Words::new("Stop"),
                    style: Style::Alt,
                    target: Target::Post {
                        path: "act",
                        collect: &[],
                    },
                },
            ],
            expires: None,
        })
}

/// Whose session it is, as the card's heading says it.
fn head(s: &Session, shown: Option<&str>) -> Line {
    match shown.filter(|n| !n.is_empty()) {
        Some(n) => Line::from(Outside::new(n, 64))
            .then("'s ")
            .then(s.noun.clone()),
        None => Line::from("The agent's ").then(s.noun.clone()),
    }
}

/// The card of a session that ended (specs/126, contracts/
/// session-card.md): whose it was, the frame its kept picture is put in
/// (sent over the card's socket), and one line of the gateway's words
/// with when it ended and the site it was on, as a checked host name.
/// Never the address.
pub(crate) fn draw_over(s: &Session, shown: Option<&str>, k: &Kept) -> Card {
    let at = k
        .ended_at
        .map(|t| Slot::Time(Time::new(t, TimeStyle::DateTime)));
    let site = k.site.as_deref().and_then(Host::new).map(Slot::Host);
    let stopped = k.why == Some(Why::Stopped);
    let said = match (k.why, at, site) {
        (Some(Why::Restarted), ..) => Words::new("Ended when sesh restarted"),
        (Some(Why::Lost), ..) => Words::new("Ended: the browser stopped"),
        (_, Some(t), Some(h)) if stopped => Words::fill("You stopped it {} on {}", vec![t, h]),
        (_, Some(t), None) if stopped => Words::fill("You stopped it {}", vec![t]),
        (_, Some(t), Some(h)) => Words::fill("Ended {} on {}", vec![t, h]),
        (_, Some(t), None) => Words::fill("Ended {}", vec![t]),
        (_, None, _) => Words::new("Ended"),
    };
    let card = Card::new(s.icon, s.label.clone())
        .with(Block::Heading(head(s, shown)))
        .with(Block::Live)
        .with(Block::State {
            icon: if stopped {
                Icon::PauseCircle
            } else {
                Icon::Schedule
            },
            said: Line::from(said),
        });
    // Only where there is somewhere to start it again at.
    if k.address.is_none() || k.why == Some(Why::Lost) {
        return card;
    }
    card.with(Block::Buttons {
        actions: vec![Action {
            verb: "again",
            label: Words::new("Start again"),
            style: Style::Alt,
            // The core answers with the same session's card under a new
            // grant, which the card script puts in this one's place.
            target: Target::Open,
        }],
        expires: None,
    })
}

// ---------------------------------------------------------------------------
// The live view in the gallery

/// What the live view's stream has put on its card when a still of it is
/// drawn (the gallery has no stream): the picture in its frame, if one
/// came, and the line the stream says how things stand in.
pub struct Streamed {
    /// An SVG drawn in the picture's place: a fixed image, no address.
    pub picture: Option<&'static str>,
    /// The status line, in the stream's own words (`STREAM_JS`).
    pub status: Line,
    /// The state the stream marks the line with (`data-state`), which
    /// picks its icon: one of `STREAM_JS`'s fixed set. Empty where the
    /// stream says nothing (an ended session's card).
    pub state: &'static str,
    /// Where the stream had put the pointer over the picture, in
    /// hundredths of its width and height; none where it shows none.
    pub pointer: Option<(u8, u8)>,
}

/// The stream's words, as `STREAM_JS` writes them, around the agent's
/// display name: while the agent drives, once the person took over in
/// the larger window, and once the stream ended.
const AT_WORK: (&str, &str) = ("Live: ", " is at work");
const TAKEN: &str = "You have taken over";
const CLOSED: &str = "The session is closed";
const ENDED: &str = "Live view ended";
const IDLE: &str = "Live: nobody is driving";

/// When the stills' ended session ended (eighteen minutes before the
/// gallery's clock), and the site it was on: invented, no one's.
const STILL_ENDED: i64 = super::cards::GALLERY_NOW - 18 * 60;
const STILL_SITE: &str = "library.example";

/// What the live view's stills show in their picture: a page in an
/// agent's browser, drawn from shapes alone (no text, so no font), 1280
/// by 800 as the browser's window is. Invented: no site's.
pub const STILL: &str = concat!(
    "<svg xmlns='http://www.w3.org/2000/svg' width='1280' height='800' viewBox='0 0 1280 800'>",
    "<rect width='1280' height='800' fill='#ffffff'/>",
    // The site's bar: its mark, its links and a search field.
    "<rect width='1280' height='72' fill='#0b3d5c'/>",
    "<rect x='48' y='22' width='28' height='28' rx='6' fill='#f2b33d'/>",
    "<rect x='88' y='30' width='120' height='12' rx='6' fill='#e8eef2'/>",
    "<rect x='640' y='30' width='72' height='12' rx='6' fill='#9fb6c4'/>",
    "<rect x='736' y='30' width='88' height='12' rx='6' fill='#9fb6c4'/>",
    "<rect x='848' y='30' width='64' height='12' rx='6' fill='#9fb6c4'/>",
    "<rect x='960' y='20' width='272' height='32' rx='16' fill='#ffffff' fill-opacity='.15'/>",
    // A heading and a picture beside its text.
    "<rect x='48' y='120' width='520' height='28' rx='8' fill='#1f2933'/>",
    "<rect x='48' y='164' width='380' height='28' rx='8' fill='#1f2933'/>",
    "<rect x='48' y='224' width='540' height='12' rx='6' fill='#c3ccd4'/>",
    "<rect x='48' y='248' width='500' height='12' rx='6' fill='#c3ccd4'/>",
    "<rect x='48' y='272' width='520' height='12' rx='6' fill='#c3ccd4'/>",
    "<rect x='48' y='296' width='300' height='12' rx='6' fill='#c3ccd4'/>",
    "<rect x='48' y='340' width='180' height='48' rx='24' fill='#1a73e8'/>",
    "<rect x='244' y='340' width='150' height='48' rx='24' fill='none' stroke='#1a73e8' stroke-width='2'/>",
    "<rect x='672' y='112' width='560' height='300' rx='16' fill='#dbe7ee'/>",
    "<path d='M672 380l150-130 120 100 80-60 210 106a16 16 0 0 1-16 16H688a16 16 0 0 1-16-16z' fill='#a9c4d3'/>",
    "<circle cx='1120' cy='180' r='32' fill='#f2d48a'/>",
    // Three cards of a list.
    "<rect x='48' y='460' width='368' height='292' rx='16' fill='#f3f5f7'/>",
    "<rect x='456' y='460' width='368' height='292' rx='16' fill='#f3f5f7'/>",
    "<rect x='864' y='460' width='368' height='292' rx='16' fill='#f3f5f7'/>",
    "<rect x='72' y='484' width='320' height='140' rx='10' fill='#dbe7ee'/>",
    "<rect x='480' y='484' width='320' height='140' rx='10' fill='#e6e0f0'/>",
    "<rect x='888' y='484' width='320' height='140' rx='10' fill='#e3eee0'/>",
    "<rect x='72' y='648' width='220' height='14' rx='7' fill='#1f2933'/>",
    "<rect x='480' y='648' width='180' height='14' rx='7' fill='#1f2933'/>",
    "<rect x='888' y='648' width='240' height='14' rx='7' fill='#1f2933'/>",
    "<rect x='72' y='680' width='300' height='10' rx='5' fill='#c3ccd4'/>",
    "<rect x='480' y='680' width='280' height='10' rx='5' fill='#c3ccd4'/>",
    "<rect x='888' y='680' width='290' height='10' rx='5' fill='#c3ccd4'/>",
    "<rect x='72' y='702' width='200' height='10' rx='5' fill='#c3ccd4'/>",
    "<rect x='480' y='702' width='230' height='10' rx='5' fill='#c3ccd4'/>",
    "<rect x='888' y='702' width='170' height='10' rx='5' fill='#c3ccd4'/>",
    "</svg>"
);

/// The live view of session `s` in each state a person sees it, with
/// `t`'s outside text as the agent's display name: the agent at work, at
/// work with no picture yet (`waiting`), the person in control
/// (`taken-over`), the session closed (`closed`), the stream ended
/// (`ended`) and a session the person started again that nobody drives
/// (`idle`), each with its last picture kept; then the card of a session
/// that ended (`over`), that the person stopped (`over-stopped`) and that
/// kept nothing (`over-bare`).
pub fn fixtures(
    s: &Session,
    t: &super::cards::Texts,
) -> Vec<(Option<&'static str>, Card, Streamed)> {
    let name = t.t("Robin");
    let line = |w: &'static str| Line::from(w);
    let at_work = || {
        Line::from(AT_WORK.0)
            .then(Outside::new(&name, 64))
            .then(AT_WORK.1)
    };
    // The pointer: on the still's main button while the agent works, on
    // its second card once the person took over; none without a picture
    // or a session.
    [
        (None, Some(STILL), at_work(), "agent", Some((11, 46))),
        (Some("waiting"), None, at_work(), "agent", None),
        (
            Some("taken-over"),
            Some(STILL),
            line(TAKEN),
            "you",
            Some((50, 70)),
        ),
        (Some("closed"), Some(STILL), line(CLOSED), "closed", None),
        (Some("ended"), Some(STILL), line(ENDED), "ended", None),
        // The person started it again, and nobody drives.
        (Some("idle"), Some(STILL), line(IDLE), "idle", None),
    ]
    .into_iter()
    .map(|(stem, picture, status, state, pointer)| {
        (
            stem,
            draw(s, Some(&name)),
            Streamed {
                picture,
                status,
                state,
                pointer,
            },
        )
    })
    // A session that ended (specs/126): with its kept picture, stopped
    // by the person, and with nothing kept. The stream says nothing on
    // these: the gateway's line does.
    .chain(
        [
            ("over", Why::Finished, Some(STILL), true),
            ("over-stopped", Why::Stopped, Some(STILL), true),
            ("over-bare", Why::Finished, None, false),
        ]
        .into_iter()
        .map(|(stem, why, picture, on_a_site)| {
            let kept = Kept {
                id: "0".repeat(32),
                owner: Owner("gallery".into()),
                agent: AgentId(String::new()),
                feature: String::new(),
                run: RunId(0),
                chat: None,
                live: false,
                why: Some(why),
                persons: false,
                started_at: STILL_ENDED - 240,
                ended_at: Some(STILL_ENDED),
                site: on_a_site.then(|| STILL_SITE.to_string()),
                address: on_a_site.then(|| format!("https://{STILL_SITE}/")),
                picture: picture.is_some(),
            };
            (
                Some(stem),
                draw_over(s, Some(&name), &kept),
                Streamed {
                    picture,
                    status: Line::from(""),
                    state: "",
                    pointer: None,
                },
            )
        }),
    )
    .collect()
}

/// The live view's stream: the one card script of its own.
pub const STREAM_JS: &str = include_str!("cards/live_view.js");
/// The larger window, where the person takes over.
const CONTROL_HTML: &str = include_str!("cards/live_control.html");

/// The larger window's page: the cards' style, then its own; its one
/// script by a nonce fresh on every response.
pub fn control_page() -> axum::response::Response {
    use axum::http::header;
    use axum::response::IntoResponse;
    let nonce = sesh_core::util::random_hex(16).unwrap_or_default();
    let csp = format!(
        "default-src 'none'; script-src 'nonce-{nonce}'; style-src 'unsafe-inline'; img-src blob:; \
connect-src 'self' ws: wss:; base-uri 'none'; form-action 'none'"
    );
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8".to_string()),
            (header::CONTENT_SECURITY_POLICY, csp),
            (header::REFERRER_POLICY, "no-referrer".to_string()),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        CONTROL_HTML
            .replace(
                "/*style*/",
                &format!(
                    "{}{}",
                    super::cards::model::STYLE,
                    super::cards::model::LIVE_STYLE
                ),
            )
            .replace("{nonce}", &nonce),
    )
        .into_response()
}

/// The message that tells a window the agent's display name: one bounded
/// line without control characters, which the window writes as text.
pub fn name_message(shown: &str) -> Value {
    json!({"type": "name", "name": plain(shown, 64)})
}

/// The message that tells the larger window where the session is: one
/// bounded line without control characters, which the window writes only
/// as its address field's value.
pub fn place_message(place: &str) -> Value {
    json!({"type": "place", "place": plain(place, ADDRESS_MAX)})
}

/// The message that tells a window where the pointer went: a point
/// within the picture, and whether it pressed there. Numbers only.
pub fn pointer_message(fx: f64, fy: f64, click: bool) -> Value {
    let within = |f: f64| {
        if f.is_finite() {
            f.clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    json!({"type": "pointer", "fx": within(fx), "fy": within(fy), "click": click})
}

/// A mark as a window is told it: the place only in the larger window,
/// which alone has an address bar.
fn mark_message(m: &Mark, control: bool) -> Option<Value> {
    match m {
        Mark::Pointer { fx, fy, click } => Some(pointer_message(*fx, *fy, *click)),
        Mark::Place(p) => control.then(|| place_message(p)),
    }
}

// ---------------------------------------------------------------------------
// The live view's socket

use axum::extract::ws::{Message, WebSocket};

async fn send(socket: &mut WebSocket, v: Value) -> bool {
    socket
        .send(Message::Text(v.to_string().into()))
        .await
        .is_ok()
}

/// Counts of the person's input, by kind, for the audit log: never a
/// point, a key, a text or an address. A press is a click; a move and a
/// release are not counted. `go` is each time they went somewhere (back,
/// forward, again or to an address), `refused` each input the feature
/// refused.
#[derive(Default)]
struct Inputs {
    click: u32,
    scroll: u32,
    text: u32,
    key: u32,
    edit: u32,
    go: u32,
    refused: u32,
}

impl Inputs {
    fn add(&mut self, i: &Input) {
        match i {
            Input::Move { .. } | Input::Up { .. } => {}
            Input::Down { .. } => self.click += 1,
            Input::Scroll { .. } => self.scroll += 1,
            Input::Text(_) => self.text += 1,
            Input::Key { .. } => self.key += 1,
            Input::Edit(_) => self.edit += 1,
            Input::Back | Input::Forward | Input::Reload | Input::Go(_) => self.go += 1,
        }
    }

    fn any(&self) -> bool {
        self.click + self.scroll + self.text + self.key + self.edit + self.go + self.refused > 0
    }

    fn json(&self) -> Value {
        json!({"click": self.click, "scroll": self.scroll, "text": self.text, "key": self.key,
            "edit": self.edit, "go": self.go, "refused": self.refused})
    }
}

impl Kernel {
    /// Writes the count of each finished minute's other refused hellos.
    async fn live_refused(&self, counts: Vec<(String, u32)>) {
        for (source, n) in counts {
            let mut e = failed_row(&source, Some(n), "");
            e.action = Some("live.view".into());
            self.audit.note(&e).await;
        }
    }

    /// The count of a minute's refused hellos that has ended by `now`:
    /// the supervisor runs it, with the agent port's.
    pub(crate) async fn live_sweep(&self, now: Instant) {
        self.live_refused(self.live.refused.sweep(now)).await;
    }

    /// Serves one live window on `socket`: the first message carries the
    /// grant's secret (from the window's own fragment). The larger window
    /// is the one opened with a control grant, once; nothing the window
    /// says makes it one (ADR 0077 d3).
    pub async fn live_socket(self: Arc<Self>, grant: String, mut socket: WebSocket) {
        let first = tokio::time::timeout(Duration::from_secs(10), socket.recv()).await;
        let hello: Value = match first {
            Ok(Some(Ok(Message::Text(t)))) => serde_json::from_str(&t).unwrap_or(Value::Null),
            _ => return,
        };
        let secret = hello["secret"].as_str().unwrap_or("").to_string();
        let opened = self.open_card(CORE, LIVE, &grant, &secret).await;
        let Some((o, (f, s, agent, kept))) = (match opened {
            // A control grant opens one window.
            Ok(o) if o.control && !self.use_grant(&o).await.unwrap_or(false) => None,
            Ok(o) => self.live_of(&o).await.map(|l| (o, l)),
            Err(_) => None,
        }) else {
            let _ = send(
                &mut socket,
                json!({"type": "error", "error": "This live view has expired"}),
            )
            .await;
            // A refused hello needs no grant, so anyone who reaches the
            // people's port can send one after another: a minute's first
            // is audited on its own and the rest as one count, as the
            // agent port's failed logins are (#256). Which grant it named
            // is the sender's to choose, so they are counted as one.
            let f = self.live.refused.failed(HELLOS, Instant::now());
            self.live_refused(f.counts).await;
            if f.audit_this {
                let mut e = Entry::new(Who::Person, Logged::Refused);
                e.action = Some("live.view".into());
                e.reason = Some(HELLO_REFUSED.into());
                self.audit.note(&e).await;
            }
            return;
        };
        let control = o.control;
        let owner = o.owner.clone();
        let gid = o.grant.clone();
        if let Some(a) = self.agent_of(&owner, &agent) {
            let _ = send(&mut socket, name_message(&a.shown)).await;
        }
        // Told when the session ends, from before its state is read.
        let mut ended = self.live.ended.subscribe();
        let Some(kept) = self.session_now(f, &agent, kept).await else {
            let _ = send(
                &mut socket,
                json!({"type": "error", "error": "This live view is unavailable"}),
            )
            .await;
            return;
        };
        if !kept.live {
            self.socket_over(&mut socket, &owner, &kept.id).await;
            return;
        }
        let Some(at) = self.session_at(f, &agent) else {
            return;
        };
        let Some(mut w) = s.screen.watch(&at).await else {
            // Nothing is open there any more: the session is lost.
            self.session_end(f.id, &agent, &kept.id, Why::Lost).await;
            self.socket_over(&mut socket, &owner, &kept.id).await;
            return;
        };
        let began = self.live.watch(f.id, &agent, &kept.id);
        let mut over = false;
        self.live_audit(
            Some(&owner),
            f.id,
            if control { "live.control" } else { "live.view" },
            "live view opened",
            json!({}),
        )
        .await;
        if let Some(first) = w.first.take() {
            let _ = socket.send(Message::Binary(first.into())).await;
        }
        if let (true, Some(place)) = (control, w.place.take()) {
            let _ = send(&mut socket, place_message(&place)).await;
        }
        let status = |k: &Kernel| -> Value {
            match k.live.now(f.id, &agent) {
                // Nobody drives a session the person started again
                // until they take over.
                None if k
                    .live
                    .current(f.id, &agent)
                    .is_some_and(|c| c.holder == Holder::Person) =>
                {
                    json!({"type": "status", "state": "idle"})
                }
                None => json!({"type": "status", "state": "agent"}),
                // The person's own window, or one their small view opened.
                Some(Control::Person { grant: g, from, .. })
                    if g == gid || from.as_deref() == Some(gid.as_str()) =>
                {
                    json!({"type": "status", "state": "you"})
                }
                Some(_) => json!({"type": "status", "state": "person"}),
            }
        };
        let _ = send(&mut socket, status(&self)).await;
        let mut inputs = Inputs::default();
        let mut tick = tokio::time::interval(Duration::from_secs(2));
        loop {
            tokio::select! {
                pic = w.frames.recv() => match pic {
                    Ok(p) => {
                        // A window that takes no picture in time is gone.
                        let sent = tokio::time::timeout(SEND_WAIT, socket.send(Message::Binary(p.as_ref().clone().into()))).await;
                        if !matches!(sent, Ok(Ok(()))) { break; }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                },
                mark = w.marks.recv() => match mark {
                    Ok(m) => {
                        if let Some(v) = mark_message(&m, control)
                            && !send(&mut socket, v).await { break; }
                    }
                    // A viewer that fell behind misses marks, as pictures.
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                },
                e = ended.recv() => {
                    let mine = match e {
                        Ok(id) => id == kept.id,
                        // Behind: its own end may be among those missed.
                        Err(broadcast::error::RecvError::Lagged(_)) => {
                            !self.live.is_current(f.id, &agent, &kept.id)
                        }
                        Err(_) => true,
                    };
                    if mine { over = true; break; }
                }
                _ = tick.tick() => {
                    if self.open_card(CORE, LIVE, &grant, &secret).await.is_err() { break; }
                    if !send(&mut socket, status(&self)).await { break; }
                }
                m = socket.recv() => {
                    let Some(Ok(m)) = m else { break };
                    let Message::Text(t) = m else { continue };
                    // Only the larger window acts (L-CRD-045).
                    if !control { continue; }
                    let Ok(v) = serde_json::from_str::<Value>(&t) else { continue };
                    match v["type"].as_str() {
                        Some("take") => {
                            // A takeover changes who drives: its row
                            // first, and not taken without it (ADR 0107
                            // d4).
                            let row = Self::live_row(Some(&owner), f.id, "live.take_over", "the person took over", json!({}));
                            if self.audit.write(&row).await.is_ok() {
                                // Only the live session is taken over: one
                                // that is ending has left the live ones
                                // before control is handed back.
                                if self.live.is_current(f.id, &agent, &kept.id) {
                                    self.live.take(f.id, &agent, &gid, o.opened_by.as_deref());
                                }
                            } else {
                                let _ = send(&mut socket, json!({"type": "error", "error": TAKEOVER_UNAUDITED})).await;
                            }
                        }
                        Some("give") => {
                            self.hand_back(&owner, f.id, &agent, &gid, &mut inputs, "handed back").await;
                        }
                        // The window's "Stop", as the card's: its end
                        // comes back here as every window's does.
                        Some("stop") => {
                            if self.session_stop(&owner, f.id, &agent, &kept.id).await.is_err() {
                                let _ = send(&mut socket, json!({"type": "error", "error": STOP_UNAUDITED})).await;
                            }
                            continue;
                        }
                        _ => {
                            let mine = matches!(self.live.now(f.id, &agent), Some(Control::Person { grant: g, .. }) if g == gid);
                            if let (true, Some(i)) = (mine, input_of(&v)) {
                                // A pointer's move changes nothing a window
                                // is told: no status after each.
                                let quiet = matches!(i, Input::Move { .. });
                                inputs.add(&i);
                                if let Err(why) = s.screen.input(&at, i).await {
                                    inputs.refused += 1;
                                    let _ = send(&mut socket, json!({"type": "refused", "error": why.text()})).await;
                                }
                                if quiet { continue; }
                            }
                        }
                    }
                    let _ = send(&mut socket, status(&self)).await;
                }
            }
        }
        s.screen.unwatch(&at).await;
        if let Some(began) = began {
            self.live.unwatch(f.id, &agent, began);
        }
        if control {
            self.hand_back(&owner, f.id, &agent, &gid, &mut inputs, "the window closed")
                .await;
        }
        if over {
            self.socket_over(&mut socket, &owner, &kept.id).await;
        }
    }

    /// Hands a session back from the person's window `grant`, if it has
    /// it: audited with the input's counts, and the agent's next result
    /// says so.
    async fn hand_back(
        &self,
        owner: &Owner,
        feature: &'static str,
        agent: &str,
        grant: &str,
        inputs: &mut Inputs,
        why: &str,
    ) {
        if inputs.any() {
            self.live_audit(
                Some(owner),
                feature,
                "live.input",
                "the person's input",
                inputs.json(),
            )
            .await;
            *inputs = Inputs::default();
        }
        let mine = matches!(self.live.now(feature, agent), Some(Control::Person { grant: g, .. }) if g == grant);
        if mine {
            self.screen_handed_back(feature, agent).await;
        }
        if self.live.give(feature, agent, Some(grant)) {
            self.live_audit(Some(owner), feature, "live.hand_back", why, json!({}))
                .await;
            self.session_given_back(&AgentId(agent.to_string()), feature);
        }
    }

    /// Tells `feature`'s screen that the person is handing `agent`'s
    /// session back, before control returns (specs/074 FR-006).
    async fn screen_handed_back(&self, feature: &str, agent: &str) {
        let Some(f) = self.registry.iter().find(|f| f.id == feature) else {
            return;
        };
        if let (Some(s), Some(at)) = (f.reaches.session, self.session_at(f, agent)) {
            s.screen.handed_back(&at).await;
        }
    }

    /// Test builds: the person takes over `feature`'s session of `agent`
    /// through window `grant`, as the larger window's "Take over" does.
    #[cfg(any(test, feature = "testing"))]
    pub fn take_over_for_test(&self, feature: &str, agent: &str, grant: &str) {
        self.live.take(feature, agent, grant, None);
    }

    /// Test builds: `feature`'s session of `agent` is no run's, as when
    /// the run that used it has ended, for a test that plays one run
    /// after another with all of them left in progress.
    #[cfg(any(test, feature = "testing"))]
    pub fn session_free_for_test(&self, feature: &str, agent: &str) {
        self.live
            .current
            .lock()
            .unwrap()
            .remove(&(feature.to_string(), agent.to_string()));
    }
}

#[cfg(test)]
mod tests;
