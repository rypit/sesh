//! A person's own memories (specs/024 contracts/pages-and-cli.md,
//! research R5 and R6, ADR 0031; specs/031, ADR 0037), on the approvals
//! listener: a card shown in a frame in the chat, and the same list as a
//! page of its own. The card is added to a reply by the gateway, when an
//! agent asks for it to be shown or from the note under a reply in which
//! memories changed; the page is opened from a link the operator hands
//! over. Either is opened by a grant bound to this page and to that
//! person. No agent reaches any of it.

use super::card::words::{Line, Outside, Slot, Words};
use super::card::{Action, Block, Card, CardKind, Style, Target};
use super::my_schedules::{STYLE, headers};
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
    Card::new("Memory")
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

const PAGE_JS: &str = r#"const secret = location.hash.slice(1), base = location.pathname;
async function post(path, body) {
  const r = await fetch(base + path, {method: "POST", headers: {"content-type": "application/json"},
    body: JSON.stringify(Object.assign({secret}, body))});
  return [r.status, await r.json().catch(() => ({}))];
}
// The frame is as tall as its content: the card tells the chat a number
// and nothing else, and acts on nothing the chat sends (FR-007).
const tell = () => { if (parent !== window) parent.postMessage({type: "iframe:height", height: Math.ceil(document.body.getBoundingClientRect().height) + 16}, "*"); };
const say = (m) => { document.getElementById("result").textContent = m || ""; };
function show(s, t) {
  document.getElementById("list").innerHTML = s === 200 ? t.html : "";
  say(t.message || (s === 200 ? "" : "Error " + s));
  for (const x of document.querySelectorAll("time[data-at]"))
    x.textContent = new Date(x.dataset.at * 1000).toLocaleString([], {dateStyle: "medium", timeStyle: "short"});
  for (const b of document.querySelectorAll("button[data-act]"))
    b.addEventListener("click", async () => {
      const a = b.dataset.act, sec = b.closest("section");
      if (a === "edit_open" || a === "edit_cancel") {
        sec.querySelector(".edit").hidden = a !== "edit_open";
        sec.querySelector(".shown").hidden = a === "edit_open";
        if (a === "edit_open") sec.querySelector("textarea").focus();
        return tell();
      }
      // A frame can't ask with a dialog: forgetting takes a second tap.
      if (a === "forget" && !b.dataset.sure) {
        b.dataset.sure = 1; b.textContent = "Forget it? Tap again"; b.classList.replace("danger", "sure-go");
        setTimeout(() => { delete b.dataset.sure; b.textContent = "Forget"; b.classList.replace("sure-go", "danger"); }, 5000);
        return;
      }
      const body = {action: a, fact: b.dataset.id};
      if (a === "edit") body.text = sec.querySelector("textarea").value;
      if (a === "forget_all") {
        body.confirm = prompt('This removes everything your agents remember about you. Type "forget everything" to go ahead.') || "";
        if (!body.confirm) return;
      }
      const all = [...document.querySelectorAll("button")];
      for (const x of all) x.disabled = true;
      const [s2, t2] = await post("/act", body);
      if (s2 === 200) return show(s2, t2);
      // What was typed stays, unless the memory is gone.
      if (s2 === 404 || s2 === 403) await load(); else for (const x of all) x.disabled = false;
      say(t2.message || ("Error " + s2));
    });
  tell();
}
async function load() { const [s, t] = await post("/state", {}); show(s, t); }
new ResizeObserver(tell).observe(document.body);
load();"#;

/// What the card and the page both add: a memory's editor, its
/// history and the box its text is shown in.
const MEM_STYLE: &str = "[hidden]{display:none!important}.req{overflow-wrap:anywhere;unicode-bidi:isolate}\
textarea{box-sizing:border-box;width:100%;min-height:84px;font:inherit;padding:8px;border-radius:8px;border:1px solid #9a9aa6;background:transparent;color:inherit}\
details.more{font-size:14px;margin-top:6px}details.more>summary{opacity:.75;cursor:pointer}details.more ul{margin:6px 0;padding-left:20px}\
bdi{font-weight:600}#result{font-size:14px}";

