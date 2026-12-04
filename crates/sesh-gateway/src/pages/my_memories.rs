//! A person's own memories (specs/024 contracts/pages-and-cli.md,
//! research R5 and R6, ADR 0031; specs/031, ADR 0037), on the approvals
//! listener: a card shown in a frame in the chat, and the same list as a
//! page of its own. The card is added to a reply by the gateway, when an
//! agent asks for it to be shown or from the note under a reply in which
//! memories changed; the page is opened from a link the operator hands
//! over. Either is opened by a grant bound to this page and to that
//! person. No agent reaches any of it.

use super::card::words::{Line, OUTSIDE_MAX, Outside, Piece, Slot, Time, TimeStyle, Words};
use super::card::{Action, Block, Card, CardKind, Field, Input, RowId, Style, Target};
use super::*;
use crate::connectors::memory::{Edited, Event, Marked, Source};
use crate::schedule::store::Page;

/// How long a card's grant lasts (specs/031): a page with buttons,
/// shown in the chat, gets an hour.
pub const CARD_SECS: u64 = 3600;

/// The grant's owner, or the one answer every bad grant gets: a wrong
/// secret, an expired grant and a grant for another page alike.
async fn owner_of(gw: &Gateway, grant: &str, b: &Value) -> Result<String, Response> {
    let secret = b["secret"].as_str().unwrap_or("");
    match gw
        .schedules
        .grant_owner_for(grant, secret, Page::Memories, approvals::now())
        .await
    {
        Ok(Some(owner)) => Ok(owner),
        Ok(None) => Err(msg(
            StatusCode::FORBIDDEN,
            "This link has expired. Ask your agent to show your memories again.",
        )),
        Err(_) => Err(msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Memories are unavailable.",
        )),
    }
}

/// "saved 2 memories", "updated 1 memory", "forgot 1 memory": the parts
/// of a note with a count above zero.
pub fn note_text(name: &str, added: u64, updated: u64, forgotten: u64) -> String {
    let part = |verb: &str, n: u64| {
        (n > 0).then(|| format!("{verb} {n} {}", if n == 1 { "memory" } else { "memories" }))
    };
    let parts: Vec<String> = [
        part("saved", added),
        part("updated", updated),
        part("forgot", forgotten),
    ]
    .into_iter()
    .flatten()
    .collect();
    if parts.is_empty() {
        format!("{name} changed no memories")
    } else {
        format!("{name} {}", parts.join(", "))
    }
}

/// The note's address, as the relay adds it to a reply: the frame, the
/// counts (shown, never trusted) and the grant's secret in the fragment.
pub fn note_url(
    gw: &Gateway,
    grant: &str,
    secret: &str,
    name: &str,
    counts: (u64, u64, u64),
) -> String {
    let by: String = url::form_urlencoded::byte_serialize(name.as_bytes()).collect();
    format!(
        "{}/note/{grant}?added={}&updated={}&forgotten={}&by={by}#{secret}",
        gw.settings.approvals_base_url.trim_end_matches('/'),
        counts.0,
        counts.1,
        counts.2,
    )
}

/// The note for a reply of agent `agent` in which memories changed
/// (`counts`: added, updated, forgotten): a new grant for its owner's
/// memories page, in the frame's address. `None` when nothing changed,
/// the agent is gone or the grant can't be made. It goes on a message as
/// an embed, never in its text: text reaches the model on the next turn,
/// embeds don't (specs/024 R5).
pub async fn note_for(gw: &Gateway, agent: &str, counts: (u64, u64, u64)) -> Option<String> {
    if counts == (0, 0, 0) {
        return None;
    }
    let record = gw.agents.get(agent)?;
    let (grant, secret) = gw
        .schedules
        .grant_for(&record.owner, Page::Memories, CARD_SECS, approvals::now())
        .await
        .ok()?;
    Some(note_url(gw, &grant, &secret, record.shown(), counts))
}

/// The card's address for agent `agent`'s owner, as the relay adds it
/// to a reply in which the agent asked for the memories to be shown
/// (specs/031 FR-008): a new grant, its secret in the fragment.
pub async fn card_for(gw: &Gateway, agent: &str) -> Option<String> {
    let record = gw.agents.get(agent)?;
    let (grant, secret) = gw
        .schedules
        .grant_for(&record.owner, Page::Memories, CARD_SECS, approvals::now())
        .await
        .ok()?;
    Some(format!(
        "{}/memory-card/{grant}#{secret}",
        gw.settings.approvals_base_url.trim_end_matches('/')
    ))
}

