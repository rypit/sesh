//! `users-signin` (specs/123): each user who owns an agent with a
//! runtime has a way to sign in to the chat app, as the gateway's admin
//! port says. Each warning names the user and the fix.

use super::*;
use sesh_core::UsersFile;

pub(super) fn signin_check(
    secrets: &Secrets,
    http: &dyn Http,
    users: &UsersFile,
    owners: &[String],
) -> Check {
    const ID: &str = "users-signin";
    let Some(token) = secrets.get("SESH_GATEWAY_ADMIN_TOKEN") else {
        return Check::warn(ID, "no gateway admin token", "run `sesh init`");
    };
    let mut problems = vec![];
    let mut fixes = vec![];
    for u in users
        .users
        .iter()
        .filter(|u| owners.iter().any(|o| o == &u.name))
    {
        let url = format!("{}/users/{}/signin", crate::admin::admin_url(), u.name);
        match http.get(&url, Some(token)) {
            Ok(r) if r.status == 200 => {
                let none = r.body["methods"].as_array().is_none_or(|m| m.is_empty());
                if none {
                    problems.push(format!("{} hasn't signed in to the chat yet", u.name));
                    fixes.push(format!(
                        "`sesh user link {}` and send them the link",
                        u.name
                    ));
                }
            }
            Ok(r) => {
                return Check::warn(
                    ID,
                    format!("the gateway answered {} for {}'s sign-in", r.status, u.name),
                    "run `sesh up`",
                );
            }
            Err(e) => {
                return Check::warn(
                    ID,
                    format!("can't ask the gateway how people sign in: {e}"),
                    "run `sesh up`",
                );
            }
        }
    }
    if problems.is_empty() {
        Check::pass(ID, "every agent's owner can sign in to the chat")
    } else {
        Check::warn(ID, problems.join("; "), fixes.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::{DownHttp, FakeHttp};

    fn user(name: &str) -> sesh_core::User {
        sesh_core::User {
            name: name.into(),
            topic: format!("t-{name}"),
            language: None,
            units: None,
            dates: None,
        }
    }

    fn secrets() -> Secrets {
        let mut s = Secrets::default();
        s.set("SESH_GATEWAY_ADMIN_TOKEN", "tok-admin");
        s
    }

    #[test]
    fn names_each_owner_who_cant_sign_in_and_the_fix() {
        let http = FakeHttp::new(|_, url, _| {
            let methods = if url.ends_with("/users/ana/signin") {
                json!([{"id": "m1", "kind": "passkey"}])
            } else {
                json!([])
            };
            (200, json!({ "methods": methods }))
        });
        let users = UsersFile {
            users: vec![user("ana"), user("ben"), user("dee")],
        };
        let owners = vec!["ana".to_string(), "ben".into()];
        let ch = signin_check(&secrets(), &http, &users, &owners);
        assert_eq!(ch.status, Status::Warn, "{ch:?}");
        assert!(ch.detail.contains("ben hasn't signed in"), "{}", ch.detail);
        assert!(!ch.detail.contains("ana") && !ch.detail.contains("dee"));
        assert!(ch.fix.unwrap().contains("`sesh user link ben`"));
        let only_ana = vec!["ana".to_string()];
        assert_eq!(
            signin_check(&secrets(), &http, &users, &only_ana).status,
            Status::Pass
        );
        // Nothing asked without owners; a gateway that doesn't answer warns.
        let none = FakeHttp::new(|_, url, _| panic!("asked {url}"));
        assert_eq!(
            signin_check(&secrets(), &none, &users, &[]).status,
            Status::Pass
        );
        let down = signin_check(&secrets(), &DownHttp, &users, &owners);
        assert_eq!(down.status, Status::Warn);
        assert!(!down.detail.contains("tok-admin"));
    }
}
