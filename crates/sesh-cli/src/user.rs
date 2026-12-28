//! `sesh user add|link|set|remove|list` (specs/005, specs/016 and
//! specs/123 contracts/cli.md): users, each with their own approval
//! topic and ntfy reader account, who sign in to the chat app from a
//! first sign-in link. Every agent and everything it reaches is one
//! user's.

use crate::admin;
use crate::agent::gateway_dir;
use crate::host::http::Http;
use crate::secrets::{self, Secrets};
use anyhow::{Result, bail};
use serde_json::json;
use sesh_core::{RESERVED_USER_NAMES, User, UsersFile, reserved_user_name, valid_user_name};
use std::path::Path;

/// `secrets.env` key for a user's ntfy password.
pub fn password_key(name: &str) -> String {
    format!(
        "NTFY_PASSWORD_{}",
        name.to_ascii_uppercase().replace('-', "_")
    )
}

pub fn load(dir: &Path) -> Result<UsersFile> {
    UsersFile::load(&gateway_dir(dir))
}

/// `sesh user add` (specs/123 contracts/cli.md): adds the user, then,
/// when the stack is up, prints the link they first sign in with.
pub fn add(dir: &Path, http: &dyn Http, name: &str) -> Result<Vec<String>> {
    let topic = add_record(dir, name)?;
    let mut out = match first_link(dir, http, name) {
        Ok(Some(url)) => vec![
            format!("added {name}. Send them this link; it works once, for 24 hours:"),
            url,
        ],
        Ok(None) => vec![format!(
            "added {name}. The stack isn't up, so there is no sign-in link yet: run `sesh user link {name}` after `sesh up`"
        )],
        // Added all the same: the link can be asked for again.
        Err(e) => vec![format!(
            "added {name}, but no sign-in link was made ({e:#}); run `sesh user link {name}` after `sesh up`"
        )],
    };
    out.push(ntfy_line(name, &topic));
    Ok(out)
}

/// Adds the user and their approval topic and ntfy password to the
/// files, and returns the topic. `sesh setup` adds its first person
/// this way, before the stack is up.
pub fn add_record(dir: &Path, name: &str) -> Result<String> {
    if reserved_user_name(name) {
        bail!(
            "`{name}` is reserved (sesh uses it for its own service accounts); pick another user name"
        );
    }
    if !valid_user_name(name) {
        bail!(
            "user names are a-z, 0-9 and -, start with a letter, up to 32 characters, and can't be {}",
            RESERVED_USER_NAMES.join(" or ")
        );
    }
    let mut users = load(dir)?;
    if users.get(name).is_some() {
        bail!("user {name} already exists");
    }
    let hex = sesh_core::util::random_hex(4)?;
    let topic = format!("sesh-{name}-{hex}");
    users.users.push(User {
        name: name.into(),
        topic: topic.clone(),
        language: None,
        units: None,
        dates: None,
    });
    std::fs::create_dir_all(gateway_dir(dir))?;
    users.save(&gateway_dir(dir))?;
    let mut s = Secrets::load(dir)?;
    s.set(&password_key(name), &secrets::random_token()?);
    s.save(dir)?;
    Ok(topic)
}

/// How the person gets their approvals (the password is never shown).
fn ntfy_line(name: &str, topic: &str) -> String {
    format!(
        "approvals go to ntfy topic {topic}: they subscribe in the ntfy app as {} with the password {} in secrets.env (not shown); run `sesh up` to apply",
        crate::ntfy::reader_name(name),
        password_key(name)
    )
}

/// `sesh user link` (contracts/cli.md): a new first sign-in link; every
/// older one of theirs stops working, and nothing else of theirs changes.
pub fn link(dir: &Path, http: &dyn Http, name: &str) -> Result<Vec<String>> {
    if load(dir)?.get(name).is_none() {
        bail!("no user named {name}; see `sesh user list`");
    }
    match first_link(dir, http, name)? {
        Some(url) => Ok(vec![
            format!(
                "a new sign-in link for {name}; it works once, for 24 hours, and their older links no longer work:"
            ),
            url,
        ]),
        None => bail!("{}, then `sesh user link {name}`", admin::UNREACHABLE),
    }
}

