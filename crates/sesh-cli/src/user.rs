//! `sesh user add|link|unlink|remove|list` (specs/005 and specs/016
//! contracts/cli.md): users, each with their own approval topic, ntfy
//! reader account, and optionally a link to their Open WebUI account.
//! Every agent and everything it reaches is one user's.

use crate::agent::gateway_dir;
use crate::secrets::{self, Secrets};
use anyhow::{Result, bail};
use sesh_core::{
    RESERVED_USER_NAMES, User, UsersFile, normalize_email, reserved_user_name, valid_user_name,
};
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

pub fn add(dir: &Path, name: &str, email: Option<&str>) -> Result<Vec<String>> {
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
    let email = match email {
        Some(e) => Some(checked_email(dir, &users, name, e)?),
        None => None,
    };
    let hex = sesh_core::util::random_hex(4)?;
    let topic = format!("sesh-{name}-{hex}");
    users.users.push(User {
        name: name.into(),
        topic: topic.clone(),
        email: email.clone(),
        webui_id: None,
        language: None,
        units: None,
        dates: None,
    });
    std::fs::create_dir_all(gateway_dir(dir))?;
    users.save(&gateway_dir(dir))?;
    let mut s = Secrets::load(dir)?;
    s.set(&password_key(name), &secrets::random_token()?);
    s.save(dir)?;
    let mut out = vec![
        format!("added user {name}; approvals go to ntfy topic {topic}"),
        format!(
            "they subscribe in the ntfy app as {} with the password {} in secrets.env (not shown); run `sesh up` to apply",
            crate::ntfy::reader_name(name),
            password_key(name)
        ),
    ];
    if let Some(e) = email {
        out.push(linked_line(name, &e));
    }
    Ok(out)
}

/// A normalized email no other user has (specs/016 FR-001), and not the
/// chat's admin account, which is no one's (ADR 0067).
fn checked_email(dir: &Path, users: &UsersFile, name: &str, email: &str) -> Result<String> {
    let Some(e) = normalize_email(email) else {
        bail!("{email:?} isn't an email address");
    };
    let admin = Secrets::load(dir)?
        .get(secrets::WEBUI_ADMIN_EMAIL)
        .and_then(normalize_email);
    if admin.as_deref() == Some(e.as_str()) {
        bail!(
            "{e} is the chat's admin account, which is no one's; link {name} to their own Open WebUI account"
        );
    }
    if let Some(other) = users
        .users
        .iter()
        .find(|u| u.name != name && u.email.as_deref() == Some(e.as_str()))
    {
        bail!("{} is already linked to {e}", other.name);
    }
    Ok(e)
}

fn linked_line(name: &str, email: &str) -> String {
    format!("linked {name} to {email}; run `sesh up` to find their Open WebUI account")
}

/// Links a user to their Open WebUI account by email; `sesh up` finds the
/// account. A changed email forgets the old account id.
pub fn link(dir: &Path, name: &str, email: &str) -> Result<String> {
    let mut users = load(dir)?;
    let e = checked_email(dir, &users, name, email)?;
    let Some(u) = users.users.iter_mut().find(|u| u.name == name) else {
        bail!("no user named {name}");
    };
    if u.email.as_deref() != Some(e.as_str()) {
        u.webui_id = None;
    }
    u.email = Some(e.clone());
    users.save(&gateway_dir(dir))?;
    Ok(linked_line(name, &e))
}

pub fn unlink(dir: &Path, name: &str) -> Result<String> {
    let mut users = load(dir)?;
    let Some(u) = users.users.iter_mut().find(|u| u.name == name) else {
        bail!("no user named {name}");
    };
    u.email = None;
    u.webui_id = None;
    users.save(&gateway_dir(dir))?;
    Ok(format!(
        "unlinked {name}; their agents can't be reached from the chat until they're linked again (run `sesh up`)"
    ))
}

/// The folders of people removed since the last `sesh up`, by digest:
/// dropped once the gateway no longer mounts them (specs/108).
pub const DROPPED: &str = "dropped-folders";

/// The folders waiting to be dropped.
pub fn dropped(dir: &Path) -> Result<Vec<String>> {
    match std::fs::read_to_string(gateway_dir(dir).join(DROPPED)) {
        Ok(s) => Ok(s
            .lines()
            .filter(|l| l.len() == 32 && l.bytes().all(|b| b.is_ascii_hexdigit()))
            .map(String::from)
            .collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e.into()),
    }
}