/// One more change in a turn's count of (added, updated, forgotten).
pub fn count(counts: &mut (u64, u64, u64), change: crate::connectors::memory::Change) {
    use crate::connectors::memory::Change;
    match change {
        Change::Added => counts.0 += 1,
        Change::Updated => counts.1 += 1,
        Change::Forgotten => counts.2 += 1,
    }
}

/// `GET /note/{grant}?added=&updated=&forgotten=&by=`: the small card
/// under a reply in which memories changed (specs/034 FR-012). Its
/// shell; the card script asks `/state` with the address's query.
pub(super) async fn memories_note(Path(_grant): Path<String>) -> Response {
    super::card::page(CardKind::Note, "Memory")
}

/// `POST /note/{grant}/state?added=&updated=&forgotten=&by=`: the note,
/// drawn on the model. It holds no fact: a count, the agent's display
/// name from the query (shown, never trusted: outside text), and one
/// button that puts the memory card in this frame's place (specs/031
/// FR-009), with the secret from the frame's own address. Like the note
/// it needs no grant to show: nothing on it is the person's.
pub(super) async fn memories_note_state(
    Path(_grant): Path<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let n = |k: &str| {
        q.get(k)
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0)
            .min(999)
    };
    let name: String = q
        .get("by")
        .map(|b| b.chars().filter(|c| !c.is_control()).take(64).collect())
        .filter(|b: &String| !b.trim().is_empty())
        .unwrap_or_else(|| sesh_core::identity::DEFAULT_DISPLAY_NAME.to_string());
    let card = note_card(&name, (n("added"), n("updated"), n("forgotten")));
    Json(json!({"html": super::card::render::card(&card)})).into_response()
}

/// The note as a card: `name`'s counts in the gateway's words, as
/// `note_text` says them, and the button to the memory card.
pub(super) fn note_card(name: &str, (added, updated, forgotten): (u64, u64, u64)) -> Card {
    let mut line = Line::from(Outside::new(name, 64));
    let mut none = true;
    for (n, one, many) in [
        (added, " saved {} memory", " saved {} memories"),
        (updated, " updated {} memory", " updated {} memories"),
        (forgotten, " forgot {} memory", " forgot {} memories"),
    ] {
        if n == 0 {
            continue;
        }
        if !none {
            line = line.then(",");
        }
        none = false;
        let n = i64::try_from(n).unwrap_or(i64::MAX);
        line = line.then(Words::fill(
            if n == 1 { one } else { many },
            vec![Slot::Num(n)],
        ));
    }
    if none {
        line = line.then(" changed no memories");
    }
    Card::new(CardKind::Note, "Memory")
        .with(Block::Note(line.then(".")))
        .with(Block::Buttons {
            actions: vec![Action {
                verb: "open",
                label: Words::new("See what I remember"),
                style: Style::Small,
                target: Target::Replace {
                    path: "",
                    kind: CardKind::Memory,
                },
            }],
            expires: None,
        })
}

/// `GET /memories/{grant}`: the page. It shows nothing by itself: the
/// card script asks for it with the grant's secret. Never framed. It
/// takes the card's blocks (specs/035), so a rule stays in one place.
pub(super) async fn memories_page(Path(_grant): Path<String>) -> Response {
    super::card::full_page(CardKind::Memory, "Memory")
}

/// `GET /memory-card/{grant}`: the same list as a card, for a frame in
/// the chat (specs/031 FR-005). Like the page it holds nothing: the card
/// script asks with the secret in the frame's own address, and no
/// cookie or stored state is used.
pub(super) async fn memories_card(Path(_grant): Path<String>) -> Response {
    super::card::page(CardKind::Memory, "Memory")
}

/// Who made a change, in the card's words: an agent by its display
/// name (outside text), the person, or the operator. `names` gives an
/// agent's display name from its id.
pub(super) type Names<'n> = &'n dyn Fn(&str) -> Option<String>;

fn who(names: Names, by: &Source) -> Piece {
    match (&by.agent, by.place) {
        (Some(a), _) => match names(a) {
            Some(r) => Outside::new(&r, 100).into(),
            None => "An agent that is gone".into(),
        },
        (None, "operator") => "The operator".into(),
        _ => "You".into(),
    }
}