/// A new first sign-in link from the gateway's admin port, on the chat
/// app's address; `None` when the gateway doesn't answer (the stack is
/// down, or was never started). The token is only ever printed.
fn first_link(dir: &Path, http: &dyn Http, name: &str) -> Result<Option<String>> {
    let Ok(token) = admin::admin_token(dir) else {
        return Ok(None);
    };
    let url = format!("{}/users/{name}/link", admin::admin_url());
    let Ok(r) = http.post(&url, Some(&token), &json!({})) else {
        return Ok(None);
    };
    match r.status {
        200 => {}
        404 => bail!("the gateway doesn't know {name} yet; run `sesh up`"),
        401 | 403 => bail!("the gateway refused the admin token; run `sesh up`"),
        s => bail!("the gateway answered {s}"),
    }
    let Some(path) = r.body["path"].as_str().filter(|p| p.starts_with("/first#")) else {
        bail!("the gateway's answer held no sign-in link");
    };
    Ok(Some(format!("{}{path}", app_url(dir)?)))
}

/// Where people open the chat app (contracts/cli.md): the first https
/// origin in `[gateway] app_origins`, else this host's loopback.
fn app_url(dir: &Path) -> Result<String> {
    if !dir.join(crate::config::FILE_NAME).exists() {
        return Ok(format!("http://127.0.0.1:{}", crate::layout::APP_PORT));
    }
    Ok(crate::config::Config::load(dir)?.app_url())
}

pub fn remove(dir: &Path, name: &str) -> Result<String> {
    let owned: Vec<String> = crate::agent::load(dir)?
        .agents
        .into_iter()
        .filter(|a| a.owner == name)
        .map(|a| crate::agent::reference(&a))
        .collect();
    if !owned.is_empty() {
        bail!(
            "{name} still owns {}; remove them first with `sesh agent remove <owner>/<name>`",
            owned.join(", ")
        );
    }
    let mut users = load(dir)?;
    let before = users.users.len();
    users.users.retain(|u| u.name != name);
    if users.users.len() == before {
        bail!("no user named {name}");
    }
    users.save(&gateway_dir(dir))?;
    let mut s = Secrets::load(dir)?;
    s.remove(&password_key(name));
    s.save(dir)?;
    Ok(format!(
        "removed user {name}. Run `sesh up` to update the approval channel."
    ))
}

/// One line per user: name, topic, how they sign in (contracts/cli.md),
/// and their own settings.
pub fn list(dir: &Path, http: &dyn Http) -> Result<Vec<String>> {
    let users = load(dir)?;
    let token = admin::admin_token(dir).ok();
    // Once the gateway doesn't answer, no other user is asked.
    let mut up = token.is_some();
    let mut out = vec![];
    for u in &users.users {
        let signin = if up {
            let url = format!("{}/users/{}/signin", admin::admin_url(), u.name);
            match http.get(&url, token.as_deref()) {
                Ok(r) if r.status == 200 => signin_text(&r.body),
                Ok(_) => "unknown".to_string(),
                Err(_) => {
                    up = false;
                    "unknown".to_string()
                }
            }
        } else {
            "unknown".to_string()
        };
        // Their zone and where it came from, never a location (specs/124).
        let zone = if up {
            let url = format!("{}/users/{}/zone", admin::admin_url(), u.name);
            match http.get(&url, token.as_deref()) {
                Ok(r) if r.status == 200 => zone_text(&r.body),
                _ => "unknown".to_string(),
            }
        } else {
            "unknown".to_string()
        };
        out.push(format!(
            "{}  {}  sign-in: {signin}  zone: {zone}{}",
            u.name,
            u.topic,
            settings_text(u)
        ));
    }
    Ok(out)
}

/// A person's zone as the list shows it: `America/New_York (browser)`,
/// `Europe/Oslo (operator)`, or `none given (UTC)`.
fn zone_text(body: &serde_json::Value) -> String {
    match (body["zone"].as_str(), body["from"].as_str()) {
        (Some(z), Some("page")) => format!("{z} (browser)"),
        (Some(z), Some(from)) => format!("{z} ({from})"),
        _ => "none given (UTC)".to_string(),
    }
}

