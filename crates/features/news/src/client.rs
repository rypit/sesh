//! news' seam (constitution VIII; ADR 0043 d9; ADR 0009): the one module
//! that reaches Miniflux, the feed service, through the core's
//! `cx.outside` only. The gateway never fetches a feed's address:
//! Miniflux fetches and parses feeds on its own networks (L-EGR-025).
//!
//! - As Miniflux's admin (`sesh-gateway`, whose password `sesh up` gives
//!   as the install's credential), it keeps one Miniflux user per person,
//!   `sesh-<owner>`, matched by exact name or made. That user's password
//!   is derived from the admin's for the owner and set when the user's
//!   own login is refused: it is never stored, logged or returned.
//! - As the person's own user, it lists, reads, adds and removes feeds,
//!   and filters every result again by that user's id: Miniflux's own
//!   filtering is never trusted (L-ISO-064).
//! - What a feed says was written by others: its markup is removed and
//!   each field and the whole result are capped (L-UNT-060).

use serde_json::{Value, json};
use sesh_gateway_core::cx::{Cx, Refusal};
use sesh_gateway_core::declare::{Outside, Words};
use sesh_gateway_core::outside::{Method, Reply, Req};
use sesh_gateway_core::seams::secrets::SecretValue;
use sesh_gateway_core::text::{cut, strip_tags};

/// Miniflux, on the gateway's `feeds` network unless the operator puts
/// it elsewhere. Adding a feed waits for Miniflux to fetch it (its own
/// limit is 20 s), so its time is longer.
pub const MINIFLUX: Outside = Outside {
    component: "miniflux",
    at: "http://miniflux:8080",
    reply_max: 2 << 20,
    secs: 35,
    gap_ms: 0,
    tools: &[],
    services: &[],
};

/// The install's credential: the password of Miniflux's admin account.
pub const ADMIN_PASSWORD: &str = "ADMIN_PASSWORD";
/// Miniflux's admin account, which `sesh up` makes for the gateway.
pub const ADMIN: &str = "sesh-gateway";

pub const URL_MAX: usize = 2000;
const TITLE_CAP: usize = 300;
const SUMMARY_CAP: usize = 1000;
/// The whole of `news.latest`'s items.
pub const RESULT_CAP: usize = 20_000;
/// Entries asked of Miniflux per read, before `since` and `limit`.
const ENTRIES_ASKED: &str = "100";

const NOT_SET_UP: Words =
    Words::new("The news service isn't set up: its admin password is not set. Nothing was done.");
const UNAVAILABLE: Words =
    Words::new("The news service is unavailable or answered with an error; nothing was done.");
const ADMIN_REFUSED: Words =
    Words::new("The news service refused the gateway's admin account; nothing was done.");
const NOT_THEIRS: Words =
    Words::new("The news service's account for this person is not one sesh may use.");
const COULDNT_ADD: Words = Words::new(
    "The news service couldn't add that feed: the address may not be a feed, or it didn't answer.",
);

// ---------------------------------------------------------------------------
// Addresses and names

/// A feed address an agent or the operator gave, checked (L-UNT-061).
pub fn check_url(raw: &str) -> Result<url::Url, Words> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > URL_MAX {
        return Err(Words::new("A feed's address must be 1 to 2000 characters."));
    }
    let Ok(url) = url::Url::parse(raw) else {
        return Err(Words::new("That isn't a web address."));
    };
    if !matches!(url.scheme(), "http" | "https") {
        return Err(Words::new("A feed's address must be http or https."));
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err(Words::new("A feed's address needs a host."));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(Words::new(
            "A feed's address can't carry a user name or password.",
        ));
    }
    Ok(url)
}

/// A feed's name: `[a-z0-9][a-z0-9-]{0,31}`.
pub fn valid_name(name: &str) -> bool {
    let mut c = name.chars();
    matches!(c.next(), Some('a'..='z' | '0'..='9'))
        && name.len() <= 32
        && c.all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == '-')
}

