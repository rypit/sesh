//! The browser's actions: one handler each, behind every surface. Each
//! that drives the agent's browser waits for its session first (the
//! person may be in control), reaches the browser through the feature's
//! seam (`cdp.rs`) and puts the live view on the run
//! (`cx.session().opened()`). What a page says is outside content: it
//! reaches the agent as data, never as the gateway's words.

use super::cdp::{HUB, Page, Read, read_fresh};
use super::downloads::{self, Captured};
use super::sites::{HOME_NETWORK, OTHER_PORT, check_url, covered, on_site, related};
use super::{LOGIN, LOGINS, settings, store, totp};
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use sesh_gateway_core::cards::model::words::Host;
use sesh_gateway_core::cx::{CardRef, Cx, Effect, Outcome, Refusal};
use sesh_gateway_core::declare::{Described, Shows, Words};
use sesh_gateway_core::input::NoArgs;
use sesh_gateway_core::refs::NewFile;
use std::sync::Arc;
use std::time::Duration;

type Run<'a> = BoxFuture<'a, Result<Outcome, Refusal>>;

// ---------------------------------------------------------------------------
// The words a refusal says

pub(crate) const BROWSER_DOWN: Words =
    Words::new("The browser can't be reached right now; nothing was done.");
const NOT_LOADED: Words = Words::new("The page didn't load.");
const UNREADABLE: Words = Words::new("The page couldn't be read.");
const GONE: Words = Words::new("That element isn't on the page any more; take a new snapshot.");
const NOT_TEXT: Words = Words::new("That element isn't a text field.");
const NOT_FILE: Words = Words::new("That element isn't a file field.");
const SUBMITS: Words = Words::new(
    "That element submits a form: use browser.submit, which asks your owner first. Nothing was clicked.",
);
const NOT_SUBMIT: Words = Words::new("That element doesn't submit a form: use browser.click.");
const NEW_SITE_LINK: Words = Words::new(
    "That link goes to a site not opened in this chat: open its address with browser.open, which asks your owner first. Nothing was clicked.",
);
const CHANGED: Words = Words::new(
    "The page changed since it was named: that element isn't the one given (its site, label or kind differs). Nothing was done.",
);
const COVERED: Words = Words::new(
    "Something else on the page covers that element, so a click there would land on it; nothing was clicked. Take a new snapshot.",
);
const FORM_CHANGED: Words = Words::new(
    "What the form sends changed after your owner was asked about it; nothing was sent. Take a new snapshot and submit with its new `form`.",
);
const NOTHING_HELD: Words = Words::new(
    "Nothing is waiting to send to that site any more; the page moved on. Take a new snapshot.",
);
const HELD: &str = "The page tried to send something; nothing was sent. To let it, call browser.send with the site and where it sends (`to`), which asks your owner. Any other browser call drops it.";
const LINE_BREAK: Words =
    Words::new("No line breaks: type the text, then click the form's button to submit.");
const NOT_ON_SITE: Words = Words::new("The browser isn't on that site; nothing was filled.");
const NO_PASSWORD_FIELD: Words =
    Words::new("There's no password field on this page; open the site's login page first.");
const NOT_A_SITE: Words = Words::new("Give the site as a plain domain name, like example.org.");
const REF_GONE: Words = Words::new("That file reference isn't yours or has expired.");
const NOT_THAT_FILE: Words =
    Words::new("filename isn't the name of the file that reference names.");
const TOO_LARGE: Words = Words::new("That file is too large to upload (limit 25 MB).");
const LOGIN_ELSEWHERE: Words =
    Words::new("That login form sends to another site; nothing was filled.");
const NOT_PLAIN: &str = "This isn't a plain sign-in form, so the gateway filled it but didn't send it. If it should go, submit it with browser.submit, which asks your owner.";
const PERSON_SITE: Words = Words::new(
    "Your owner was in control on this site and may be signed in there. Open it again with browser.open, which asks them first; nothing was done.",
);
const UNREADABLE_LOGIN: Words = Words::new("The stored login couldn't be read.");
const STOPPED: &str = "The page tried to go on to a site not opened in this chat (a redirect, a refresh, a script or a new window) and was stopped before it loaded there. To go there, open its address with browser.open, which asks your owner first.";

const LONG: &str =
    "The page asked these sites for an address too long to be only a fetch; nothing was sent.";

/// The longest address `browser.open` takes (specs/072 FR-002).
const ADDRESS_MAX: usize = 1024;

/// A page script's error, in the feature's words.
fn script(e: String) -> Refusal {
    Refusal::Invalid(match e.as_str() {
        "gone" => GONE,
        "not text" => NOT_TEXT,
        "not file" => NOT_FILE,
        _ => UNREADABLE,
    })
}

fn site_of(s: &str) -> Result<Host, Refusal> {
    Host::new(s).ok_or(Refusal::Invalid(NOT_A_SITE))
}