/// Sets a person's zone through the gateway (specs/124 contracts/cli.md):
/// an IANA name it knows; the next request from their browser replaces
/// it.
pub fn set_zone(dir: &Path, http: &dyn Http, name: &str, zone: &str) -> Result<String> {
    if !sesh_core::time::known_zone(zone) {
        bail!("{zone:?} is not a time zone (an IANA name, like Europe/Oslo)");
    }
    if !load(dir)?.users.iter().any(|u| u.name == name) {
        bail!("no user named {name}");
    }
    let token = admin::admin_token(dir).map_err(|_| anyhow::anyhow!(admin::UNREACHABLE))?;
    let url = format!("{}/users/{name}/zone", admin::admin_url());
    let r = http
        .post(&url, Some(&token), &json!({"zone": zone}))
        .map_err(|_| anyhow::anyhow!(admin::UNREACHABLE))?;
    match r.status {
        200 => Ok(format!(
            "{name}'s zone is {zone}, until their browser sends another."
        )),
        400 => bail!("the gateway doesn't know the zone {zone}"),
        404 => bail!("the gateway doesn't know {name} yet; run `sesh up`"),
        401 | 403 => bail!("the gateway refused the admin token; run `sesh up`"),
        s => bail!("the gateway answered {s}"),
    }
}

/// How a user signs in, from the admin port's `methods`: `password`,
/// `passkey ×2`, `password, passkey`, or `not yet`.
fn signin_text(body: &serde_json::Value) -> String {
    let methods = body["methods"].as_array().cloned().unwrap_or_default();
    let count = |kind: &str| methods.iter().filter(|m| m["kind"] == kind).count();
    let mut parts = vec![];
    for kind in ["password", "passkey"] {
        match count(kind) {
            0 => {}
            1 => parts.push(kind.to_string()),
            n => parts.push(format!("{kind} ×{n}")),
        }
    }
    if parts.is_empty() {
        "not yet".into()
    } else {
        parts.join(", ")
    }
}

/// A user's own settings as `sesh user list` shows them (specs/024), or
/// nothing when none is set.
fn settings_text(u: &sesh_core::User) -> String {
    let mut parts = vec![];
    if let Some(l) = &u.language {
        parts.push(format!("replies in {l}"));
    }
    if let Some(x) = u.units {
        parts.push(format!("units {}", x.as_str()));
    }
    if let Some(x) = u.dates {
        parts.push(format!("dates {}", x.as_str()));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("  {}", parts.join(", "))
    }
}

/// What `sesh user set` changes (specs/024 contracts/pages-and-cli.md).
/// For each: `None` leaves it, `Some(None)` clears it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    pub language: Option<Option<String>>,
    pub units: Option<Option<sesh_core::Units>>,
    pub dates: Option<Option<sesh_core::Dates>>,
}

/// A value, or the flag that clears it.
pub fn option<T>(value: Option<T>, clear: bool) -> Option<Option<T>> {
    if clear { Some(None) } else { value.map(Some) }
}

pub fn parse_units(s: &str) -> std::result::Result<sesh_core::Units, String> {
    match s {
        "metric" => Ok(sesh_core::Units::Metric),
        "imperial" => Ok(sesh_core::Units::Imperial),
        _ => Err("units are metric or imperial".into()),
    }
}

pub fn parse_dates(s: &str) -> std::result::Result<sesh_core::Dates, String> {
    match s {
        "dmy" => Ok(sesh_core::Dates::Dmy),
        "mdy" => Ok(sesh_core::Dates::Mdy),
        "ymd" => Ok(sesh_core::Dates::Ymd),
        _ => Err("dates are dmy, mdy or ymd".into()),
    }
}