/// Clears the list once each was dropped.
pub fn clear_dropped(dir: &Path) -> Result<()> {
    match std::fs::remove_file(gateway_dir(dir).join(DROPPED)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// Removes a user who owns no agents. Their folder (memory, files, and
/// its history) goes for good at the next `sesh up`, so it asks first:
/// without `yes` it changes nothing and says what would go.
pub fn remove(dir: &Path, name: &str, yes: bool) -> Result<String> {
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
    if !users.users.iter().any(|u| u.name == name) {
        bail!("no user named {name}");
    }
    if !yes {
        bail!(
            "removing {name} deletes their folder (their memory and files, with every version) for good at the next `sesh up`; run `sesh user remove {name} --yes` to go ahead"
        );
    }
    users.users.retain(|u| u.name != name);
    users.save(&gateway_dir(dir))?;
    let mut list = dropped(dir)?;
    list.push(sesh_core::owner_folder(name));
    list.dedup();
    std::fs::write(gateway_dir(dir).join(DROPPED), list.join("\n") + "\n")?;
    let mut s = Secrets::load(dir)?;
    s.remove(&password_key(name));
    // Their Open WebUI chat key (specs/022): nothing posts as them now.
    s.remove(&crate::secrets::chat_key(name));
    s.save(dir)?;
    Ok(format!(
        "removed user {name}. Run `sesh up` to update the approval channel; it deletes their folder."
    ))
}

/// One line per user: name, topic, and their Open WebUI link as of the
/// last `sesh up` (specs/016 contracts/cli.md).
pub fn list(dir: &Path) -> Result<Vec<String>> {
    Ok(load(dir)?
        .users
        .iter()
        .map(|u| {
            let link = match (&u.email, &u.webui_id) {
                (Some(e), Some(_)) => format!("{e} (Open WebUI account found)"),
                (Some(e), None) => {
                    format!("{e} (no Open WebUI account found yet: create it, then `sesh up`)")
                }
                (None, _) => format!("not linked (`sesh user link {} --email …`)", u.name),
            };
            format!("{}  {}  {link}{}", u.name, u.topic, settings_text(u))
        })
        .collect())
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

/// Sets or clears what describes a user to their agents. Their topic,
/// email and account link are untouched; a value that breaks its rule is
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

    fn tempdir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sesh-user-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        crate::secrets::ensure_private_dir(&d).unwrap();
        d
    }

    #[test]
    fn removing_a_person_asks_then_drops_their_volume() {
        // specs/108 T015: without --yes nothing changes; with it, their
        // folder is listed to go at the next `sesh up`.
        let d = tempdir("remove");
        add(&d, "ana", None).unwrap();
        add(&d, "ben", None).unwrap();
        let e = remove(&d, "ana", false).unwrap_err().to_string();
        assert!(e.contains("--yes"), "{e}");
        assert_eq!(load(&d).unwrap().users.len(), 2);
        assert!(dropped(&d).unwrap().is_empty());
        remove(&d, "ana", true).unwrap();
        assert_eq!(load(&d).unwrap().users.len(), 1);
        assert_eq!(dropped(&d).unwrap(), vec![sesh_core::owner_folder("ana")]);
        clear_dropped(&d).unwrap();
        assert!(dropped(&d).unwrap().is_empty());
    }

    #[test]
    fn adding_a_person_adds_their_volume_to_the_gateway() {
        // specs/108 T015: the overlay mounts a volume per person, named by
        // the digest, never the name.
        let y = crate::up::compose::folders_overlay(&["ana".into(), "ben".into()]);
        let (a, b) = (
            sesh_core::owner_folder("ana"),
            sesh_core::owner_folder("ben"),
        );
        assert!(
            y.contains(&format!("      - folder-{a}:/folders/{a}\n")),
            "{y}"
        );
        assert!(y.contains(&format!("  folder-{b}: {{}}\n")), "{y}");
        assert!(!y.contains("ana") && !y.contains("ben"), "{y}");
        assert!(crate::up::compose::folders_overlay(&[]).contains("services: {}"));
    }

    #[test]
    fn set_changes_only_what_describes_the_person() {
        // specs/024 US4 scenarios 3 and 4.
        let d = tempdir("set");
        add(&d, "ana", Some("ana@example.org")).unwrap();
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
        assert_eq!(
            (&u.name, &u.topic, &u.email, &u.webui_id),
            (&before.name, &before.topic, &before.email, &before.webui_id)
        );
        assert_eq!(u.language.as_deref(), Some("Norwegian"));
        assert!(list(&d).unwrap()[0].ends_with("replies in Norwegian, units imperial, dates ymd"));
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
        let out = add(&d, "ana", None).unwrap();
        assert!(out[0].contains("sesh-ana-"));
        let pw = Secrets::load(&d)
            .unwrap()
            .get("NTFY_PASSWORD_ANA")
            .unwrap()
            .to_string();
        assert!(
            !out.join(" ").contains(&pw),
            "the password is never printed"
        );
        assert!(add(&d, "ana", None).is_err());
        let e = add(&d, "gateway", None).unwrap_err().to_string();
        assert!(
            e.contains("gateway") && e.contains("reserved"),
            "a clear error: {e}"
        );
        assert!(add(&d, "Bad", None).is_err());
        assert_eq!(list(&d).unwrap().len(), 1);
        // specs/022: a chat key `sesh up` issued for them goes too.
        let mut s = Secrets::load(&d).unwrap();
        s.set(&crate::secrets::chat_key("ana"), "sk-test-chat-key");
        s.save(&d).unwrap();
        remove(&d, "ana", true).unwrap();
        assert!(list(&d).unwrap().is_empty());
        assert!(
            Secrets::load(&d)
                .unwrap()
                .get("WEBUI_CHAT_KEY_ANA")
                .is_none()
        );
        assert!(
            Secrets::load(&d)
                .unwrap()
                .get("NTFY_PASSWORD_ANA")
                .is_none()
        );
        assert!(remove(&d, "ana", true).is_err());
    }

    #[test]
    fn agents_need_a_known_owner_and_keep_their_user() {
        let d = tempdir("owner");
        assert!(crate::agent::add(&d, "a1", &["web".into()], "ana", None).is_err());
        add(&d, "ana", None).unwrap();
        assert!(
            crate::agent::add(&d, "a1", &["web".into()], "ana", None)
                .unwrap()
                .contains("added agent ana/a1, id ")
        );
        let e = remove(&d, "ana", true).unwrap_err().to_string();
        assert!(e.contains("still owns ana/a1"), "FR-009: {e}");
        crate::agent::remove(&d, "ana/a1").unwrap();
        remove(&d, "ana", true).unwrap();
    }

    #[test]
    fn household_is_an_ordinary_name() {
        let d = tempdir("hh");
        add(&d, "household", None).unwrap();
        assert!(list(&d).unwrap()[0].starts_with("household  sesh-household-"));
    }

    #[test]
    fn links_are_by_email_one_per_user_and_listed() {
        let d = tempdir("link");
        let out = add(&d, "ana", Some(" Ana@Example.org ")).unwrap();
        assert!(out[2].contains("linked ana to ana@example.org"), "{out:?}");
        add(&d, "ben", None).unwrap();
        let e = link(&d, "ben", "ana@example.org").unwrap_err().to_string();
        assert!(e.contains("ana is already linked"), "{e}");
        assert!(link(&d, "ben", "not-an-email").is_err());
        assert!(link(&d, "zed", "z@example.org").is_err());
        link(&d, "ben", "ben@example.org").unwrap();
        // ADR 0067: nobody is linked to the admin account.
        let mut s = Secrets::load(&d).unwrap();
        s.set(secrets::WEBUI_ADMIN_EMAIL, "admin@sesh.local");
        s.save(&d).unwrap();
        let e = link(&d, "ben", "Admin@sesh.local").unwrap_err().to_string();
        assert!(
            e.contains("the chat's admin account, which is no one's"),
            "{e}"
        );
        assert!(add(&d, "cy", Some("admin@sesh.local")).is_err());
        // `sesh up` found ana's account; a new email forgets it.
        let mut f = load(&d).unwrap();
        f.users[0].webui_id = Some("id-ana".into());
        f.save(&gateway_dir(&d)).unwrap();
        let l = list(&d).unwrap();
        assert!(
            l[0].ends_with("ana@example.org (Open WebUI account found)"),
            "{l:?}"
        );
        assert!(l[1].contains("no Open WebUI account found yet"), "{l:?}");
        link(&d, "ana", "ana2@example.org").unwrap();
        assert_eq!(load(&d).unwrap().users[0].webui_id, None);
        link(&d, "ana", "ana2@example.org").unwrap();
        unlink(&d, "ben").unwrap();
        assert!(list(&d).unwrap()[1].contains("not linked (`sesh user link ben --email …`)"));
    }
}