// ---------------------------------------------------------------------------
// Arguments

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Address {
    /// An http or https address, of at most 1024 characters (F2).
    #[schemars(length(min = 1, max = 1024))]
    pub url: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Element {
    /// The element's number in the last snapshot.
    #[schemars(range(min = 1, max = 1000))]
    pub n: u32,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Typing {
    /// The text field's number in the last snapshot.
    #[schemars(range(min = 1, max = 1000))]
    pub n: u32,
    /// The text, on one line.
    #[schemars(length(max = 2000))]
    pub text: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Submit {
    /// The button's number in the last snapshot.
    #[schemars(range(min = 1, max = 1000))]
    pub n: u32,
    /// The site the page is on, as a host name: `example.org`.
    #[schemars(length(min = 1, max = 200))]
    pub site: String,
    /// The host the form sends to, as the snapshot's `to` gives it for
    /// the button: what the person is shown it sends to.
    #[schemars(length(min = 1, max = 200))]
    pub sends_to: String,
    /// The button's label, as the snapshot gives it.
    #[schemars(length(max = 100))]
    pub label: String,
    /// The button's form, as the snapshot's `form` gives it.
    #[schemars(length(min = 1, max = 64))]
    pub form: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Send {
    /// The site the page is on, as a host name: `example.org`.
    #[schemars(length(min = 1, max = 200))]
    pub site: String,
    /// Where the page tried to send, as the reply's `held_sends` gives it.
    #[schemars(length(min = 1, max = 200))]
    pub sends_to: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Login {
    /// The site to log in to, as a host name: `example.org`.
    #[schemars(length(min = 1, max = 200))]
    pub site: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Upload {
    /// The file field's number in the last snapshot.
    #[schemars(range(min = 1, max = 1000))]
    pub n: u32,
    /// A file reference you hold (a download, a document's).
    #[schemars(length(min = 1, max = 64))]
    pub r#ref: String,
    /// The file's name, as the reference names it.
    #[schemars(length(min = 1, max = 255))]
    pub filename: String,
    /// The site the page is on, as a host name.
    #[schemars(length(min = 1, max = 200))]
    pub site: String,
    /// The file field's label, as the snapshot gives it.
    #[schemars(length(max = 100))]
    pub label: String,
}

/// A site the person has a login stored for, as the card's row names it.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ById {
    #[schemars(length(min = 1, max = 200))]
    pub id: String,
}

// ---------------------------------------------------------------------------
// The agent's browser

/// The agent's browser, once its session is the agent's.
/// The agent's page, for any call but `browser.send`: what it was told
/// the page tried to send, and moved on from, is dropped (F1).
/// Refused on a site the person was on while they drove, until
/// `browser.open` asks them (F10).
async fn page(cx: &Cx<'_>) -> Result<Arc<Page>, Refusal> {
    let p = page_opening(cx).await?;
    not_persons(cx, &p).await?;
    Ok(p)
}

/// The agent's page for `browser.open`, which asks about the person's
/// sites itself.
async fn page_opening(cx: &Cx<'_>) -> Result<Arc<Page>, Refusal> {
    let p = page_keeping(cx).await?;
    p.drop_told_sends().await;
    Ok(p)
}

/// The agent's page, its held sends kept. The sites the person was on
/// while they drove are kept in the agent's rows from here (F10).
async fn page_keeping(cx: &Cx<'_>) -> Result<Arc<Page>, Refusal> {
    let s = cx.session();
    s.wait().await?;
    let at = s.at()?;
    let p = HUB
        .page(&at)
        .await
        .map_err(|_| Refusal::Outside(BROWSER_DOWN))?;
    // The agent's call goes on only when the person isn't in control:
    // what their input let the page send has ended (specs/074 FR-006).
    p.close_person_sends();
    keep_persons(cx, &p).await?;
    guard(cx, &p).await?;
    Ok(p)
}

/// The sites the page may go on to without asking, as this call's chat
/// has them: those it opened, not those the person was on (specs/074
/// FR-001).
async fn guard(cx: &Cx<'_>, p: &Page) -> Result<(), Refusal> {
    let opened = opened_here(cx).await?;
    let persons = match agent_of(cx) {
        Some(agent) => store::person_sites(&cx.rows, &agent).await?,
        None => vec![],
    };
    p.guard(opened, persons);
    Ok(())
}

/// The addresses the page was stopped at, as a reply names them: each
/// by its site, and by its whole address when `browser.open` takes it.
fn stopped_json(stopped: &[String]) -> Value {
    let mut pages: Vec<Value> = vec![];
    for u in stopped {
        let site = url::Url::parse(u)
            .ok()
            .as_ref()
            .and_then(host_of)
            .unwrap_or_default();
        let one = if u.chars().count() <= ADDRESS_MAX {
            json!({"site": site, "url": u})
        } else {
            json!({"site": site})
        };
        if !pages.contains(&one) {
            pages.push(one);
        }
    }
    json!({"note": STOPPED, "pages": pages})
}

/// The calling agent's id.
fn agent_of(cx: &Cx<'_>) -> Option<String> {
    cx.agent.as_ref().map(|a| a.id.0.clone())
}

/// The person's sites the page holds are kept in the agent's rows too,
/// so a restart of the gateway forgets none the agent has seen since.
async fn keep_persons(cx: &Cx<'_>, p: &Page) -> Result<(), Refusal> {
    let Some(agent) = agent_of(cx) else {
        return Ok(());
    };
    for host in p.person_sites() {
        store::person_site(&cx.rows, &agent, &host, cx.now).await?;
    }
    Ok(())
}

/// The sites the person was on while they drove, for the calling agent:
/// those kept, and those the page holds.
async fn persons(cx: &Cx<'_>) -> Result<Vec<String>, Refusal> {
    let Some(agent) = agent_of(cx) else {
        return Ok(vec![]);
    };
    let mut sites = store::person_sites(&cx.rows, &agent).await?;
    if let Ok(at) = cx.session().at()
        && let Some(p) = HUB.existing(&at).await
    {
        sites.extend(p.person_sites());
    }
    Ok(sites)
}

/// Refused when the page is on a site the person was on (F10).
async fn not_persons(cx: &Cx<'_>, p: &Page) -> Result<(), Refusal> {
    let place = p.place();
    let Some(host) = url::Url::parse(&place).ok().as_ref().and_then(host_of) else {
        return Ok(());
    };
    if persons(cx).await?.iter().any(|s| related(&host, s)) {
        return Err(Refusal::Invalid(PERSON_SITE));
    }
    Ok(())
}

fn timeout(cx: &Cx<'_>) -> Duration {
    Duration::from_secs(cx.settings.get("read_secs").max(1.0) as u64)
}

/// A snapshot, with the downloads the page handed over since the last
/// call kept as file references, and the live view on the run.
async fn finish(cx: &mut Cx<'_>, p: &Page, mut snap: Value) -> Result<Outcome, Refusal> {
    // Where the page tried to go and was stopped (specs/074 FR-002).
    let stopped = p.take_stopped();
    if !stopped.is_empty() {
        snap["stopped"] = stopped_json(&stopped);
    }
    // Where the page asked for an address too long (specs/079 FR-002).
    let long = p.take_long();
    if !long.is_empty() {
        snap["long_requests"] = json!({"note": LONG, "sites": long});
    }
    // What the page tried to send with no yes behind it (F1).
    let held = p.held_sends();
    if !held.is_empty() {
        let mut to: Vec<Value> = vec![];
        for h in &held {
            let one = json!({"method": h.method, "to": h.to});
            if !to.contains(&one) {
                to.push(one);
            }
        }
        snap["held_sends"] = json!({"note": HELD, "sends": to});
    }
    let (fresh, refused) = p.take_downloads();
    let mut kept = vec![];
    for d in fresh {
        kept.push(keep(cx, d).await?);
    }
    if !kept.is_empty() {
        snap["downloads"] = json!(kept);
    }
    if !refused.is_empty() {
        snap["refused_downloads"] = json!(refused);
    }
    // What the page shows the change came to, kept as its evidence
    // (specs/105 FR-009); a receipt kept says so first. The kernel keeps
    // it only for a change.
    let page = super::evidence::of(&snap);
    let made = match (kept.is_empty(), page) {
        (false, Some(p)) => Some(format!("a file was kept; {p}")),
        (false, None) => Some("a file was kept".to_string()),
        (true, p) => p,
    };
    let o = Outcome::with(snap, cx.session().opened()?.into_iter().collect());
    Ok(match made {
        Some(m) => o.made(m),
        None => o,
    })
}

/// One download, kept for the calling agent as a file reference.
async fn keep(cx: &mut Cx<'_>, d: Captured) -> Result<Value, Refusal> {
    let key = sesh_core::util::random_hex(16).map_err(|_| Refusal::Invalid(UNREADABLE))?;
    // A download is kept only for an agent: its rows say whose.
    let Some(agent) = agent_of(cx) else {
        return Err(Refusal::Invalid(UNREADABLE));
    };
    let r = cx
        .files
        .issue(NewFile {
            key: &key,
            name: &d.name,
            mime: &d.mime,
            size: d.bytes.len() as i64,
            stored: None,
        })
        .await?;
    store::keep(
        &cx.rows, &key, &agent, &r.0, &d.name, &d.mime, &d.bytes, cx.now,
    )
    .await?;
    Ok(json!({"ref": r.0, "filename": d.name, "type": d.mime, "size": d.bytes.len()}))
}

async fn snapshot_of(p: &Page) -> Result<Value, Refusal> {
    p.run("snapshot", json!({})).await.map_err(script)
}

// ---------------------------------------------------------------------------
// Reads

/// `browser.read`: a page's main text, in a fresh browser with none of
/// the agent's logins, through the egress port.
/// What the sites opened are kept under: the agent and its chat, its
/// job for all the job's runs (specs/093 FR-067), or its run when it is
/// neither's (a schedule's), so a yes in one chat opens nothing in
/// another (threat model F2).
fn chat_key(cx: &Cx<'_>) -> Option<String> {
    let agent = cx.agent.as_ref().map(|a| a.id.0.clone())?;
    let run = cx.run.as_ref()?;
    Some(format!("{agent}:{}", run.under))
}

/// The sites opened where this call is made. A job begins with those
/// of the chat it was started in (specs/093 FR-067).
async fn opened_here(cx: &Cx<'_>) -> Result<Vec<String>, Refusal> {
    let Some(key) = chat_key(cx) else {
        return Ok(vec![]);
    };
    let mut sites = store::opened_in(&cx.rows, &key).await?;
    if let (Some(agent), Some(began)) = (cx.agent.as_ref(), cx.began_under().await?) {
        sites.extend(store::opened_in(&cx.rows, &format!("{}:{began}", agent.id.0)).await?);
    }
    Ok(sites)
}

/// An address's host, as the sites opened keep it.
fn host_of(url: &url::Url) -> Option<String> {
    url.host_str()
        .map(|h| h.trim_end_matches('.').to_ascii_lowercase())
}

/// Whether `browser.open` or `browser.read` asks: only for a site not
/// yet opened in this chat (the person's choice: once a site a chat). An
/// address the browser can't open asks nobody; the call refuses it.
pub fn new_site<'a>(cx: &'a mut Cx<'_>, a: Address) -> BoxFuture<'a, Result<bool, Refusal>> {
    Box::pin(async move {
        let Some(host) = check_url(&a.url).ok().as_ref().and_then(host_of) else {
            return Ok(false);
        };
        if chat_key(cx).is_none() {
            return Ok(true);
        }
        Ok(!covered(&host, &opened_here(cx).await?))
    })
}

/// What an ask to open or read a site is about (specs/091): the site the
/// agent last opened in this chat or run before it, so the person sees
/// where it was when it wanted somewhere new. Nothing opened yet, or no
/// run, is no row.
pub fn about_new_site<'a>(
    cx: &'a mut Cx<'_>,
    _: Address,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        let Some(chat) = chat_key(cx) else {
            return Ok(vec![]);
        };
        Ok(store::last_opened(&cx.rows, &chat)
            .await?
            .map(|host| Described {
                label: Words::new("Last site opened"),
                value: host,
                kind: Shows::Site,
            })
            .into_iter()
            .collect())
    })
}

/// The site is opened in this chat: another page there asks nobody.
/// Whether `browser.open` asks: a site not yet opened in this chat (F2),
/// or one the person was on while they drove, whatever this chat opened
/// (F10).
pub fn open_asks<'a>(cx: &'a mut Cx<'_>, a: Address) -> BoxFuture<'a, Result<bool, Refusal>> {
    Box::pin(async move {
        if let Some(host) = check_url(&a.url).ok().as_ref().and_then(host_of)
            && persons(cx).await?.iter().any(|s| related(&host, s))
        {
            return Ok(true);
        }
        new_site(cx, a).await
    })
}

/// The person let the agent use `url`'s site (they said yes, or a
/// standing rule did): the person's sites it touches are no longer held.
async fn persons_cleared(cx: &Cx<'_>, url: &url::Url) -> Result<(), Refusal> {
    let (Some(agent), Some(host)) = (agent_of(cx), host_of(url)) else {
        return Ok(());
    };
    let gone: Vec<String> = persons(cx)
        .await?
        .into_iter()
        .filter(|s| related(&host, s))
        .collect();
    if !gone.is_empty() {
        store::person_sites_cleared(&cx.rows, &agent, &gone).await?;
        if let Ok(at) = cx.session().at()
            && let Some(p) = HUB.existing(&at).await
        {
            p.forget_person_sites(&gone);
        }
    }
    Ok(())
}

async fn note_opened(cx: &Cx<'_>, url: &url::Url) -> Result<(), Refusal> {
    if let (Some(chat), Some(host)) = (chat_key(cx), host_of(url)) {
        store::opened(&cx.rows, &chat, &host, cx.now).await?;
    }
    Ok(())
}

pub fn read<'a>(cx: &'a mut Cx<'_>, a: Address) -> Run<'a> {
    Box::pin(async move {
        let url = check_url(&a.url).map_err(Refusal::Invalid)?;
        let s = cx.session();
        let at = s.at()?;
        let proxy = s.egress()?;
        let p = HUB
            .page(&at)
            .await
            .map_err(|_| Refusal::Outside(BROWSER_DOWN))?;
        let _ = s.refused();
        let max = cx.settings.get("read_max_bytes") as usize;
        // The read's page goes on only to the sites this chat opened, and
        // the one it was asked to read (specs/074 FR-005).
        let mut sites = opened_here(cx).await?;
        sites.extend(host_of(&url));
        let r = read_fresh(&p.cdp, &proxy, url.as_str(), &sites, max, timeout(cx)).await;
        let refused = s.refused();
        match r {
            Ok(Read::Stopped(at)) => {
                check_url(&at).map_err(Refusal::Invalid)?;
                note_opened(cx, &url).await?;
                Ok(Outcome::result(json!({"stopped": stopped_json(&[at])})))
            }
            Ok(_) if own_host_refused(&url, &refused).is_some() => {
                Err(Refusal::Invalid(refused_as(&url, &refused)))
            }
            Ok(Read::Page(v)) => {
                note_opened(cx, &url).await?;
                Ok(Outcome::result(v))
            }
            Err(_) if !refused.is_empty() => Err(Refusal::Invalid(refused_as(&url, &refused))),
            Err(_) => Err(Refusal::Outside(NOT_LOADED)),
        }
    })
}

/// Whether the egress port refused the page's own host. Over https the
/// browser shows a refused tunnel as an error page; over plain http it
/// draws the port's own 403 answer at the page's address, as if the page
/// had loaded, so the refusal is told by the host alone.
/// The port's refusals are told by `host`, or by `host:port` for a port
/// other than the web's (specs/072 FR-005): which words say why.
fn own_host_refused(url: &url::Url, refused: &[String]) -> Option<Words> {
    let h = url
        .host_str()?
        .trim_start_matches('[')
        .trim_end_matches(']');
    let port = url.port_or_known_default().unwrap_or(80);
    let with_port = format!("{h}:{port}");
    if refused.iter().any(|r| r.eq_ignore_ascii_case(&with_port)) {
        Some(OTHER_PORT)
    } else if refused.iter().any(|r| r.eq_ignore_ascii_case(h)) {
        Some(HOME_NETWORK)
    } else {
        None
    }
}

/// Why the page's load was refused: its own host's refusal, or the home
/// network's when only another host was.
fn refused_as(url: &url::Url, refused: &[String]) -> Words {
    own_host_refused(url, refused).unwrap_or(HOME_NETWORK)
}

/// `browser.snapshot`: the page now.
pub fn snapshot<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> Run<'a> {
    Box::pin(async move {
        let p = page(cx).await?;
        let snap = snapshot_of(&p).await?;
        finish(cx, &p, snap).await
    })
}

/// `browser.downloads`: the downloads the agent still holds.
pub fn downloads<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> Run<'a> {
    Box::pin(async move {
        let Some(agent) = agent_of(cx) else {
            return Ok(Outcome::result(json!([])));
        };
        let mut out = vec![];
        for h in store::held(&cx.rows, &agent).await? {
            // Only a reference the agent can still use.
            if cx.files.resolve(&h.r#ref).await.is_ok() {
                out.push(
                    json!({"ref": h.r#ref, "filename": h.name, "type": h.mime, "size": h.size}),
                );
            }
        }
        Ok(Outcome::result(json!(out)))
    })
}

/// `browser.logins`: the sites the person has a login stored for, by
/// host name only, and the card where they replace or forget each.
pub fn logins<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> Run<'a> {
    Box::pin(async move {
        let sites: Vec<Value> = cx
            .secrets
            .logins(LOGIN)
            .await?
            .into_iter()
            .map(|l| json!(l.host.as_str()))
            .collect();
        Ok(Outcome::with(
            sesh_gateway_core::shown::summary(vec![("sites", sites)], &[]),
            vec![Effect::Show(CardRef::of(LOGINS))],
        ))
    })
}

// ---------------------------------------------------------------------------
// Changes

/// `browser.open`: an address in the agent's browser.
pub fn open<'a>(cx: &'a mut Cx<'_>, a: Address) -> Run<'a> {
    Box::pin(async move {
        let url = check_url(&a.url).map_err(Refusal::Invalid)?;
        let p = page_opening(cx).await?;
        // The person said yes, or a rule or this chat did: the site is
        // opened, and theirs no longer, before the page goes, so the page
        // goes there and only there (specs/074 FR-003).
        note_opened(cx, &url).await?;
        persons_cleared(cx, &url).await?;
        guard(cx, &p).await?;
        // What an earlier page was stopped at is moot once the agent
        // moves on.
        p.take_stopped();
        let s = cx.session();
        let _ = s.refused();
        let r = p.navigate(url.as_str(), timeout(cx)).await;
        let refused = s.refused();
        // Stopped on its way to the home network, or to no web address:
        // refused in that address's words, as the port would (FR-002).
        if let Some(why) = p.stopped().iter().find_map(|u| check_url(u).err()) {
            p.take_stopped();
            return Err(Refusal::Invalid(why));
        }
        let stopped = !p.stopped().is_empty();
        let snap = snapshot_of(&p).await;
        let main_refused = own_host_refused(&url, &refused).is_some()
            || snap
                .as_ref()
                .map(|v| v["url"].as_str().unwrap_or("").starts_with("chrome-error:"))
                .unwrap_or(true);
        if !refused.is_empty() && (r.is_err() || main_refused) {
            return Err(Refusal::Invalid(refused_as(&url, &refused)));
        }
        if !stopped {
            r.map_err(|_| Refusal::Outside(NOT_LOADED))?;
        }
        let mut snap = snap?;
        if !refused.is_empty() {
            snap["blocked"] = json!(format!(
                "{} request(s) to the home network or another port were blocked",
                refused.len()
            ));
        }
        finish(cx, &p, snap).await
    })
}

/// The element `n` as the page has it now, on the site the browser
/// process says the page is on (threat model F30): where the page's own
/// script says otherwise, the element is on no site, and no check of a
/// site passes.
async fn target(p: &Page, n: u32) -> Result<Value, Refusal> {
    let mut t = p.run("target", json!({"n": n})).await.map_err(script)?;
    let at = url_now(p).await?;
    let site = at.host_str().unwrap_or("");
    if t["site"].as_str() != Some(site) {
        t["site"] = Value::Null;
        t["host"] = Value::Null;
    }
    Ok(t)
}

/// The page's address, from the browser process (F30).
async fn url_now(p: &Page) -> Result<url::Url, Refusal> {
    let at = p
        .url_now()
        .await
        .map_err(|_| Refusal::Outside(BROWSER_DOWN))?;
    Ok(
        url::Url::parse(&at)
            .unwrap_or_else(|_| url::Url::parse("about:blank").expect("an address")),
    )
}

/// `browser.click`: an element that doesn't submit a form.
pub fn click<'a>(cx: &'a mut Cx<'_>, a: Element) -> Run<'a> {
    Box::pin(async move {
        let p = page(cx).await?;
        let t = target(&p, a.n).await?;
        if t["submits"] == true {
            return Err(Refusal::Invalid(SUBMITS));
        }
        // A link to another site goes there only through browser.open,
        // which asks for a site not yet opened in this chat (F2).
        if let Some(to) = t["to"].as_str()
            && let Some(host) = url::Url::parse(&format!("http://{to}/"))
                .ok()
                .as_ref()
                .and_then(host_of)
            && chat_key(cx).is_some()
            && !covered(&host, &opened_here(cx).await?)
        {
            return Err(Refusal::Invalid(NEW_SITE_LINK));
        }
        click_on(&p, &t).await?;
        p.settle(timeout(cx)).await;
        let snap = snapshot_of(&p).await?;
        finish(cx, &p, snap).await
    })
}

async fn click_on(p: &Page, t: &Value) -> Result<(), Refusal> {
    if t["covered"] == true {
        return Err(Refusal::Conflict(COVERED));
    }
    p.click_at(
        t["x"].as_f64().unwrap_or(0.0),
        t["y"].as_f64().unwrap_or(0.0),
    )
    .await
    .map_err(|_| Refusal::Outside(BROWSER_DOWN))
}

/// The live view's pointer goes to the field the gateway is about to
/// type in (specs/049 FR-015): where it is, never what goes in it.
async fn point_at(p: &Page, field: &Value) {
    if let (Some(x), Some(y)) = (field["x"].as_f64(), field["y"].as_f64()) {
        p.point(x, y, false).await;
    }
}

/// Whether element `n` is still the one named: on `site`, labelled
/// `label`, and of `kind` (L-APR-008). The element's number alone is
/// never enough.
fn same(t: &Value, site: &str, label: &str, kind: impl Fn(&Value) -> bool) -> bool {
    t["site"].as_str() == Some(site)
        && t["label"].as_str().map(str::trim) == Some(label.trim())
        && kind(t)
}

/// Whether `t` submits a form that sends to `host` (compared as host
/// names are, in lowercase without a final dot).
fn sends(t: &Value, host: &str) -> bool {
    let norm = |h: &str| h.trim_end_matches('.').to_ascii_lowercase();
    t["submits"] == true && t["sends_to"].as_str().map(norm) == Some(norm(host))
}

/// Before anyone is asked, and again before it runs: the button is on
/// the live page, on that site, with that label, and submits a form that
/// sends to the host named (threat model F7).
pub fn check_submit<'a>(cx: &'a mut Cx<'_>, a: Submit) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        site_of(&a.site)?;
        site_of(&a.sends_to)?;
        let p = page(cx).await?;
        let t = target(&p, a.n).await?;
        if t["submits"] != true && same(&t, &a.site, &a.label, |_| true) {
            return Err(Refusal::Invalid(NOT_SUBMIT));
        }
        if !same(&t, &a.site, &a.label, |t| sends(t, &a.sends_to)) {
            return Err(Refusal::Conflict(CHANGED));
        }
        // What the form sends is frozen the first time: the person's
        // card shows that, and the submit runs only while it still is
        // (threat model F7). Changed since, the form gets a new token,
        // so an ask about the old one can't run.
        let now = form_sends(&p, a.n, &a.form).await?;
        match p.frozen(&a.form) {
            None => p.freeze(&a.form, now),
            Some(was) if was == now => {}
            Some(_) => {
                p.unfreeze(&a.form);
                let _ = p.run("renew", json!({"n": a.n})).await;
                return Err(Refusal::Conflict(FORM_CHANGED));
            }
        }
        Ok(())
    })
}

