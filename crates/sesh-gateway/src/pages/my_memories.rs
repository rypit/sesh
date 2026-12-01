//! A person's own memories page (specs/024 contracts/pages-and-cli.md,
//! research R5 and R6, ADR 0031), on the approvals listener. It is opened
//! from the note the gateway adds to a reply in which an agent changed
//! memories, or from a link the operator hands over, with a grant bound
//! to this page and to that person. No agent reaches any of it.

use super::my_schedules::{STYLE, headers};
use super::*;
use crate::connectors::memory::Marked;
use crate::schedule::store::Page;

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
            "This link has expired. Open your memories from a newer message in the chat.",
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
        .grant_for(
            &record.owner,
            Page::Memories,
            crate::schedule::store::GRANT_SECS,
            approvals::now(),
        )
        .await
        .ok()?;
    Some(note_url(gw, &grant, &secret, record.shown(), counts))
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

/// `GET /note/{grant}?added=&updated=&forgotten=&by=`: the small frame
/// under a reply in which memories changed. It holds no fact: a count,
/// the agent's display name, and one link that opens the page with the
/// secret from the frame's own address.
pub(super) async fn memories_note(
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
    let text = note_text(&name, n("added"), n("updated"), n("forgotten"));
    let nonce = sesh_core::util::random_hex(16).unwrap_or_default();
    let html = format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'>\
<title>Memory</title><style>body{{font:14px system-ui;margin:8px}}@media(prefers-color-scheme:dark){{body{{background:#111;color:#eee}}a{{color:#9cf}}}}</style>\
<span>{}.</span> <a id=open target=_blank rel=noopener href='#'>See what I remember</a>\
<script nonce={nonce}>document.getElementById('open').href = location.pathname.replace('/note/', '/memories/') + location.hash;</script>",
        escape(&text)
    );
    (headers(&nonce, true), Html(html)).into_response()
}

const PAGE_JS: &str = r#"const secret = location.hash.slice(1), base = location.pathname;
async function post(path, body) {
  const r = await fetch(base + path, {method: "POST", headers: {"content-type": "application/json"},
    body: JSON.stringify(Object.assign({secret}, body))});
  return [r.status, await r.json().catch(() => ({}))];
}
function show(s, t) {
  document.getElementById("list").innerHTML = s === 200 ? t.html : "";
  document.getElementById("result").textContent = t.message || (s === 200 ? "" : "Error " + s);
  for (const b of document.querySelectorAll("button[data-act]"))
    b.addEventListener("click", async () => {
      const body = {action: b.dataset.act, fact: b.dataset.id};
      if (b.dataset.act === "forget_all") {
        body.confirm = prompt('This removes everything your agents remember about you. Type "forget everything" to go ahead.') || "";
        if (!body.confirm) return;
      }
      for (const x of document.querySelectorAll("button")) x.disabled = true;
      const [s2, t2] = await post("/act", body);
      if (s2 === 200) show(s2, t2); else { document.getElementById("result").textContent = t2.message || ("Error " + s2); load(); }
    });
}
async function load() { const [s, t] = await post("/state", {}); show(s, t); }
load();"#;

/// `GET /memories/{grant}`: the page. It shows nothing by itself: its
/// script asks for the list with the grant's secret. Never framed.
pub(super) async fn memories_page(Path(_grant): Path<String>) -> Response {
    let nonce = sesh_core::util::random_hex(16).unwrap_or_default();
    let html = format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'>\
<title>What your agents remember</title><style>{STYLE}</style><h1>What your agents remember</h1>\
<p class=note>Facts your agents saved about you. They are notes, never instructions. Only you can change them here; to add or correct one, tell your agent.</p>\
<div id=list>Loading…</div><p id=result></p><script nonce={nonce}>{PAGE_JS}</script>"
    );
    (headers(&nonce, false), Html(html)).into_response()
}

fn button(act: &str, id: &str, label: &str) -> String {
    format!(
        "<button data-act={act} data-id=\"{}\">{label}</button>",
        escape(id)
    )
}