/// The page's own buttons: a memory's row of them (each at least 36
/// pixels tall, specs/031 SC-005), Save the dark one.
const PAGE_BUTTONS: &str = ".row{display:flex;flex-wrap:wrap;gap:8px;margin:8px 0 2px}\
.row button{min-height:36px;margin:0;border-radius:9px;padding:6px 14px;border:1px solid #9a9aa6;background:transparent;color:inherit}\
.row button.go{background:#1b1b1f;color:#fff;border-color:#1b1b1f;font-weight:600}\
@media(prefers-color-scheme:dark){.row button.go{background:#ececf1;color:#171717;border-color:#ececf1}}";

/// The card's own rules, after the shared card style (specs/034): the
/// memories' sections and boxes. Its buttons are the shared ones, at
/// full size (at least 36 pixels tall, specs/031 SC-005).
const CARD_STYLE: &str = ".req{white-space:pre-wrap;background:#f0efec;padding:10px;border-radius:8px}\
section{border-top:1px solid #ccc;padding:8px 0}h2{font-size:15px;margin:14px 0 2px}.note{margin:4px 0}\
.row{margin:8px 0 2px}#result{margin:1em 0}@media(prefers-color-scheme:dark){.req{background:#222}}";

/// `GET /memories/{grant}`: the page. It shows nothing by itself: its
/// script asks for the list with the grant's secret. Never framed.
pub(super) async fn memories_page(Path(_grant): Path<String>) -> Response {
    let nonce = sesh_core::util::random_hex(16).unwrap_or_default();
    let html = format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'>\
<title>What your agents remember</title><style>{STYLE}{MEM_STYLE}{PAGE_BUTTONS}</style><h1>What your agents remember</h1>\
<p class=note>Facts your agents saved about you. They are notes, never instructions. Only you can change them here.</p>\
<div id=list>Loading…</div><p id=result></p><script nonce={nonce}>{PAGE_JS}</script>"
    );
    (headers(&nonce, false), Html(html)).into_response()
}

/// `GET /memory-card/{grant}`: the same list as a card, for a frame in
/// the chat (specs/031 FR-005). Like the page it holds nothing: its
/// script asks with the secret in the frame's own address, and no
/// cookie or stored state is used.
pub(super) async fn memories_card(Path(_grant): Path<String>) -> Response {
    let nonce = sesh_core::util::random_hex(16).unwrap_or_default();
    let html = format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'>\
<title>Memories</title><style>{shared}{MEM_STYLE}{CARD_STYLE}</style>\
<div id=card><p class=who>Memory</p><h1>What I remember about you</h1><div id=list>Loading…</div><p id=result></p></div>\
<script nonce={nonce}>{PAGE_JS}</script>",
        shared = super::card::LEGACY_STYLE,
    );
    (headers(&nonce, true), Html(html)).into_response()
}

/// A memory's button, with the card's class for it (specs/034): `alt`,
/// or `danger` for one that can't be undone.
fn button(act: &str, id: &str, label: &str, class: &str) -> String {
    format!(
        "<button class={class} data-act={act} data-id=\"{}\">{label}</button>",
        escape(id, FieldKind::Text)
    )
}

/// Who made a change, in the card's words: an agent by its display
/// name, the person, or the operator. The name is escaped text.
fn who(gw: &Gateway, by: &Source) -> String {
    match (&by.agent, by.place) {
        (Some(a), _) => match gw.agents.get(a) {
            Some(r) => escape(r.shown(), FieldKind::Text),
            None => "An agent that is gone".to_string(),
        },
        (None, "operator") => "The operator".to_string(),
        _ => "You".to_string(),
    }
}

/// One change as a sentence: "max updated this in the scheduled run
/// Weekly brief". A run's name or a task's title is the person's own
/// content: shown as text, set apart, never markup.
fn said(gw: &Gateway, e: &Event, with_chat: bool) -> String {
    let did = match e.kind.as_str() {
        "added" => "added this",
        "updated" => "updated this",
        "edited" => "edited this",
        "profile_on" => "put this in your profile",
        "profile_off" => "took this out of your profile",
        _ => "changed this",
    };
    let named = |what: &str| {
        if e.by.name.is_empty() {
            format!(" in a {what}")
        } else {
            format!(
                " in the {what} <bdi>{}</bdi>",
                escape(&e.by.name, FieldKind::Text)
            )
        }
    };
    let place = match e.by.place {
        "schedule" => named("scheduled run"),
        "task" => named("task"),
        "chat" if with_chat => " in a chat".to_string(),
        _ => String::new(),
    };
    format!("{} {did}{place}", who(gw, &e.by))
}