/// What the form behind button `n` sends now, when it is the form named
/// `token`: its fields as the person's card shows them (no token).
async fn form_sends(p: &Page, n: u32, token: &str) -> Result<Value, Refusal> {
    let mut v = p.run("form", json!({"n": n})).await.map_err(script)?;
    if v["token"].as_str() != Some(token) {
        return Err(Refusal::Conflict(CHANGED));
    }
    if let Some(o) = v.as_object_mut() {
        o.remove("token");
    }
    Ok(v)
}

/// The most characters of one field's value the card shows.
const FIELD_SHOWN: usize = 300;

/// What a frozen form sends, as lines for the person's card.
fn sends_lines(v: &Value) -> String {
    let mut lines = vec![];
    for f in v["fields"].as_array().into_iter().flatten() {
        let label = f["label"].as_str().unwrap_or("").trim();
        let label = if label.is_empty() {
            "(no label)"
        } else {
            label
        };
        let value = if f.get("filled").is_some() {
            if f["filled"] == true {
                "(hidden, filled in)".to_string()
            } else {
                "(empty)".to_string()
            }
        } else if f.get("checked").is_some() {
            if f["kind"] == "option" {
                "chosen".to_string()
            } else if f["checked"] == true {
                "ticked".to_string()
            } else {
                "not ticked".to_string()
            }
        } else {
            let one: String = f["value"]
                .as_str()
                .unwrap_or("")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            match one.chars().count() {
                0 => "(empty)".to_string(),
                n if n > FIELD_SHOWN => {
                    format!("{}…", one.chars().take(FIELD_SHOWN).collect::<String>())
                }
                _ => one,
            }
        };
        lines.push(format!("{label}: {value}"));
    }
    let more = v["more"].as_u64().unwrap_or(0);
    if more > 0 {
        lines.push(format!("And {more} more field(s), not shown"));
    }
    match v["hidden"].as_u64().unwrap_or(0) {
        0 => {}
        1 => lines.push("And 1 value the page set itself, not shown".into()),
        n => lines.push(format!("And {n} values the page set itself, not shown")),
    }
    if lines.is_empty() {
        lines.push("Nothing but the button".into());
    }
    lines.join("\n")
}