/// A name from the address's host: its first label, without `www.`;
/// `feed` for an address that is an IP address or gives nothing valid.
pub fn default_name(url: &url::Url) -> String {
    if !matches!(url.host(), Some(url::Host::Domain(_))) {
        return "feed".into();
    }
    let host = url.host_str().unwrap_or("").trim_start_matches("www.");
    let label = host.split('.').next().unwrap_or("");
    let name: String = label
        .chars()
        .map(|c| c.to_ascii_lowercase())
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(32)
        .collect();
    let name = name.trim_start_matches('-').to_string();
    if valid_name(&name) {
        name
    } else {
        "feed".into()
    }
}

pub const HOME_NETWORK: Words =
    Words::new("A feed can't point at the home network or the server itself; nothing was done.");
pub const NOWHERE: Words = Words::new("That feed's host doesn't resolve; nothing was done.");

/// Refuses an address whose host has no address, or any address that
/// isn't on the public internet (L-EGR-027): Miniflux resolves the name
/// again for itself, so every address must pass.
pub async fn check_public(url: &url::Url) -> Result<(), Words> {
    let ips = sesh_gateway_core::outside::addresses(url).await;
    if ips.is_empty() {
        return Err(NOWHERE);
    }
    if !ips.into_iter().all(sesh_gateway_core::outside::public) {
        return Err(HOME_NETWORK);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Text and dates

/// Outside text as plain text, at most `n` characters.
pub fn clean(s: &str, n: usize) -> String {
    cut(&strip_tags(s), n)
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn unix(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64, offset_secs: i64) -> Option<i64> {
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    Some(days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + s - offset_secs)
}

fn num(s: &str) -> Option<i64> {
    (!s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

/// RFC 3339 is ASCII-only, so anything else is refused first: every byte
/// index below is then a char boundary and slicing can't panic. A time
/// with no offset, or a bare date, is read as UTC here; [`parsed`] says
/// which it was.
fn parse_rfc3339(s: &str) -> Option<i64> {
    parsed(s).map(|(t, _)| t)
}

/// What a feed's time says: its seconds read as UTC, and whether it
/// named its offset (specs/124 FR-018): one that named none is a wall
/// time of no known zone (`Floating`), never UTC's.
pub fn parsed(s: &str) -> Option<(i64, bool)> {
    let t = parse_wall(s)?;
    let b = s.as_bytes();
    let rest = s.get(16..).unwrap_or("");
    let rest = rest
        .strip_prefix(':')
        .and_then(|r| r.get(2..))
        .map(|r| {
            r.strip_prefix('.')
                .map_or(r, |r| r.trim_start_matches(|c: char| c.is_ascii_digit()))
        })
        .unwrap_or(rest);
    let named = b.len() > 10 && !rest.is_empty();
    Some((t, named))
}

fn parse_wall(s: &str) -> Option<i64> {
    if !s.is_ascii() {
        return None;
    }
    let b = s.as_bytes();
    if b.len() < 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let (y, mo, d) = (num(&s[0..4])?, num(&s[5..7])?, num(&s[8..10])?);
    if b.len() == 10 {
        return unix(y, mo, d, 0, 0, 0, 0);
    }
    if !(b[10] == b'T' || b[10] == b't' || b[10] == b' ') || b.len() < 16 || b[13] != b':' {
        return None;
    }
    let (h, mi) = (num(&s[11..13])?, num(&s[14..16])?);
    let mut rest = &s[16..];
    let mut sec = 0;
    if let Some(r) = rest.strip_prefix(':') {
        sec = num(r.get(0..2)?)?;
        rest = &r[2..];
        if let Some(r) = rest.strip_prefix('.') {
            rest = r.trim_start_matches(|c: char| c.is_ascii_digit());
        }
    }
    let offset = match rest {
        "" | "Z" | "z" => 0,
        _ => {
            let sign = match rest.as_bytes()[0] {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let r = &rest[1..];
            let (oh, om) = match r.len() {
                5 if r.as_bytes()[2] == b':' => (num(&r[0..2])?, num(&r[3..5])?),
                4 => (num(&r[0..2])?, num(&r[2..4])?),
                _ => return None,
            };
            sign * (oh * 3600 + om * 60)
        }
    };
    unix(y, mo, d, h, mi, sec, offset)
}

/// A date (`2026-11-27`) or an RFC 3339 date-time, as Unix seconds.
pub fn parse_date(s: &str) -> Option<i64> {
    parse_rfc3339(s.trim())
}

/// `since` as the agent gave it: a date, or a time with no offset, is the
/// person's, read in their zone `zone` (specs/124 FR-019); a time with an
/// offset is that moment.
pub fn parse_since(s: &str, zone: &str) -> Option<i64> {
    let s = s.trim();
    let (t, named) = parsed(s)?;
    if named {
        return Some(t);
    }
    let wall = jiff::Timestamp::from_second(t)
        .ok()?
        .to_zoned_datetime(jiff::tz::TimeZone::UTC)
        .datetime();
    sesh_core::time::At::from_wall(wall, zone).map(|(a, _)| a.secs())
}

/// An entry's link, if it is an http(s) address and nothing else.
fn link_of(e: &Value) -> String {
    let l = e["url"].as_str().unwrap_or("").trim();
    if (l.starts_with("http://") || l.starts_with("https://"))
        && l.len() <= URL_MAX
        && !l.chars().any(char::is_whitespace)
    {
        l.to_string()
    } else {
        String::new()
    }
}

/// `latest`'s items: plain text, capped field by field and as a whole;
/// whether more were left out.
pub fn latest_items(entries: &[Value], since: Option<i64>, limit: usize) -> (Vec<Value>, bool) {
    let mut out = vec![];
    let mut size = 0;
    let mut more = false;
    let wanted = entries.iter().filter(|e| {
        since.is_none_or(|s| {
            e["published_at"]
                .as_str()
                .and_then(parse_date)
                .is_some_and(|t| t >= s)
        })
    });
    for (n, e) in wanted.enumerate() {
        if n >= limit {
            more = true;
            break;
        }
        let published = cut(e["published_at"].as_str().unwrap_or(""), 64);
        let mut v = json!({
            "title": clean(e["title"].as_str().unwrap_or(""), TITLE_CAP),
            "link": link_of(e),
            "published": published,
            "summary": clean(e["content"].as_str().unwrap_or(""), SUMMARY_CAP),
        });
        // A time the feed gave with no offset is its own wall clock, of
        // no zone sesh knows: said so, never taken as UTC (FR-018).
        if parsed(published.trim()).is_some_and(|(_, named)| !named) && published.len() > 10 {
            v["published_zone"] = json!("none given");
        }
        let len = v.to_string().len();
        if size + len > RESULT_CAP {
            more = true;
            break;
        }
        size += len;
        out.push(v);
    }
    (out, more)
}

// ---------------------------------------------------------------------------
// Miniflux

/// One person's own Miniflux user: its id, name and password.
pub struct Account {
    pub id: u64,
    user: String,
    password: SecretValue,
}

/// One of the person's feeds, as Miniflux holds it.
#[derive(Debug, Clone, PartialEq)]
pub struct Feed {
    pub id: u64,
    /// Its name: the feed's title in Miniflux, which the gateway sets.
    pub name: String,
    pub url: String,
    /// Miniflux's last update error, if any.
    pub error: Option<String>,
}

/// The person's user's password: derived from the admin's, for this
/// owner, so nothing has to be kept and every gateway derives the same.
fn derive(admin: &SecretValue, owner: &str) -> SecretValue {
    use hmac::{Hmac, KeyInit, Mac};
    use sha2::Sha256;
    let Ok(mut mac) = <Hmac<Sha256> as KeyInit>::new_from_slice(admin.expose().as_bytes()) else {
        return SecretValue::new(String::new());
    };
    mac.update(b"sesh news account\0");
    mac.update(owner.as_bytes());
    let hex: String = mac
        .finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    SecretValue::new(hex)
}

async fn send(
    cx: &Cx<'_>,
    login: (&str, &SecretValue),
    method: Method,
    path: &str,
    query: &[(&str, &str)],
    json: Option<&Value>,
) -> Result<Reply, Refusal> {
    cx.outside
        .call(
            MINIFLUX.component,
            path,
            query,
            Req {
                method: Some(method),
                json,
                basic: Some(login),
                ..Req::default()
            },
        )
        .await
}

/// The person's own Miniflux user, made or given its password when its
/// login is refused.
pub async fn account(cx: &Cx<'_>) -> Result<Account, Refusal> {
    let admin = cx.secrets.get(ADMIN_PASSWORD).await?;
    let Some(admin) = admin.filter(|v| !v.expose().is_empty()) else {
        return Err(Refusal::Unavailable(NOT_SET_UP));
    };
    let user = format!("sesh-{}", cx.owner.as_str());
    if user.eq_ignore_ascii_case(ADMIN) {
        return Err(Refusal::Outside(NOT_THEIRS));
    }
    let password = derive(&admin, cx.owner.as_str());
    for first in [true, false] {
        let r = send(cx, (&user, &password), Method::Get, "/v1/me", &[], None).await?;
        match r.status {
            200 => {
                let me = r.json().unwrap_or(Value::Null);
                if me["is_admin"].as_bool() == Some(true) {
                    return Err(Refusal::Outside(NOT_THEIRS));
                }
                let Some(id) = me["id"].as_u64() else {
                    return Err(Refusal::Outside(UNAVAILABLE));
                };
                return Ok(Account { id, user, password });
            }
            401 if first => set_up(cx, &admin, &user, &password).await?,
            _ => break,
        }
    }
    Err(Refusal::Outside(UNAVAILABLE))
}

/// `sesh secret rotate` (L-OPS-013): Miniflux's admin account, found by
/// `/v1/me` as the admin with the current password, given the new one.
/// Install-wide; each person's own password follows from the new one at
/// their next use (their login is refused, so it is set again).
pub fn rotate<'a>(
    cx: &'a mut Cx<'_>,
    new: SecretValue,
) -> futures_util::future::BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        let admin = cx.secrets.get(ADMIN_PASSWORD).await?;
        let Some(admin) = admin.filter(|v| !v.expose().is_empty()) else {
            return Err(Refusal::Unavailable(NOT_SET_UP));
        };
        let login = (ADMIN, &admin);
        let r = send(cx, login, Method::Get, "/v1/me", &[], None).await?;
        match r.status {
            200 => {}
            401 | 403 => return Err(Refusal::Outside(ADMIN_REFUSED)),
            _ => return Err(Refusal::Outside(UNAVAILABLE)),
        }
        let me = r.json().unwrap_or(Value::Null);
        let (Some(id), Some(true)) = (me["id"].as_u64(), me["is_admin"].as_bool()) else {
            return Err(Refusal::Outside(ADMIN_REFUSED));
        };
        let body = json!({"password": new.expose()});
        let r = send(
            cx,
            login,
            Method::Put,
            &format!("/v1/users/{id}"),
            &[],
            Some(&body),
        )
        .await?;
        if !r.success() {
            return Err(Refusal::Outside(UNAVAILABLE));
        }
        Ok(())
    })
}

/// As the admin: finds the person's user by exact name and sets its
/// password, or makes it.
async fn set_up(
    cx: &Cx<'_>,
    admin: &SecretValue,
    user: &str,
    password: &SecretValue,
) -> Result<(), Refusal> {
    let login = (ADMIN, admin);
    let r = send(cx, login, Method::Get, "/v1/users", &[], None).await?;
    match r.status {
        200 => {}
        401 | 403 => return Err(Refusal::Outside(ADMIN_REFUSED)),
        _ => return Err(Refusal::Outside(UNAVAILABLE)),
    }
    let users = r.json().unwrap_or(Value::Null);
    // The name exactly: a near match is someone else.
    let found = users.as_array().into_iter().flatten().find(|u| {
        u["username"]
            .as_str()
            .is_some_and(|n| n.eq_ignore_ascii_case(user))
    });
    let r = match found {
        Some(u) if u["is_admin"].as_bool() == Some(true) => {
            return Err(Refusal::Outside(NOT_THEIRS));
        }
        Some(u) => {
            let Some(id) = u["id"].as_u64() else {
                return Err(Refusal::Outside(UNAVAILABLE));
            };
            let body = json!({"password": password.expose()});
            send(
                cx,
                login,
                Method::Put,
                &format!("/v1/users/{id}"),
                &[],
                Some(&body),
            )
            .await?
        }
        None => {
            let body = json!({"username": user, "password": password.expose(), "is_admin": false});
            send(cx, login, Method::Post, "/v1/users", &[], Some(&body)).await?
        }
    };
    if !r.success() {
        return Err(Refusal::Outside(UNAVAILABLE));
    }
    Ok(())
}

async fn as_owner(
    cx: &Cx<'_>,
    a: &Account,
    method: Method,
    path: &str,
    query: &[(&str, &str)],
    json: Option<&Value>,
) -> Result<Reply, Refusal> {
    send(cx, (&a.user, &a.password), method, path, query, json).await
}

/// The person's feeds, filtered again by their user's id.
pub async fn feeds(cx: &Cx<'_>, a: &Account) -> Result<Vec<Feed>, Refusal> {
    let r = as_owner(cx, a, Method::Get, "/v1/feeds", &[], None).await?;
    if r.status != 200 {
        return Err(Refusal::Outside(UNAVAILABLE));
    }
    let v = r.json().unwrap_or(Value::Null);
    Ok(v.as_array()
        .into_iter()
        .flatten()
        .filter(|f| f["user_id"].as_u64() == Some(a.id))
        .filter_map(|f| {
            let errors = f["parsing_error_count"].as_u64().unwrap_or(0);
            Some(Feed {
                id: f["id"].as_u64()?,
                name: cut(f["title"].as_str()?, TITLE_CAP),
                url: cut(f["feed_url"].as_str().unwrap_or(""), URL_MAX),
                error: (errors > 0).then(|| {
                    clean(
                        f["parsing_error_message"]
                            .as_str()
                            .unwrap_or("update failed"),
                        200,
                    )
                }),
            })
        })
        .collect())
}

/// A feed's newest entries, filtered again by user and feed.
pub async fn entries(cx: &Cx<'_>, a: &Account, feed: &Feed) -> Result<Vec<Value>, Refusal> {
    let r = as_owner(
        cx,
        a,
        Method::Get,
        &format!("/v1/feeds/{}/entries", feed.id),
        &[
            ("order", "published_at"),
            ("direction", "desc"),
            ("limit", ENTRIES_ASKED),
        ],
        None,
    )
    .await?;
    if r.status != 200 {
        return Err(Refusal::Outside(UNAVAILABLE));
    }
    let v = r.json().unwrap_or(Value::Null);
    Ok(v["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["user_id"].as_u64() == Some(a.id) && e["feed_id"].as_u64() == Some(feed.id))
        .cloned()
        .collect())
}

/// Adds a feed to the person's own account and names it.
pub async fn create(cx: &Cx<'_>, a: &Account, url: &str, name: &str) -> Result<u64, Refusal> {
    let r = as_owner(cx, a, Method::Get, "/v1/categories", &[], None).await?;
    let category = r
        .json()
        .filter(|_| r.status == 200)
        .and_then(|c| {
            c.as_array()
                .and_then(|c| c.first())
                .and_then(|c| c["id"].as_u64())
        })
        .ok_or(Refusal::Outside(UNAVAILABLE))?;
    let body = json!({"feed_url": url, "category_id": category});
    let r = as_owner(cx, a, Method::Post, "/v1/feeds", &[], Some(&body)).await?;
    if !r.success() {
        return Err(Refusal::Outside(COULDNT_ADD));
    }
    let id = r
        .json()
        .and_then(|m| m["feed_id"].as_u64())
        .ok_or(Refusal::Outside(UNAVAILABLE))?;
    let body = json!({"title": name});
    let r = as_owner(
        cx,
        a,
        Method::Put,
        &format!("/v1/feeds/{id}"),
        &[],
        Some(&body),
    )
    .await?;
    if !r.success() {
        return Err(Refusal::Outside(UNAVAILABLE));
    }
    Ok(id)
}

/// Removes one of the person's feeds.
pub async fn delete(cx: &Cx<'_>, a: &Account, feed: &Feed) -> Result<(), Refusal> {
    let r = as_owner(
        cx,
        a,
        Method::Delete,
        &format!("/v1/feeds/{}", feed.id),
        &[],
        None,
    )
    .await?;
    if !r.success() {
        return Err(Refusal::Outside(UNAVAILABLE));
    }
    Ok(())
}