/// One change as a sentence: "max updated this in the scheduled run
/// Weekly brief". A run's name or a task's title is the person's own
/// content: outside text.
fn said(names: Names, e: &Event, with_chat: bool) -> Line {
    let did = match e.kind.as_str() {
        "added" => " added this",
        "updated" => " updated this",
        "edited" => " edited this",
        "profile_on" => " put this in your profile",
        "profile_off" => " took this out of your profile",
        _ => " changed this",
    };
    let line = Line::from(who(names, &e.by)).then(did);
    let named = |line: Line, a: &'static str, the: &'static str| {
        if e.by.name.is_empty() {
            line.then(a)
        } else {
            line.then(the).then(Outside::new(&e.by.name, 200))
        }
    };
    match e.by.place {
        "schedule" => named(line, " in a scheduled run", " in the scheduled run "),
        "task" => named(line, " in a task", " in the task "),
        "chat" if with_chat => line.then(" in a chat"),
        _ => line,
    }
}

/// " · " and when, in the person's own language.
fn when(at: u64) -> Words {
    Words::fill(
        " · {}",
        vec![Slot::Time(Time::new(
            i64::try_from(at).unwrap_or(i64::MAX),
            TimeStyle::DateTime,
        ))],
    )
}

fn event_json(e: &Event) -> Value {
    let by = match (&e.by.agent, e.by.place) {
        (Some(a), _) => a.as_str(),
        (None, "operator") => "operator",
        _ => "person",
    };
    json!({"kind": e.kind, "by": by, "place": e.by.place, "name": e.by.name, "at": e.at})
}

/// A memory's button: small text, secondary.
fn alt(verb: &'static str, label: &'static str, target: Target) -> Action {
    Action {
        verb,
        label: Words::new(label),
        style: Style::Alt,
        target,
    }
}

const ACT: Target = Target::Post {
    path: "act",
    collect: &[],
};

/// One memory: its text, who changed it last, its buttons and its
/// history; and, a tap away in its place, its editor.
fn memory(
    names: Names,
    f: &crate::connectors::memory::Fact,
    events: &[&Event],
    max: usize,
) -> Block {
    // A memory from before its history was kept says what the store
    // holds: whose agent saved it and the day it changed. The line under
    // a memory is about its text: who wrote or changed it last. A
    // profile mark alone is in the history.
    let wrote = events
        .iter()
        .rev()
        .find(|e| !e.kind.starts_with("profile_"))
        .or(events.last());
    let last = match wrote {
        Some(e) => said(names, e, false).then(when(e.at)),
        None => Line::from("Saved by ")
            .then(who(
                names,
                &Source {
                    agent: Some(f.agent.clone()),
                    place: "chat",
                    name: String::new(),
                },
            ))
            .then(" · last changed ")
            .then(Outside::new(&f.updated, 40)),
    };
    let mut blocks = vec![
        // A fact is content an agent wrote: outside text, never markup.
        Block::Quote(Outside::lines(&f.fact, OUTSIDE_MAX)),
        Block::Note(last),
        Block::Buttons {
            actions: vec![
                alt("edit_open", "Edit", Target::Toggle),
                if f.profile {
                    alt("profile_off", "Take out of my profile", ACT)
                } else {
                    alt("profile_on", "Add to my profile", ACT)
                },
                Action {
                    verb: "forget",
                    label: Words::new("Forget"),
                    style: Style::Danger {
                        ask: Words::new("Forget it?"),
                        go: Words::new("Forget"),
                        keep: Words::new("Keep"),
                    },
                    target: ACT,
                },
            ],
            expires: None,
        },
    ];
    if !events.is_empty() {
        blocks.push(Block::Details {
            key: "history",
            summary: Words::new("History"),
            open: false,
            blocks: vec![Block::Steps(
                events
                    .iter()
                    .map(|e| said(names, e, true).then(when(e.at)))
                    .collect(),
            )],
        });
    }
    Block::Group {
        id: RowId::new(&f.id),
        blocks,
        edit: vec![
            // The editor holds the text itself, kept exactly.
            Block::Form(vec![Field {
                id: "text",
                label: Words::new("The memory's text"),
                input: Input::TextArea {
                    value: Some(Outside::lines(&f.fact, OUTSIDE_MAX)),
                    max: u32::try_from(max).unwrap_or(u32::MAX),
                },
            }]),
            Block::Buttons {
                actions: vec![
                    Action {
                        verb: "edit",
                        label: Words::new("Save"),
                        style: Style::Main,
                        target: Target::Post {
                            path: "act",
                            collect: &["text"],
                        },
                    },
                    alt("edit_cancel", "Cancel", Target::Toggle),
                ],
                expires: None,
            },
        ],
    }
}