/// What a submit's card shows it sends: the form as frozen when it was
/// asked about, read from the agent's browser when the card is drawn.
pub fn about_submit<'a>(
    cx: &'a mut Cx<'_>,
    a: Submit,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        let at = cx.session().at()?;
        let p = HUB.existing(&at).await.ok_or(Refusal::NotFound)?;
        let v = p.frozen(&a.form).ok_or(Refusal::NotFound)?;
        Ok(vec![Described {
            label: Words::new("It sends"),
            value: sends_lines(&v),
            kind: Shows::Quote,
        }])
    })
}

/// `browser.submit`: a click that submits a form, after the person said
/// yes, on the page they were shown.
pub fn submit<'a>(cx: &'a mut Cx<'_>, a: Submit) -> Run<'a> {
    Box::pin(async move {
        let p = page(cx).await?;
        let t = target(&p, a.n).await?;
        if !same(&t, &a.site, &a.label, |t| sends(t, &a.sends_to)) {
            return Err(Refusal::Conflict(CHANGED));
        }
        // Only what the person was shown is sent (F7).
        if p.frozen(&a.form) != Some(form_sends(&p, a.n, &a.form).await?) {
            return Err(Refusal::Conflict(FORM_CHANGED));
        }
        p.unfreeze(&a.form);
        let _ = p.run("renew", json!({"n": a.n})).await;
        // The person said yes to a send there: the page may, while it runs.
        p.open_sends(Some(&a.sends_to), timeout(cx) + Duration::from_secs(5));
        let clicked = click_on(&p, &t).await;
        if clicked.is_ok() {
            p.settle(timeout(cx)).await;
        }
        p.close_sends();
        clicked?;
        let snap = snapshot_of(&p).await?;
        finish(cx, &p, snap).await
    })
}

