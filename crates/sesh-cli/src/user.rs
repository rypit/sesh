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
        Some(e) => Some(checked_email(&users, name, e)?),
        None => None,
    };
    let hex = sesh_core::util::random_hex(4)?;
    let topic = format!("sesh-{name}-{hex}");
    users.users.push(User {
        name: name.into(),
        topic: topic.clone(),
        email: email.clone(),
        webui_id: None,
        home: None,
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

/// A normalized email no other user has (specs/016 FR-001).
fn checked_email(users: &UsersFile, name: &str, email: &str) -> Result<String> {
    let Some(e) = normalize_email(email) else {
        bail!("{email:?} isn't an email address");
    };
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
    let e = checked_email(&users, name, email)?;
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

pub fn remove(dir: &Path, name: &str) -> Result<String> {
    let owned: Vec<String> = crate::agent::load(dir)?
        .agents
        .into_iter()
        .filter(|a| a.owner == name)
        .map(|a| a.name)
        .collect();
    if !owned.is_empty() {
        bail!(
            "{name} still owns {}; remove them first with `sesh agent remove <name>`",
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
    // Their Open WebUI chat key (specs/022): nothing posts as them now.
    s.remove(&crate::secrets::chat_key(name));
    s.save(dir)?;
    Ok(format!(
        "removed user {name}. Run `sesh up` to update the approval channel."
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
            format!("{}  {}  {link}", u.name, u.topic)
        })
        .collect())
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
        remove(&d, "ana").unwrap();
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
        assert!(remove(&d, "ana").is_err());
    }

    #[test]
    fn agents_need_a_known_owner_and_keep_their_user() {
        let d = tempdir("owner");
        assert!(crate::agent::add(&d, "a1", &["search".into()], "ana", None).is_err());
        add(&d, "ana", None).unwrap();
        assert!(
            crate::agent::add(&d, "a1", &["search".into()], "ana", None)
                .unwrap()
                .contains("for ana")
        );
        let e = remove(&d, "ana").unwrap_err().to_string();
        assert!(e.contains("still owns a1"), "FR-009: {e}");
        crate::agent::remove(&d, "a1").unwrap();
        remove(&d, "ana").unwrap();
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