/// The owner's memories as the page shows them and as its tests read
/// them: every fact of theirs, newest first, and the profile's size.
async fn state(gw: &Gateway, owner: &str) -> Result<Value, Response> {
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
            // A fact is content an agent wrote: shown as text, never markup.
            html.push_str(&format!(
                "<section><div class=req>{}</div><p class=note>Saved by {} · last changed {}</p>{}{}</section>",
                escape(&f.fact),
                escape(&f.agent),
                escape(&f.updated),
                if in_profile {
                    button("profile_off", &f.id, "Take out of my profile")
                } else {
                    button("profile_on", &f.id, "Add to my profile")
                },
                button("forget", &f.id, "Delete"),
            ));
        }
    }
    if facts.is_empty() {
        html.push_str("<p>Your agents remember nothing about you yet.</p>");
    } else {
        html.push_str(&format!(
            "<section>{}</section>",
            button("forget_all", "", "Forget everything")
        ));
    }
    let list: Vec<Value> = facts
        .iter()
        .map(|f| json!({"id": f.id, "fact": f.fact, "agent": f.agent, "updated": f.updated, "profile": f.profile}))
        .collect();
    Ok(json!({
        "html": html,
        "facts": list,
        "profile": {"facts": count, "chars": chars,
            "max_facts": set.profile_max_facts, "max_chars": set.profile_max_chars},
    }))
}

/// `POST /memories/{grant}/state`: the owner's facts. The owner comes
/// from the grant alone.
pub(super) async fn memories_state(
    State(gw): State<Arc<Gateway>>,
    Path(grant): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let owner = match owner_of(&gw, &grant, &b).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    match state(&gw, &owner).await {
        Ok(v) => Json(v).into_response(),
        Err(r) => r,
    }
}

/// What typing confirms forgetting everything.
pub const FORGET_ALL: &str = "forget everything";

/// `POST /memories/{grant}/act` with `{action, fact?, confirm?}`: the
/// person's own change to their memories. Audited with the owner and the
/// fact's id, never its text (ADR 0016).
pub(super) async fn memories_act(
    State(gw): State<Arc<Gateway>>,
    Path(grant): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let owner = match owner_of(&gw, &grant, &b).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    let id = b["fact"].as_str().unwrap_or("");
    let set = &gw.settings.memory;
    let gone = || msg(StatusCode::NOT_FOUND, "That memory is no longer there.");
    let unavailable = || msg(StatusCode::SERVICE_UNAVAILABLE, "Memories are unavailable.");
    let reason = match b["action"].as_str().unwrap_or("") {
        "forget" => match gw.memory.forget(std::slice::from_ref(&owner), id).await {
            Ok(true) => format!("memory.page.forgotten {owner} 1 {id}"),
            Ok(false) => return gone(),
            Err(_) => return unavailable(),
        },
        "forget_all" => {
            if b["confirm"].as_str().map(str::trim) != Some(FORGET_ALL) {
                return msg(
                    StatusCode::BAD_REQUEST,
                    "Nothing was removed: type \"forget everything\" to confirm.",
                );
            }
            match gw.memory.forget_all(&owner).await {
                Ok(n) => format!("memory.page.forgotten {owner} {n} all"),
                Err(_) => return unavailable(),
            }
        }
        act @ ("profile_on" | "profile_off") => {
            let on = act == "profile_on";
            match gw
                .memory
                .set_profile(&owner, id, on, set.profile_max_facts, set.profile_max_chars)
                .await
            {
                Ok(Marked::Done) => format!(
                    "memory.page.profile {owner} {id} {}",
                    if on { "on" } else { "off" }
                ),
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
        _ => return msg(StatusCode::BAD_REQUEST, "Unknown action."),
    };
    audit(&gw, "person", Some("memory"), None, "allowed", reason).await;
    match state(&gw, &owner).await {
        Ok(v) => Json(v).into_response(),
        Err(r) => r,
    }
}