/// Before anyone is asked, and again before it runs: the page is on that
/// site and holds a send there (F1).
pub fn check_send<'a>(cx: &'a mut Cx<'_>, a: Send) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        site_of(&a.site)?;
        site_of(&a.sends_to)?;
        let p = page_keeping(cx).await?;
        not_persons(cx, &p).await?;
        let here = host_of(&url_now(&p).await?).unwrap_or_default();
        let to = a.sends_to.trim_end_matches('.').to_ascii_lowercase();
        if here != a.site.trim_end_matches('.').to_ascii_lowercase() {
            return Err(Refusal::Conflict(CHANGED));
        }
        if !p.held_sends().iter().any(|h| h.to == to) {
            return Err(Refusal::Conflict(NOTHING_HELD));
        }
        Ok(())
    })
}

/// `browser.send`: lets what the page tried to send to one host go, once
/// the person says yes.
pub fn send<'a>(cx: &'a mut Cx<'_>, a: Send) -> Run<'a> {
    Box::pin(async move {
        let p = page_keeping(cx).await?;
        not_persons(cx, &p).await?;
        if p.release_sends(&a.sends_to).await == 0 {
            return Err(Refusal::Conflict(NOTHING_HELD));
        }
        p.settle(timeout(cx)).await;
        let snap = snapshot_of(&p).await?;
        finish(cx, &p, snap).await
    })
}

