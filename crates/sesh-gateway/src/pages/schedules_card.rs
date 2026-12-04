//! The schedules and tasks card (specs/034, ADR 0040), on the approvals
//! listener: a person's schedules and long tasks, with the controls the
//! schedules page has, in a frame in the chat. It is opened by the same
//! grant as the page (`Page::Schedules`, 30 days), bound to that person,
//! its secret in the frame's address fragment. Every change goes through
//! the page's own handlers (`my_schedules.rs`), which the card reaches at
//! its own address because its calls come from a frame with no origin.
//! Its words and rules are the page's: nothing here decides what a state
//! is called or which button is offered.

use super::my_schedules::{
    ACTIVITY_NOTE, activity, last_run, owner_of, posts_to, schedule_actions, schedule_state,
    settings_html, state_and_status, task_actions, task_state, task_steps,
};
use super::*;
use crate::schedule::store::{GRANT_SECS, Page, Schedule};
use crate::task::store::LongTask;

/// What a card that can't be opened says: one answer for a wrong or
/// expired grant and for another page's.
pub const GONE: &str =
    "This card expired. Ask your agent to show your schedules, or open a newer message.";

/// What the card shows first: a schedule, a task, or everything. The id
/// is only a hint: the card looks it up as the grant's owner.
pub enum Focus<'a> {
    All,
    Schedule(&'a str),
    Task(&'a str),
}

impl Focus<'_> {
    /// What names the card shown with this focus among a message's
    /// embeds (specs/034 FR-017): its focus, which no other card's
    /// address has. `None` with no focus.
    pub fn mark(&self) -> Option<String> {
        match self {
            Focus::All => None,
            Focus::Schedule(s) => Some(format!("{}#", focus_query("s", s))),
            Focus::Task(t) => Some(format!("{}#", focus_query("t", t))),
        }
    }
}

/// `?k=v`, `v` encoded.
fn focus_query(k: &str, v: &str) -> String {
    let v: String = url::form_urlencoded::byte_serialize(v.as_bytes()).collect();
    format!("?{k}={v}")
}

/// A new grant for `owner`'s schedules: its id and secret.
async fn grant(gw: &Gateway, owner: &str) -> Option<(String, String)> {
    gw.schedules
        .grant_for(owner, Page::Schedules, GRANT_SECS, approvals::now())
        .await
        .ok()
}

fn base(gw: &Gateway) -> &str {
    gw.settings.approvals_base_url.trim_end_matches('/')
}

/// The card's address for `owner`, showing `focus` first, with a new
/// grant. It goes on a message as an embed, never in its text: text
/// reaches the model when the person replies, embeds don't.
pub async fn schedules_card(gw: &Gateway, owner: &str, focus: Focus<'_>) -> Option<String> {
    let (id, secret) = grant(gw, owner).await?;
    let focus = match focus {
        Focus::All => String::new(),
        Focus::Schedule(s) => focus_query("s", s),
        Focus::Task(t) => focus_query("t", t),
    };
    Some(format!("{}/schedules-card/{id}{focus}#{secret}", base(gw)))
}

/// The login card of `owner`'s task `task` that waits for a site login
/// (specs/023 FR-016, specs/033), with a new grant.
pub async fn task_login_card(gw: &Gateway, owner: &str, task: &str) -> Option<String> {
    let (id, secret) = grant(gw, owner).await?;
    Some(format!("{}/task-login/{id}/{task}#{secret}", base(gw)))
}

/// `GET /schedules-card/{grant}` and, for the frames already in people's
/// chats, `GET /frame/{grant}`: the card's shell. It holds nothing: its
/// script asks with the secret in the frame's own address.
pub(super) async fn schedules_card_page(Path(_grant): Path<String>) -> Response {
    super::card::legacy_shell("Schedules and tasks", STYLE, JS)
}