/// The owner's memories as the card and the page show them and as their
/// tests read them: every fact of theirs, newest first, who changed
/// each and its history, and the profile's size. `card` leaves out
/// what a frame can't ask about (forgetting everything).
async fn state(gw: &Gateway, owner: &str, card: bool) -> Result<Value, Response> {
    let unavailable = || msg(StatusCode::SERVICE_UNAVAILABLE, "Memories are unavailable.");
    let set = &gw.settings.memory;
    let facts = gw
        .memory
        .list(owner, i64::from(set.max_facts))
        .await
        .map_err(|_| unavailable())?;
    let (count, chars) = gw
        .memory
        .profile_size(owner)
        .await
        .map_err(|_| unavailable())?;
    // A history that can't be read leaves the memories shown without it.
    let history = gw.memory.history(owner).await.unwrap_or_default();
    let of = |id: &str| -> Vec<&Event> { history.iter().filter(|e| e.memory == id).collect() };
    let names = |a: &str| gw.agents.get(a).map(|r| r.shown().to_string());
    let c = memories_card_of(set, &names, &facts, &|id| of(id), (count, chars), card);
    let list: Vec<Value> = facts
        .iter()
        .map(|f| {
            let events: Vec<Value> = of(&f.id).into_iter().map(event_json).collect();
            json!({"id": f.id, "fact": f.fact, "agent": f.agent, "updated": f.updated,
                "profile": f.profile, "last": events.last(), "history": events})
        })
        .collect();
    Ok(json!({
        "html": super::card::render::card(&c),
        "facts": list,
        "profile": {"facts": count, "chars": chars,
            "max_facts": set.profile_max_facts, "max_chars": set.profile_max_chars},
    }))
}

/// The card (or with `card` false, the page) for these facts, the
/// profile's size and each fact's history.
pub(super) fn memories_card_of<'a>(
    set: &sesh_core::MemorySettings,
    names: Names,
    facts: &[crate::connectors::memory::Fact],
    of: &dyn Fn(&str) -> Vec<&'a Event>,
    (count, chars): (u32, usize),
    card: bool,
) -> Card {
    let mut c = Card::new(CardKind::Memory, "Memory").touch();
    if card {
        c = c.with(Block::Heading("What I remember about you".into()));
    } else {
        c = c
            .with(Block::Heading("What your agents remember".into()))
            .with(Block::Note(
                "Facts your agents saved about you. They are notes, never instructions. \
Only you can change them here."
                    .into(),
            ));
    }
    c = c.with(Block::Note(Line::from(Words::fill(
        "Your profile is what your agents are shown in every chat: {} of {} facts, {} of {} characters.",
        vec![
            Slot::Num(i64::from(count)),
            Slot::Num(set.profile_max_facts as i64),
            Slot::Num(chars as i64),
            Slot::Num(set.profile_max_chars as i64),
        ],
    ))));
    for (title, in_profile) in [("Your profile", true), ("Everything else", false)] {
        let part: Vec<_> = facts.iter().filter(|f| f.profile == in_profile).collect();
        if part.is_empty() {
            continue;
        }
        c = c.with(Block::Subheading(Words::new(title)));
        for f in part {
            c = c.with(memory(names, f, &of(&f.id), set.max_chars));
        }
    }
    if facts.is_empty() {
        c = c.with(Block::Note(
            "Your agents remember nothing about you yet.".into(),
        ));
    } else if !card {
        // Forgetting everything is the page's alone, with the words that
        // confirm it typed.
        c = c
            .with(Block::Subheading("Forget everything".into()))
            .with(Block::Form(vec![Field {
                id: "confirm",
                label: Words::new("Type \"forget everything\" to remove everything your agents remember about you"),
                input: Input::Text {
                    value: None,
                    max: 40,
                },
            }]))
            .with(Block::Buttons {
                actions: vec![Action {
                    verb: "forget_all",
                    label: Words::new("Forget everything"),
                    style: Style::Danger {
                        ask: Words::new("Forget everything? This can't be undone."),
                        go: Words::new("Forget everything"),
                        keep: Words::new("Keep"),
                    },
                    target: Target::Post {
                        path: "act",
                        collect: &["confirm"],
                    },
                }],
                expires: None,
            });
    }
    c
}

/// `POST /memories/{grant}/state` and `/memory-card/{grant}/state`: the
/// owner's facts. The owner comes from the grant alone.
pub(super) async fn memories_state(
    State(gw): State<Arc<Gateway>>,
    uri: axum::http::Uri,
    Path(grant): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let owner = match owner_of(&gw, &grant, &b).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    match state(&gw, &owner, is_card(&uri)).await {
        Ok(v) => Json(v).into_response(),
        Err(r) => r,
    }
}