/// `browser.type`: text into a text field, replacing what's there. The
/// reply is the page's snapshot, which never shows a field's value.
pub fn type_<'a>(cx: &'a mut Cx<'_>, a: Typing) -> Run<'a> {
    Box::pin(async move {
        if a.text.contains(['\r', '\n']) {
            return Err(Refusal::Invalid(LINE_BREAK));
        }
        let p = page(cx).await?;
        let f = p.run("focus", json!({"n": a.n})).await.map_err(script)?;
        point_at(&p, &f).await;
        p.insert_text(&a.text)
            .await
            .map_err(|_| Refusal::Outside(BROWSER_DOWN))?;
        let snap = snapshot_of(&p).await?;
        finish(cx, &p, snap).await
    })
}

/// Whether a login to `site` asks: only when a login is stored (one that
/// isn't is asked for on the credential card, and nobody is asked to
/// approve a login that can't happen) and the person hasn't approved a
/// first login there.
pub fn first_login<'a>(cx: &'a mut Cx<'_>, a: Login) -> BoxFuture<'a, Result<bool, Refusal>> {
    Box::pin(async move {
        let host = site_of(&a.site)?;
        if cx.secrets.login(LOGIN, &host).await?.is_none() {
            return Ok(false);
        }
        Ok(!store::approved(&cx.rows, host.as_str()).await?)
    })
}