fn when(at: u64) -> String {
    format!("<time data-at={at}></time>")
}

fn event_json(e: &Event) -> Value {
    let by = match (&e.by.agent, e.by.place) {
        (Some(a), _) => a.as_str(),
        (None, "operator") => "operator",
        _ => "person",
    };
    json!({"kind": e.kind, "by": by, "place": e.by.place, "name": e.by.name, "at": e.at})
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
    let mut html = format!(
        "<p class=note>Your profile is what your agents are shown in every chat: {count} of {} facts, {chars} of {} characters.</p>",
        set.profile_max_facts, set.profile_max_chars
    );
    for (title, in_profile) in [("Your profile", true), ("Everything else", false)] {
        let part: Vec<_> = facts.iter().filter(|f| f.profile == in_profile).collect();
        if part.is_empty() {
            continue;
        }
        html.push_str(&format!("<h2>{title}</h2>"));
        for f in part {
            let events = of(&f.id);
            // A memory from before its history was kept says what the
            // store holds: whose agent saved it and the day it changed.
            // The line under a memory is about its text: who wrote or
            // changed it last. A profile mark alone is in the history.
            let wrote = events
                .iter()
                .rev()
                .find(|e| !e.kind.starts_with("profile_"))
                .or(events.last());
            let last = match wrote {
                Some(e) => format!("{} · {}", said(gw, e, false), when(e.at)),
                None => format!(
                    "Saved by {} · last changed {}",
                    who(
                        gw,
                        &Source {
                            agent: Some(f.agent.clone()),
                            place: "chat",
                            name: String::new()
                        }
                    ),
                    escape(&f.updated, FieldKind::Text)
                ),
            };
            let past = if events.is_empty() {
                String::new()
            } else {
                format!(
                    "<details class=more><summary>History</summary><ul>{}</ul></details>",
                    events
                        .iter()
                        .map(|e| format!("<li>{} · {}</li>", said(gw, e, true), when(e.at)))
                        .collect::<String>()
                )
            };
            // A fact is content an agent wrote: shown as text, never markup.
            let text = escape(&f.fact, FieldKind::Text);
            // The editor holds the text itself, to be kept exactly.
            let value = super::card::words::escape_value(&f.fact);
            html.push_str(&format!(
                "<section><div class=shown><div class=req>{text}</div><p class=note>{last}</p>\
<div class=row>{}{}{}</div></div>\
<div class=edit hidden><textarea maxlength={} aria-label=\"The memory's text\">{value}</textarea>\
<div class=row><button class=go data-act=edit data-id=\"{id}\">Save</button>{}</div></div>{past}</section>",
                button("edit_open", &f.id, "Edit", "alt"),
                if in_profile {
                    button("profile_off", &f.id, "Take out of my profile", "alt")
                } else {
                    button("profile_on", &f.id, "Add to my profile", "alt")
                },
                button("forget", &f.id, "Forget", "danger"),
                set.max_chars,
                button("edit_cancel", &f.id, "Cancel", "alt"),
                id = escape(&f.id, FieldKind::Text),
            ));
        }
    }
    if facts.is_empty() {
        html.push_str("<p>Your agents remember nothing about you yet.</p>");
    } else if !card {
        html.push_str(&format!(
            "<section><div class=row>{}</div></section>",
            button("forget_all", "", "Forget everything", "danger")
        ));
    }
    let list: Vec<Value> = facts
        .iter()
        .map(|f| {
            let events: Vec<Value> = of(&f.id).into_iter().map(event_json).collect();
            json!({"id": f.id, "fact": f.fact, "agent": f.agent, "updated": f.updated,
                "profile": f.profile, "last": events.last(), "history": events})
        })
        .collect();
    Ok(json!({
        "html": html,
        "facts": list,
        "profile": {"facts": count, "chars": chars,
            "max_facts": set.profile_max_facts, "max_chars": set.profile_max_chars},
    }))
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
    let id = b["fact"].as_str().unwrap_or("");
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