/// Sets or clears what describes a user to their agents. Their topic
/// and sign-in are untouched; a value that breaks its rule is
/// refused and nothing is written.
pub fn set(dir: &Path, name: &str, change: &Settings) -> Result<String> {
    if *change == Settings::default() {
        bail!("nothing to change: give --language, --units or --dates (or --no-… to clear one)");
    }
    let mut users = load(dir)?;
    let Some(u) = users.users.iter_mut().find(|u| u.name == name) else {
        bail!("no user named {name}");
    };
    if let Some(v) = &change.language {
        u.language = v.clone();
    }
    if let Some(v) = change.units {
        u.units = v;
    }
    if let Some(v) = change.dates {
        u.dates = v;
    }
    let shown = settings_text(u);
    users.save(&gateway_dir(dir))?;
    Ok(if shown.is_empty() {
        format!("{name}: every setting is at its default. Run `sesh up` to apply it.")
    } else {
        format!("{name}:{shown}. Run `sesh up` to apply it.")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::{DownHttp, FakeHttp};
    use serde_json::{Value, json};

    fn tempdir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sesh-user-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        crate::secrets::ensure_private_dir(&d).unwrap();
        d
    }

    /// An install whose stack has been started: it has its admin token.
    fn installed(name: &str) -> std::path::PathBuf {
        let d = tempdir(name);
        let mut s = Secrets::load(&d).unwrap();
        s.set("SESH_GATEWAY_ADMIN_TOKEN", "tok-admin");
        s.save(&d).unwrap();
        d
    }

    /// The admin port: a new link for each `link`, and `methods` for each
    /// user's `signin`.
    fn gateway(methods: Value) -> FakeHttp {
        let n = std::cell::Cell::new(0);
        FakeHttp::new(move |method, url, _| {
            if method == "POST" && url.ends_with("/admin/users/ana/link") {
                n.set(n.get() + 1);
                return (200, json!({"path": format!("/first#tok-{}", n.get())}));
            }
            if method == "GET" && url.ends_with("/signin") {
                let who = url.rsplit('/').nth(1).unwrap_or("");
                return match methods.get(who) {
                    Some(m) => (200, json!({"methods": m})),
                    None => (404, json!({"message": "no such user"})),
                };
            }
            // specs/124: Ana's zone came from her browser, Ben's from the
            // operator, Cy gave none.
            if method == "GET" && url.ends_with("/zone") {
                let who = url.rsplit('/').nth(1).unwrap_or("");
                return match who {
                    "ana" => (200, json!({"zone": "America/New_York", "from": "page"})),
                    "ben" => (200, json!({"zone": "Europe/Oslo", "from": "operator"})),
                    "cy" => (200, json!({"zone": "UTC", "from": null})),
                    _ => (404, json!({"message": "no such user"})),
                };
            }
            if method == "POST" && url.ends_with("/admin/users/ana/zone") {
                return (200, json!({"changed": true}));
            }
            (404, json!({"message": "no such user"}))
        })
    }

    #[test]
    fn add_prints_a_first_sign_in_link_on_the_apps_address() {
        // specs/123 contracts/cli.md, FR-011.
        let d = installed("add-link");
        let http = gateway(json!({}));
        let out = add(&d, &http, "ana").unwrap();
        assert_eq!(
            out[..2],
            [
                "added ana. Send them this link; it works once, for 24 hours:".to_string(),
                "http://127.0.0.1:31337/first#tok-1".to_string()
            ]
        );
        assert!(
            out[2].starts_with("approvals go to ntfy topic sesh-ana-"),
            "{out:?}"
        );
        let calls = http.calls.borrow().clone();
        assert!(
            calls.len() == 1 && calls[0].ends_with("/admin/users/ana/link"),
            "{calls:?}"
        );
        // The first https address the app is served at, when one is set.
        let mut c = crate::config::Config::new(crate::init::STUB_URL, "m");
        c.gateway.app_origins = vec![
            "http://localhost:31337".into(),
            "https://box.tail1234.ts.net".into(),
        ];
        c.save(&d).unwrap();
        let out = link(&d, &http, "ana").unwrap();
        assert_eq!(out[1], "https://box.tail1234.ts.net/first#tok-2");
        assert!(
            out[0].contains("their older links no longer work"),
            "{out:?}"
        );
        assert!(
            link(&d, &http, "zed")
                .unwrap_err()
                .to_string()
                .contains("no user named zed")
        );
    }

    #[test]
    fn with_the_stack_down_add_says_to_link_after_sesh_up() {
        // contracts/cli.md: the user is added all the same.
        let d = installed("add-down");
        let out = add(&d, &DownHttp, "ana").unwrap();
        assert!(
            out[0].starts_with("added ana.")
                && out[0].contains("run `sesh user link ana` after `sesh up`"),
            "{out:?}"
        );
        assert!(load(&d).unwrap().get("ana").is_some());
        let e = link(&d, &DownHttp, "ana").unwrap_err().to_string();
        assert!(
            e.contains("run `sesh up`") && e.contains("sesh user link ana"),
            "{e}"
        );
        // Never started: no admin token, nothing asked.
        let fresh = tempdir("add-fresh");
        let none = FakeHttp::new(|_, url, _| panic!("asked {url}"));
        let out = add(&fresh, &none, "ana").unwrap();
        assert!(out[0].contains("after `sesh up`"), "{out:?}");
    }

    #[test]
    fn list_shows_how_each_user_signs_in() {
        // contracts/cli.md: whether, and how, each has signed in.
        let d = installed("list-signin");
        add_record(&d, "ana").unwrap();
        add_record(&d, "ben").unwrap();
        add_record(&d, "cy").unwrap();
        add_record(&d, "dee").unwrap();
        let pw =
            json!({"id": "m1", "kind": "password", "device": null, "added_at": 1, "used_at": 2});
        let pk = json!({"id": "m2", "kind": "passkey", "device": "iPhone", "added_at": 1, "used_at": null});
        let http = gateway(json!({"ana": [pw, pk], "ben": [pk, pk], "cy": []}));
        let l = list(&d, &http).unwrap();
        assert!(
            l[0].starts_with("ana  sesh-ana-")
                && l[0].ends_with("sign-in: password, passkey  zone: America/New_York (browser)"),
            "{l:?}"
        );
        assert!(
            l[1].ends_with("sign-in: passkey ×2  zone: Europe/Oslo (operator)"),
            "{l:?}"
        );
        assert!(
            l[2].ends_with("sign-in: not yet  zone: none given (UTC)"),
            "{l:?}"
        );
        assert!(l[3].ends_with("sign-in: unknown  zone: unknown"), "{l:?}");
        // The stack down: unknown for all, asked once.
        let l = list(&d, &DownHttp).unwrap();
        assert!(
            l.iter()
                .all(|x| x.ends_with("sign-in: unknown  zone: unknown")),
            "{l:?}"
        );
        assert_eq!(signin_text(&json!({"methods": [pw]})), "password");
    }

    #[test]
    fn a_zone_is_set_through_the_gateway_and_an_unknown_one_is_refused() {
        // specs/124 T031, contracts/cli.md.
        let d = installed("zone");
        add_record(&d, "ana").unwrap();
        let http = gateway(json!({}));
        let said = set_zone(&d, &http, "ana", "Europe/Lisbon").unwrap();
        assert_eq!(
            said,
            "ana's zone is Europe/Lisbon, until their browser sends another."
        );
        let e = set_zone(&d, &http, "ana", "Mars/Olympus")
            .unwrap_err()
            .to_string();
        assert!(e.contains("not a time zone"), "{e}");
        let e = set_zone(&d, &http, "zed", "Europe/Lisbon")
            .unwrap_err()
            .to_string();
        assert!(e.contains("no user named zed"), "{e}");
        let before =
            std::fs::read_to_string(gateway_dir(&d).join("users.toml")).unwrap_or_default();
        set_zone(&d, &http, "ana", "Europe/Lisbon").unwrap();
        let after = std::fs::read_to_string(gateway_dir(&d).join("users.toml")).unwrap_or_default();
        assert_eq!(before, after, "the users file holds no zone");
    }

    #[test]
    fn set_changes_only_what_describes_the_person() {
        // specs/024 US4 scenarios 3 and 4.
        let d = tempdir("set");
        add_record(&d, "ana").unwrap();
        let before = load(&d).unwrap().users[0].clone();
        let all = Settings {
            language: Some(Some("Norwegian".into())),
            units: Some(Some(sesh_core::Units::Imperial)),
            dates: Some(Some(sesh_core::Dates::Ymd)),
        };
        let out = set(&d, "ana", &all).unwrap();
        assert!(
            out.contains("replies in Norwegian, units imperial, dates ymd"),
            "{out}"
        );
        let u = load(&d).unwrap().users[0].clone();
        assert_eq!((&u.name, &u.topic), (&before.name, &before.topic));
        assert_eq!(u.language.as_deref(), Some("Norwegian"));
        assert!(
            list(&d, &DownHttp).unwrap()[0]
                .ends_with("replies in Norwegian, units imperial, dates ymd")
        );
        // One cleared, the rest left.
        let clear_units = Settings {
            units: Some(None),
            ..Settings::default()
        };
        set(&d, "ana", &clear_units).unwrap();
        let u = load(&d).unwrap().users[0].clone();
        assert_eq!((u.units, u.language.as_deref()), (None, Some("Norwegian")));
        // All cleared: the file is as it was.
        let none = Settings {
            language: Some(None),
            units: Some(None),
            dates: Some(None),
        };
        assert!(set(&d, "ana", &none).unwrap().contains("default"));
        assert_eq!(load(&d).unwrap().users[0], before);
        // A refused value names the rule and changes nothing.
        let long = Settings {
            language: Some(Some("l".repeat(41))),
            ..Settings::default()
        };
        let e = set(&d, "ana", &long).unwrap_err().to_string();
        assert!(e.contains("language must be 1-40"), "{e}");
        let pad = Settings {
            language: Some(Some(" nb".into())),
            ..Settings::default()
        };
        assert!(
            set(&d, "ana", &pad)
                .unwrap_err()
                .to_string()
                .contains("language must be 1-40")
        );
        assert_eq!(load(&d).unwrap().users[0], before);
        assert!(
            set(&d, "zed", &all)
                .unwrap_err()
                .to_string()
                .contains("no user named zed")
        );
        assert!(
            set(&d, "ana", &Settings::default())
                .unwrap_err()
                .to_string()
                .contains("nothing to change")
        );
        assert!(parse_units("furlongs").is_err() && parse_dates("dym").is_err());
        assert_eq!(parse_units("imperial"), Ok(sesh_core::Units::Imperial));
        assert_eq!(parse_dates("mdy"), Ok(sesh_core::Dates::Mdy));
        assert_eq!(option(Some(1), true), Some(None));
        assert_eq!(option(Some(1), false), Some(Some(1)));
        assert_eq!(option::<u8>(None, false), None);
    }

    #[test]
    fn add_list_remove() {
        let d = tempdir("alr");
        let out = add(&d, &DownHttp, "ana").unwrap();
        assert!(out.join("\n").contains("sesh-ana-"));
        let pw = Secrets::load(&d)
            .unwrap()
            .get("NTFY_PASSWORD_ANA")
            .unwrap()
            .to_string();
        assert!(
            !out.join(" ").contains(&pw),
            "the password is never printed"
        );
        assert!(add(&d, &DownHttp, "ana").is_err());
        let e = add(&d, &DownHttp, "gateway").unwrap_err().to_string();
        assert!(
            e.contains("gateway") && e.contains("reserved"),
            "a clear error: {e}"
        );
        assert!(add(&d, &DownHttp, "Bad").is_err());
        assert_eq!(list(&d, &DownHttp).unwrap().len(), 1);
        remove(&d, "ana").unwrap();
        assert!(list(&d, &DownHttp).unwrap().is_empty());
        assert!(
            Secrets::load(&d)
                .unwrap()
                .get("NTFY_PASSWORD_ANA")
                .is_none()
        );
        assert!(remove(&d, "ana").is_err());
    }

    #[test]
    fn agents_need_a_known_owner_and_keep_their_user() {
        let d = tempdir("owner");
        assert!(crate::agent::add(&d, "a1", &["web".into()], "ana", None).is_err());
        add_record(&d, "ana").unwrap();
        assert!(
            crate::agent::add(&d, "a1", &["web".into()], "ana", None)
                .unwrap()
                .contains("added agent ana/a1, id ")
        );
        let e = remove(&d, "ana").unwrap_err().to_string();
        assert!(e.contains("still owns ana/a1"), "FR-009: {e}");
        crate::agent::remove(&d, "ana/a1").unwrap();
        remove(&d, "ana").unwrap();
    }

    #[test]
    fn household_is_an_ordinary_name() {
        let d = tempdir("hh");
        add_record(&d, "household").unwrap();
        assert!(list(&d, &DownHttp).unwrap()[0].starts_with("household  sesh-household-"));
    }
}