/// `browser.login`: fills the person's stored login, on its own site
/// only, and says only whether it worked. With none stored, or one the
/// site didn't take, the person is asked for one on the credential card.
pub fn login<'a>(cx: &'a mut Cx<'_>, a: Login) -> Run<'a> {
    Box::pin(async move {
        let host = site_of(&a.site)?;
        let p = page(cx).await?;
        let f = p.run("login_fields", json!({})).await.map_err(script)?;
        let http = settings(cx).http_login;
        // Where the browser process says the page is, and the page's
        // script agrees (F30).
        let at = url_now(&p).await?;
        let script_at = url::Url::parse(f["url"].as_str().unwrap_or("")).map(|u| u.origin());
        if script_at != Ok(at.origin()) || !on_site(at.as_str(), &host, http) {
            return Err(Refusal::Invalid(NOT_ON_SITE));
        }
        if f["pass"].as_u64().unwrap_or(0) == 0 {
            return Err(Refusal::Invalid(NO_PASSWORD_FIELD));
        }
        // The form sends to the site itself, or nothing is filled (F4).
        let action = f["action"]
            .as_str()
            .unwrap_or("")
            .trim_end_matches('.')
            .to_ascii_lowercase();
        if action != host.as_str() {
            return Err(Refusal::Invalid(LOGIN_ELSEWHERE));
        }
        let plain = f["plain"] == true;
        let opened = cx.session().opened()?;
        let Some(stored) = cx.secrets.login(LOGIN, &host).await? else {
            return Ok(Outcome::with(
                json!({"ok": false}),
                opened
                    .into_iter()
                    .chain([Effect::NeedCredential(host)])
                    .collect(),
            ));
        };
        let fill = |n: u64, text: String| {
            let p = p.clone();
            async move {
                if n == 0 || text.is_empty() {
                    return Ok::<(), Refusal>(());
                }
                let f = p.run("focus", json!({"n": n})).await.map_err(script)?;
                point_at(&p, &f).await;
                p.insert_text(&text)
                    .await
                    .map_err(|_| Refusal::Outside(BROWSER_DOWN))
            }
        };
        fill(
            f["user"].as_u64().unwrap_or(0),
            stored.username.expose().to_string(),
        )
        .await?;
        fill(
            f["pass"].as_u64().unwrap_or(0),
            stored.password.expose().to_string(),
        )
        .await?;
        if let Some(seed) = stored.totp.as_ref().filter(|t| !t.expose().is_empty()) {
            let key = totp::base32(seed.expose()).ok_or(Refusal::Invalid(UNREADABLE_LOGIN))?;
            let code = totp::code(&key, cx.now.max(0) as u64, 6);
            fill(f["otp"].as_u64().unwrap_or(0), code).await?;
        }
        // Not a plain sign-in: filled, never sent from here (F5).
        if !plain {
            return Ok(Outcome::with(
                json!({"ok": false, "filled": true, "note": NOT_PLAIN}),
                opened.into_iter().collect(),
            ));
        }
        // A login sends to its own site only (F1).
        p.open_sends(Some(host.as_str()), timeout(cx) + Duration::from_secs(5));
        if let Some(n) = f["submit"].as_u64().filter(|n| *n > 0) {
            let t = p.run("target", json!({"n": n})).await.map_err(script);
            let clicked = match t {
                Ok(t) => click_on(&p, &t).await,
                Err(e) => Err(e),
            };
            if let Err(e) = clicked {
                p.close_sends();
                return Err(e);
            }
        }
        p.settle(timeout(cx)).await;
        p.close_sends();
        let after = p.run("login_fields", json!({})).await.map_err(script)?;
        let ok = after["pass"].as_u64().unwrap_or(0) == 0;
        // Approved for later only once a login there worked (F4).
        if ok {
            store::approve(&cx.rows, host.as_str(), cx.now).await?;
        }
        let mut effects: Vec<Effect> = opened.into_iter().collect();
        // The site didn't take it: the person may replace it.
        if !ok {
            effects.push(Effect::NeedCredential(host));
        }
        Ok(Outcome::with(json!({"ok": ok}), effects))
    })
}