fn is_card(uri: &axum::http::Uri) -> bool {
    uri.path().starts_with("/memory-card/")
}

/// What typing confirms forgetting everything.
pub const FORGET_ALL: &str = "forget everything";

/// `POST /memories/{grant}/act` and `/memory-card/{grant}/act` with
/// `{action, fact?, text?, confirm?}`: the person's own change to their
/// memories. It is audited before it is made (specs/031 FR-014), with
/// the owner and the fact's id, never its text (ADR 0016).
pub(super) async fn memories_act(
    State(gw): State<Arc<Gateway>>,
    uri: axum::http::Uri,
    Path(grant): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let owner = match owner_of(&gw, &grant, &b).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    let card = is_card(&uri);
    // The card script sends the memory's group's `id` (specs/035).
    let id = b["fact"].as_str().or(b["id"].as_str()).unwrap_or("");
    let set = &gw.settings.memory;
    let gone = || msg(StatusCode::NOT_FOUND, "That memory is no longer there.");
    let unavailable = || msg(StatusCode::SERVICE_UNAVAILABLE, "Memories are unavailable.");
    let action = b["action"].as_str().unwrap_or("");
    // An id is a uuid: nothing else is written to the audit log.
    let plain = id.len() <= 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    let reason = match action {
        "forget" | "edit" | "profile_on" | "profile_off" if !plain || id.is_empty() => {
            return gone();
        }
        "forget" => format!("memory.page.forgotten {owner} 1 {id}"),
        "edit" => format!("memory.page.edited {owner} {id}"),
        "profile_on" => format!("memory.page.profile {owner} {id} on"),
        "profile_off" => format!("memory.page.profile {owner} {id} off"),
        // Forgetting everything is the page's alone: a frame can't ask
        // for the words that confirm it.
        "forget_all" if !card => {
            if b["confirm"].as_str().map(str::trim) != Some(FORGET_ALL) {
                return msg(
                    StatusCode::BAD_REQUEST,
                    "Nothing was removed: type \"forget everything\" to confirm.",
                );
            }
            format!("memory.page.forgotten {owner} all")
        }
        _ => return msg(StatusCode::BAD_REQUEST, "Unknown action."),
    };
    if !audit(&gw, "person", Some("memory"), None, "allowed", reason).await {
        return unavailable();
    }
    let by = Source::person();
    let mut said = None;
    match action {
        "forget" => match crate::connectors::memory::forget(&gw, &owner, id).await {
            Ok(true) => {}
            Ok(false) => return gone(),
            Err(_) => return unavailable(),
        },
        "forget_all" => {
            if crate::connectors::memory::forget_all(&gw, &owner)
                .await
                .is_err()
            {
                return unavailable();
            }
        }
        "edit" => {
            let text = b["text"].as_str().unwrap_or("");
            match crate::connectors::memory::edit(&gw, &owner, id, text).await {
                Ok(Edited::Done { left_profile }) => {
                    if left_profile {
                        said = Some(
                            "Saved. It no longer fits your profile, so it was taken out of it.",
                        );
                    }
                }
                Ok(Edited::Merged) => {
                    said = Some(
                        "Another memory already said that, so the two are one now: the other was kept.",
                    );
                }
                Ok(Edited::BadText) => {
                    return msg(
                        StatusCode::BAD_REQUEST,
                        &format!(
                            "Nothing changed: a memory is 1 to {} characters.",
                            set.max_chars
                        ),
                    );
                }
                Ok(Edited::NoSuchFact) => return gone(),
                Err(_) => return unavailable(),
            }
        }
        _ => {
            let on = action == "profile_on";
            match crate::connectors::memory::set_profile(&gw, &owner, id, on, &by).await {
                Ok(Marked::Done) => {}
                Ok(Marked::Full) => {
                    return msg(
                        StatusCode::CONFLICT,
                        &format!(
                            "Your profile is full: it holds at most {} facts and {} characters. Take one out first.",
                            set.profile_max_facts, set.profile_max_chars
                        ),
                    );
                }
                Ok(Marked::NoSuchFact) => return gone(),
                Err(_) => return unavailable(),
            }
        }
    }
    match state(&gw, &owner, card).await {
        Ok(mut v) => {
            if let Some(m) = said {
                v["message"] = json!(m);
            }
            Json(v).into_response()
        }
        Err(r) => r,
    }
}