/// The card's own rules, after the shared ones: its control rows, the
/// request's box, the folded sections and the settings' fields, all
/// within 358 pixels.
const STYLE: &str = "#card [hidden]{display:none!important}\
h2{font-size:13px;font-weight:600;opacity:.75;margin:18px 0 0}h3{font-size:14px;margin:6px 0 2px;overflow-wrap:anywhere}\
.ctl .sp,.ctl .sure{display:flex;flex-wrap:wrap;gap:8px;align-items:center;margin:12px 0 2px}\
.item>div:first-child{flex:1 1 150px;min-width:0;overflow-wrap:anywhere}\
.req{white-space:pre-wrap;overflow-wrap:anywhere;background:#f0efec;padding:8px 10px;border-radius:8px;margin:8px 0}\
details .row{margin:8px 0 2px}section{border-top:1px solid #8883;padding:6px 0}\
ol{padding-left:20px;margin:4px 0}li{overflow-wrap:anywhere}label{display:inline-block;margin:2px 0}\
input{font:inherit;padding:3px 6px;border-radius:6px;border:1px solid #9a9aa6;background:transparent;color:inherit;max-width:100%}\
input[type=number]{width:5em}@media(prefers-color-scheme:dark){.req{background:#222}}";

/// A cancel or a delete takes a second tap, in place (a frame can't ask
/// with a dialog). "Add the login" puts the task's login card in this
/// frame's place. After any change the card is drawn again.
const JS: &str = r#"const grant = location.pathname.split("/")[2], secret = location.hash.slice(1);
const base = "/schedules-card/" + grant, q = new URLSearchParams(location.search);
const focus = {schedule: q.get("s") || undefined, task: q.get("t") || undefined};
function show(s, t, said) {
  const open = [...document.querySelectorAll("details[open]")].map(d => d.dataset.k);
  document.getElementById("body").innerHTML = s === 200 ? (t.html || "") : "";
  say(said || (s === 200 ? "" : (t.message || ("Error " + s))));
  for (const d of document.querySelectorAll("details")) {
    if (open.includes(d.dataset.k)) d.open = true;
    d.addEventListener("toggle", tell);
  }
  for (const b of document.querySelectorAll("button")) b.addEventListener("click", () => click(b));
  tell();
}
async function load(said) {
  const [s, t] = await post(base + "/state", Object.assign({secret}, focus));
  show(s, t, said);
}
async function click(b) {
  const box = b.closest(".item, .ctl");
  if (b.hasAttribute("data-ask") || b.hasAttribute("data-keep")) {
    const ask = b.hasAttribute("data-ask");
    box.querySelector(".sp").hidden = ask; box.querySelector(".sure").hidden = !ask;
    return tell();
  }
  if (b.hasAttribute("data-login")) {
    location.replace("/task-login/" + grant + "/" + encodeURIComponent(b.dataset.id) + location.hash);
    return;
  }
  for (const x of document.querySelectorAll("button")) x.disabled = true;
  let s, t;
  if (b.id === "save") {
    const v = id => document.getElementById(id);
    [s, t] = await post(base + "/settings", {secret, quiet_from: v("quiet_from").value, quiet_to: v("quiet_to").value,
      daily_max: Number(v("daily_max").value), results_on: v("results_on").checked});
  } else {
    [s, t] = await post(base + "/act", {secret, schedule: b.dataset.id, task: b.dataset.id, action: b.dataset.act});
  }
  await load(t.message || ("Error " + s));
}
load();"#;

/// An agent as its owner knows it (specs/024): its display name, escaped.
fn shown(gw: &Gateway, agent: &str) -> String {
    escape(
        &gw.agents
            .get(agent)
            .map(|a| a.shown().to_string())
            .unwrap_or_else(|| agent.to_string()),
        FieldKind::Text,
    )
}

/// Whom to ask for a schedule: the person's one agent by name, or "your
/// agent".
fn whom(gw: &Gateway, owner: &str) -> String {
    let theirs: Vec<_> = gw
        .agents
        .all()
        .into_iter()
        .filter(|a| a.owner == owner)
        .collect();
    match theirs.as_slice() {
        [one] => format!("<bdi>{}</bdi>", escape(one.shown(), FieldKind::Text)),
        _ => "your agent".to_string(),
    }
}

fn small(act: &str, id: &str, label: &str) -> String {
    format!(
        "<button class='sm alt' data-act={act} data-id=\"{}\">{label}</button>",
        escape(id, FieldKind::Text)
    )
}

