//! `webui-links` (specs/016 research.md R5): each user who owns an agent
//! with a runtime is linked to an Open WebUI account that exists, and
//! `sesh up` has recorded it. Each warning names the user and the fix.

use super::*;
use sesh_core::UsersFile;

pub(super) fn links_check(
    config: &Config,
    secrets: &Secrets,
    http: &dyn Http,
    admin: &crate::webui::AdminSession,
    users: &UsersFile,
    owners: &[String],
) -> Check {
    const ID: &str = "webui-links";
    let base = crate::webui::base_url(config.ports.webui);
    let (Some(email), Some(pw)) = (
        secrets.get(secrets::WEBUI_ADMIN_EMAIL),
        secrets.get("WEBUI_ADMIN_PASSWORD"),
    ) else {
        return Check::fail(
            ID,
            "no Open WebUI admin login in secrets.env",
            "run `sesh init`",
        );
    };
    let accounts = match admin
        .token(http, &base, email, pw)
        .and_then(|t| crate::webui::list_users(http, &base, &t))
    {
        Ok(a) => a,
        Err(e) => {
            return Check::fail(ID, e.to_string(), "check that Open WebUI is up (`sesh up`)");
        }
    };
    let mut problems = vec![];
    let mut fixes = vec![];
    for u in &users.users {
        let owns_runtime = owners.iter().any(|o| o == &u.name);
        match &u.email {
            None if owns_runtime => {
                problems.push(format!("{} isn't linked", u.name));
                fixes.push(format!("`sesh user link {} --email …`", u.name));
            }
            None => {}
            Some(e) => {
                let live: Vec<&crate::webui::Account> =
                    accounts.iter().filter(|a| &a.email == e).collect();
                match (live.as_slice(), &u.webui_id) {
                    ([], _) => {
                        problems.push(format!("{} has no Open WebUI account ({e})", u.name));
                        fixes.push(format!("create {e} in Open WebUI, then `sesh up`"));
                    }
                    ([a], Some(id)) if &a.id == id => {}
                    ([_], _) => {
                        problems.push(format!("{}'s link isn't up to date", u.name));
                        fixes.push("run `sesh up`".into());
                    }
                    _ => {
                        problems.push(format!("more than one Open WebUI account has {e}"));
                        fixes.push(format!("keep one account with {e}, then `sesh up`"));
                    }
                }
            }
        }
    }
    if problems.is_empty() {
        Check::pass(
            ID,
            "every agent's owner is linked to their Open WebUI account",
        )
    } else {
        fixes.dedup();
        Check::warn(ID, problems.join("; "), fixes.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::FakeHttp;

    fn user(name: &str, email: Option<&str>, id: Option<&str>) -> sesh_core::User {
        sesh_core::User {
            name: name.into(),
            topic: format!("t-{name}"),
            email: email.map(String::from),
            webui_id: id.map(String::from),
            home: None,
            language: None,
            units: None,
            dates: None,
        }
    }

    fn webui() -> FakeHttp {
        FakeHttp::new(|_, url, _| {
            if url.ends_with("/signin") {
                return (200, json!({"token": "t"}));
            }
            (
                200,
                json!({"total": 1, "users": [{"id": "id-ana", "email": "ana@x.org"}]}),
            )
        })
    }

    fn setup() -> (Config, Secrets) {
        let mut s = Secrets::default();
        s.set(secrets::WEBUI_ADMIN_EMAIL, "admin@sesh.test");
        s.set("WEBUI_ADMIN_PASSWORD", "pw-admin-1");
        (Config::new("http://m", "m"), s)
    }

    #[test]
    fn names_every_gap_and_its_fix_in_one_run() {
        let (c, s) = setup();
        let users = UsersFile {
            users: vec![
                user("ana", Some("ana@x.org"), Some("id-ana")),
                user("ben", Some("ben@x.org"), None),
                user("cy", None, None),
                user("dee", None, None),
            ],
        };
        let owners = vec!["ana".to_string(), "cy".into()];
        let ch = links_check(&c, &s, &webui(), &Default::default(), &users, &owners);
        assert_eq!(ch.status, Status::Warn, "{ch:?}");
        assert!(
            ch.detail.contains("ben has no Open WebUI account")
                && ch.detail.contains("cy isn't linked")
        );
        assert!(!ch.detail.contains("dee"), "dee owns no runtime agent");
        let fix = ch.fix.clone().unwrap_or_default();
        assert!(
            fix.contains("create ben@x.org in Open WebUI") && fix.contains("sesh user link cy")
        );
        let ok = UsersFile {
            users: vec![user("ana", Some("ana@x.org"), Some("id-ana"))],
        };
        assert_eq!(
            links_check(&c, &s, &webui(), &Default::default(), &ok, &owners).status,
            Status::Pass
        );
        let stale = UsersFile {
            users: vec![user("ana", Some("ana@x.org"), Some("old"))],
        };
        let ch = links_check(&c, &s, &webui(), &Default::default(), &stale, &owners);
        assert!(ch.fix.unwrap_or_default().contains("run `sesh up`"));
    }

    #[test]
    fn a_refused_sign_in_fails_without_a_value() {
        let (c, s) = setup();
        let http = FakeHttp::new(|_, _, _| (400, json!({})));
        let ch = links_check(
            &c,
            &s,
            &http,
            &Default::default(),
            &UsersFile::default(),
            &[],
        );
        assert_eq!(ch.status, Status::Fail);
        assert!(!ch.detail.contains("pw-admin-1"));
    }
}