/// Before anyone is asked, and again before it runs: the reference is the
/// agent's and names that file, within the limit, and the field is a file
/// field on that site with that label.
pub fn check_upload<'a>(cx: &'a mut Cx<'_>, a: Upload) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { upload_target(cx, &a).await.map(|_| ()) })
}

async fn upload_target(cx: &Cx<'_>, a: &Upload) -> Result<Arc<Page>, Refusal> {
    site_of(&a.site)?;
    let f = cx
        .files
        .resolve(&a.r#ref)
        .await
        .map_err(|_| Refusal::Invalid(REF_GONE))?;
    if f.name != a.filename {
        return Err(Refusal::Invalid(NOT_THAT_FILE));
    }
    if f.size as u64 > downloads::MAX_BYTES {
        return Err(Refusal::Invalid(TOO_LARGE));
    }
    let p = page(cx).await?;
    let t = target(&p, a.n).await?;
    if !same(&t, &a.site, &a.label, |t| t["kind"] == "file field") {
        return Err(
            if t["kind"] != "file field" && t["site"].as_str() == Some(&a.site) {
                Refusal::Invalid(NOT_FILE)
            } else {
                Refusal::Conflict(CHANGED)
            },
        );
    }
    Ok(p)
}

/// `browser.upload`: a file the agent holds by reference into a file
/// field, after the person said yes. Its bytes go only to the page.
pub fn upload<'a>(cx: &'a mut Cx<'_>, a: Upload) -> Run<'a> {
    Box::pin(async move {
        use base64::Engine;
        let p = upload_target(cx, &a).await?;
        let info = cx.files.resolve(&a.r#ref).await?;
        let bytes = cx.files.bytes(&a.r#ref).await?;
        if bytes.len() as u64 > downloads::MAX_BYTES {
            return Err(Refusal::Invalid(TOO_LARGE));
        }
        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        p.run(
            "set_file",
            json!({"n": a.n, "name": info.name, "type": info.mime, "b64": b64}),
        )
        .await
        .map_err(script)?;
        let snap = snapshot_of(&p).await?;
        finish(cx, &p, snap).await
    })
}

// ---------------------------------------------------------------------------
// The person's and the operator's

/// A site the person has a login stored for, or `NotFound`: nothing
/// outside the person's own list is ever named.
async fn listed(cx: &Cx<'_>, id: &str) -> Result<Host, Refusal> {
    let host = Host::new(id).ok_or(Refusal::NotFound)?;
    let mine = cx.secrets.logins(LOGIN).await?;
    if !mine.iter().any(|l| l.host == host) {
        return Err(Refusal::NotFound);
    }
    Ok(host)
}

/// `browser.forget`: the person's login for a site goes, from the secret
/// store and from the list; a later login there asks again.
pub fn forget<'a>(cx: &'a mut Cx<'_>, a: ById) -> Run<'a> {
    Box::pin(async move {
        let host = listed(cx, &a.id).await?;
        cx.secrets.forget(LOGIN, Some(&host)).await?;
        store::unapprove(&cx.rows, host.as_str()).await?;
        Ok(Outcome::result(json!({"forgotten": true})).saying(Words::new("Forgotten.")))
    })
}

/// `browser.replace`: the credential card for one of the person's own
/// sites, in the card's place, where they type a new login.
pub fn replace<'a>(cx: &'a mut Cx<'_>, a: ById) -> Run<'a> {
    Box::pin(async move {
        let host = listed(cx, &a.id).await?;
        Ok(Outcome::with(
            json!({"requested": true}),
            vec![Effect::NeedCredential(host)],
        ))
    })
}

/// `browser.add_login`: the operator asks the person for a site's login;
/// the command prints the credential card's address to hand them.
pub fn add_login<'a>(cx: &'a mut Cx<'_>, a: Login) -> Run<'a> {
    Box::pin(async move {
        let host = site_of(&a.site)?;
        let _ = cx;
        Ok(Outcome::with(
            json!({"requested": true}),
            vec![Effect::NeedCredential(host)],
        ))
    })
}