/// A thing's controls: the plain ones, and the one that can't be undone
/// behind a second tap with its question. All words are the gateway's.
fn controls(id: &str, actions: &[(&'static str, &'static str)]) -> (String, String) {
    let (mut sp, mut sure) = (String::new(), String::new());
    for &(act, label) in actions {
        let (question, go) = match act {
            "cancel" => ("Cancel this schedule? It won't run again.", "Cancel it"),
            "cancel_task" => ("Cancel this task? It does nothing more.", "Cancel it"),
            "delete_task" => ("Delete this task's record and its steps?", "Delete it"),
            "login_form" => {
                sp.push_str(&format!(
                    "<button class='sm alt' data-login data-id=\"{}\">{label}</button>",
                    escape(id, FieldKind::Text)
                ));
                continue;
            }
            _ => {
                sp.push_str(&small(act, id, label));
                continue;
            }
        };
        sp.push_str(&format!(
            "<button class='sm danger' data-ask>{label}</button>"
        ));
        sure = format!(
            "<small>{question}</small><button class='sm sure-go' data-act={act} data-id=\"{}\">{go}</button>\
<button class='sm alt' data-keep>Keep</button>",
            escape(id, FieldKind::Text)
        );
    }
    let sure = if sure.is_empty() {
        sure
    } else {
        format!("<div class=sure hidden>{sure}</div>")
    };
    (format!("<div class=sp>{sp}</div>"), sure)
}

/// The actions shown on a schedule's own row; the others are in its
/// details.
fn on_the_row(act: &str) -> bool {
    matches!(act, "pause" | "resume" | "extend" | "cancel")
}

fn first_upper(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// The focused schedule: its name, its state, its controls, and its
/// details folded.
async fn focus_schedule(gw: &Gateway, s: &Schedule, now: u64) -> String {
    let actions = schedule_actions(s, now);
    let (row, more): (Vec<_>, Vec<_>) = actions.into_iter().partition(|(a, _)| on_the_row(a));
    let ctl = if row.is_empty() {
        String::new()
    } else {
        let (sp, sure) = controls(&s.id, &row);
        format!("<div class=ctl>{sp}{sure}</div>")
    };
    let more: String = more.iter().map(|(a, l)| small(a, &s.id, l)).collect();
    let more = if more.is_empty() {
        more
    } else {
        format!("<div class=row>{more}</div>")
    };
    format!(
        "<h1 dir=auto>{}</h1><p class=note>{} · {}</p>{ctl}\
<details data-k=details><summary>Details</summary><div class=req dir=auto>{}</div>\
<p>Asked of <bdi>{}</bdi>. {}</p><p class=note>Ends: {} · Posts to {}.</p>{more}</details>",
        escape(&s.name, FieldKind::Text),
        escape(&first_upper(&s.trigger.words()), FieldKind::Text),
        schedule_state(gw, s),
        escape(&s.request, FieldKind::Text),
        shown(gw, &s.agent),
        last_run(gw, s).await,
        escape(
            &crate::connectors::schedule::local_time(gw, s.ends_at),
            FieldKind::Text
        ),
        posts_to(s),
    )
}

/// The focused task: its title, its state and status line, its
/// controls, and its request and steps folded.
async fn focus_task(gw: &Gateway, t: &LongTask) -> String {
    let (sp, sure) = controls(&t.id, &task_actions(t));
    let (headline, list) = task_steps(gw, t).await;
    format!(
        "<h1 dir=auto>{}</h1><p class=note>{}.</p><div class=ctl>{sp}{sure}</div>\
<details data-k=details><summary>Details</summary><div class=req dir=auto>{}</div>\
<p class=note>Asked of <bdi>{}</bdi> · started {}</p><ol>{list}</ol></details>",
        escape(&t.title, FieldKind::Text),
        state_and_status(&task_state(gw, t), &headline),
        escape(&t.request, FieldKind::Text),
        shown(gw, &t.agent),
        escape(
            &crate::connectors::schedule::local_time(gw, t.created_at),
            FieldKind::Text
        ),
    )
}

/// One schedule's row: its name, one state line and its small buttons.
fn schedule_row(gw: &Gateway, s: &Schedule, now: u64) -> String {
    let row: Vec<_> = schedule_actions(s, now)
        .into_iter()
        .filter(|(a, _)| on_the_row(a))
        .collect();
    let (sp, sure) = controls(&s.id, &row);
    format!(
        "<div class=item><div><b><bdi>{}</bdi></b><small>{}</small></div>{sp}{sure}</div>",
        escape(&s.name, FieldKind::Text),
        schedule_state(gw, s),
    )
}

/// One task's row: its title, its state line and its buttons.
fn task_row(gw: &Gateway, t: &LongTask) -> String {
    let (sp, sure) = controls(&t.id, &task_actions(t));
    format!(
        "<div class=item><div><b><bdi>{}</bdi></b><small>{}</small></div>{sp}{sure}</div>",
        escape(&t.title, FieldKind::Text),
        task_state(gw, t),
    )
}

/// The most tasks the card lists (and so `schedule.show`'s summary).
pub const TASKS_SHOWN: usize = 20;

/// The card's HTML for `owner`, showing `schedule` or `task` first when
/// it is theirs. Every word is the gateway's except what an agent or the
/// person wrote, which is escaped and set apart.
async fn card_html(
    gw: &Gateway,
    owner: &str,
    schedule: Option<&str>,
    task: Option<&str>,
) -> Result<String, Response> {
    let unavailable = || {
        msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Schedules are unavailable.",
        )
    };
    let now = approvals::now();
    let schedules = gw
        .schedules
        .list(owner, false)
        .await
        .map_err(|_| unavailable())?;
    let mut tasks = gw
        .tasks
        .list(owner, true)
        .await
        .map_err(|_| unavailable())?;
    tasks.truncate(TASKS_SHOWN);
    // The focus, looked up as the owner: anything else is no focus.
    let fs = match schedule {
        Some(id) => gw.schedules.get(owner, id).await.ok(),
        None => None,
    };
    let ft = match (task, &fs) {
        (Some(id), None) => gw.tasks.get(owner, id).await.ok(),
        _ => None,
    };
    let mut html = String::from("<p class=who>Schedules and tasks</p>");
    if let Some(s) = &fs {
        html.push_str(&focus_schedule(gw, s, now).await);
    } else if let Some(t) = &ft {
        html.push_str(&focus_task(gw, t).await);
    } else {
        html.push_str("<h1>Your schedules and tasks</h1>");
        if schedules.is_empty() && tasks.is_empty() {
            html.push_str(&format!(
                "<p class=note>You have no schedules or tasks. Ask {} to set one up.</p>",
                whom(gw, owner)
            ));
        }
    }
    let other_s: Vec<&Schedule> = schedules
        .iter()
        .filter(|s| fs.as_ref().is_none_or(|f| f.id != s.id))
        .collect();
    if !other_s.is_empty() {
        let other = if fs.is_some() {
            "Other schedules"
        } else {
            "Schedules"
        };
        html.push_str(&format!("<h2>{other} ({})</h2>", other_s.len()));
        for s in other_s {
            html.push_str(&schedule_row(gw, s, now));
        }
    }
    let other_t: Vec<&LongTask> = tasks
        .iter()
        .filter(|t| ft.as_ref().is_none_or(|f| f.id != t.id))
        .collect();
    if !other_t.is_empty() {
        let other = if ft.is_some() { "Other tasks" } else { "Tasks" };
        html.push_str(&format!("<h2>{other} ({})</h2>", other_t.len()));
        for t in other_t {
            html.push_str(&task_row(gw, t));
        }
    }
    let done = activity(gw, owner, &|a| shown(gw, a), false).await;
    if !done.is_empty() {
        html.push_str(&format!(
            "<details data-k=activity><summary>Activity</summary><p class=note>{ACTIVITY_NOTE}</p>{done}</details>"
        ));
    }
    let set = gw
        .schedules
        .notify_settings(owner)
        .await
        .unwrap_or_default();
    html.push_str(&format!(
        "<details data-k=notify><summary>Notifications</summary>{}</details>",
        settings_html(&set)
    ));
    Ok(html)
}

/// `POST /schedules-card/{grant}/state` with `{secret, schedule?, task?}`:
/// the card now, rendered by the gateway.
pub(super) async fn schedules_card_state(
    State(gw): State<Arc<Gateway>>,
    Path(grant): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let owner = match owner_of(&gw, &grant, &b, true).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    match card_html(&gw, &owner, b["schedule"].as_str(), b["task"].as_str()).await {
        Ok(html) => Json(json!({"html": html})).into_response(),
        Err(r) => r,
    }
}
