//! `sesh agent add/remove/list` (specs/002-gateway-core/contracts/cli.md).
//!
//! The agent's token is generated here, stored only in
//! `$SESH_DATA_DIR/agents/<name>.token` (0600) for the agent's container,
//! and never printed. The gateway sees only its SHA-256, in
//! `$SESH_DATA_DIR/gateway/agents.toml`.

use crate::secrets::{self, Secrets, ensure_private_dir, random_token};
use anyhow::{Result, bail};
use sesh_core::{Agent, AgentsFile, token_hash, valid_agent_name};
use std::path::{Path, PathBuf};

/// The agent runtimes sesh can run (specs/009).
pub const RUNTIMES: [&str; 1] = [crate::runtime::NAME];

fn stub_mode(dir: &Path) -> bool {
    crate::config::Config::load(dir)
        .map(|c| crate::init::is_stub(&c))
        .unwrap_or(false)
}

pub fn gateway_dir(dir: &Path) -> PathBuf {
    dir.join("gateway")
}

pub fn token_path(dir: &Path, name: &str) -> PathBuf {
    dir.join("agents").join(format!("{name}.token"))
}

pub fn load(dir: &Path) -> Result<AgentsFile> {
    AgentsFile::load(&gateway_dir(dir))
}

/// Agents recorded with a runtime sesh doesn't run, each with the fix;
/// `sesh up` stops on any (ADR 0043 d30: no older `agents.toml` is read
/// as another).
pub fn unknown_runtimes(dir: &Path) -> Result<Vec<String>> {
    Ok(load(dir)?
        .agents
        .iter()
        .filter(|a| a.runtime.as_deref().is_some_and(|r| r != crate::runtime::NAME))
        .map(|a| {
            format!(
                "agent {} has runtime {:?}, which sesh doesn't run (only {}): `sesh agent remove {}`, then add it again",
                a.name,
                a.runtime.as_deref().unwrap_or_default(),
                crate::runtime::NAME,
                a.name
            )
        })
        .collect())
}

/// Why `owner` can't own an agent, listing the users (every agent is one
/// user's).
fn not_a_user(owner: &str, users: &sesh_core::UsersFile) -> String {
    let names: Vec<&str> = users.users.iter().map(|u| u.name.as_str()).collect();
    let known = if names.is_empty() {
        "there are no users yet".to_string()
    } else {
        format!("users: {}", names.join(", "))
    };
    if owner.is_empty() {
        format!(
            "agents are personal: pass --owner <user> ({known}; add one with `sesh user add <name>`)"
        )
    } else {
        format!(
            "agents are personal: pass --owner <user>, and {owner:?} isn't one ({known}; add one with `sesh user add <name>`)"
        )
    }
}

/// Agents whose owner isn't a user (one removed by hand), each with the
/// fix; `sesh up` stops on any.
pub fn ownerless(dir: &Path) -> Result<Vec<String>> {
    let users = sesh_core::UsersFile::load(&gateway_dir(dir))?;
    Ok(load(dir)?
        .agents
        .iter()
        .filter(|a| !users.knows(&a.owner))
        .map(|a| {
            format!(
                "agent {} has owner {:?}, which isn't a user: `sesh agent remove {}`, then add it again with `--owner <user>`",
                a.name, a.owner, a.name
            )
        })
        .collect())
}

#[cfg(test)]
pub fn add(
    dir: &Path,
    name: &str,
    features: &[String],
    owner: &str,
    runtime: Option<&str>,
) -> Result<String> {
    let served = crate::gateway_image::Served::parse(crate::host::fake::FAKE_FEATURES)?;
    add_with(
        dir,
        name,
        features,
        &served,
        owner,
        runtime,
        &Identity::default(),
    )
}

/// [`add`], with a display name and a persona (specs/024). The features
/// it may be granted are those the gateway image serves (`served`): the
/// CLI holds no list of them (ADR 0043 d25).
pub fn add_with(
    dir: &Path,
    name: &str,
    features: &[String],
    served: &crate::gateway_image::Served,
    owner: &str,
    runtime: Option<&str>,
    identity: &Identity,
) -> Result<String> {
    if let Some(r) = runtime
        && !RUNTIMES.contains(&r)
    {
        bail!(
            "unknown runtime {r:?}; the agent runtime is {}",
            crate::runtime::NAME
        );
    }
    let users = sesh_core::UsersFile::load(&gateway_dir(dir))?;
    if !users.knows(owner) {
        bail!("{}", not_a_user(owner, &users));
    }
    if !valid_agent_name(name) {
        bail!("agent names are 1-32 characters of a-z, 0-9 and - (not starting with -)");
    }
    if features.is_empty() {
        bail!("give at least one feature: {}", served.features.join(", "));
    }
    // A test-only feature only in stub mode, and not under
    // SESH_STUB_STRICT=1, whose gateway doesn't serve them (specs/013 R8).
    let test_ok = stub_mode(dir) && !crate::up::compose::strict();
    for f in features {
        if !served.features.contains(f) && !(test_ok && served.tests.contains(f)) {
            bail!(
                "the gateway serves no feature {f:?}; it serves: {}",
                served.features.join(", ")
            );
        }
    }
    let mut file = load(dir)?;
    if file.get(name).is_some() {
        bail!("agent {name} already exists; remove it first to change it");
    }
    let token = random_token()?;
    // Checked before anything is written (specs/024 data-model.md).
    let mut new = Agent {
        name: name.to_string(),
        token_sha256: token_hash(&token),
        features: features.to_vec(),
        runtime: runtime.map(str::to_string),
        scripts: false,
        owner: owner.to_string(),
        display_name: None,
        persona: None,
    };
    identity.apply(&mut new);
    new.validate_identity(&identity_limits(dir))?;
    ensure_private_dir(&dir.join("agents"))?;
    let path = token_path(dir, name);
    std::fs::write(&path, &token)?;
    restrict(&path)?;
    file.agents.push(new);
    std::fs::create_dir_all(gateway_dir(dir))?;
    file.save(&gateway_dir(dir))?;
    let mut msg = format!(
        "added agent {name} for {owner} ({}); token in {} (not shown). Run `sesh up` to apply it.",
        features.join(", "),
        path.display()
    );
    if identity.scripts == Some(true) {
        msg.push_str("\nit may send scripts, and gets an executor at the next `sesh up`");
    }
    if let Some(r) = runtime {
        // The key Open WebUI sends to the runtime (specs/009 research.md R7).
        let mut s = Secrets::load(dir)?;
        s.set(
            &secrets::agent_key(name, secrets::API_KEY),
            &random_token()?,
        );
        s.save(dir)?;
        msg.push_str(&format!(
            "\nit will run as a {r} agent after the next `sesh up`"
        ));
        if users.get(owner).is_some_and(|u| u.email.is_none()) {
            msg.push_str(&format!(
                "\n{owner} isn't linked to an Open WebUI account yet, so nobody can chat with it: `sesh user link {owner} --email …`"
            ));
        }
    }
    Ok(msg)
}

pub fn remove(dir: &Path, name: &str) -> Result<String> {
    let mut file = load(dir)?;
    let before = file.agents.len();
    file.agents.retain(|a| a.name != name);
    if file.agents.len() == before {
        bail!("no agent named {name}");
    }
    file.save(&gateway_dir(dir))?;
    let _ = std::fs::remove_file(token_path(dir, name));
    let _ = std::fs::remove_file(crate::runtime::env_path(dir, name));
    let _ = std::fs::remove_dir_all(dir.join("agents").join(name));
    let mut s = Secrets::load(dir)?;
    let api = secrets::agent_key(name, secrets::API_KEY);
    if s.get(&api).is_some() {
        // The router key is revoked in LiteLLM by the next `sesh up`,
        // which still needs it to find the key; only the API key goes now.
        s.remove(&api);
        s.save(dir)?;
    }
    Ok(format!(
        "removed agent {name}; its token no longer works. Run `sesh up` to remove what ran for it."
    ))
}

/// One line an agent: its id, owner, features, runtime and the name
/// it is shown under (specs/024; `sesh` unless the operator set one).
pub fn list(dir: &Path) -> Result<Vec<String>> {
    Ok(load(dir)?
        .agents
        .iter()
        .map(|a| {
            format!(
                "{}  {}  {}  {}  {}  shown as {}{}",
                a.name,
                a.owner,
                a.features.join(","),
                a.runtime.as_deref().unwrap_or("-"),
                if a.scripts { "scripts" } else { "no-scripts" },
                a.shown(),
                if a.persona.is_some() {
                    ", with a persona"
                } else {
                    ""
                }
            )
        })
        .collect())
}

/// What `sesh agent set` (and `add`'s options) change of an agent's
/// identity (specs/024 contracts/pages-and-cli.md). For each: `None`
/// leaves it, `Some(None)` clears it, `Some(Some(v))` sets it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Identity {
    pub display_name: Option<Option<String>>,
    pub persona: Option<Option<String>>,
    /// Whether the agent may send scripts (specs/038, ADR 0044); `None`
    /// leaves it.
    pub scripts: Option<bool>,
}

impl Identity {
    /// With the scripts grant turned on or off, or left.
    pub fn with_scripts(mut self, scripts: Option<bool>) -> Self {
        self.scripts = scripts;
        self
    }

    /// From the command line's options: a value, or the flag that clears.
    pub fn from_options(
        display_name: Option<String>,
        no_display_name: bool,
        persona: Option<String>,
        no_persona: bool,
    ) -> Self {
        Identity {
            display_name: if no_display_name {
                Some(None)
            } else {
                display_name.map(Some)
            },
            persona: if no_persona {
                Some(None)
            } else {
                persona.map(Some)
            },
            scripts: None,
        }
    }

    fn is_empty(&self) -> bool {
        self.display_name.is_none() && self.persona.is_none() && self.scripts.is_none()
    }

    fn apply(&self, a: &mut Agent) {
        if let Some(n) = &self.display_name {
            a.display_name = n.clone();
        }
        if let Some(p) = &self.persona {
            a.persona = p.clone();
        }
        if let Some(on) = self.scripts {
            a.scripts = on;
        }
    }
}

/// The limits on a display name and a persona: `sesh.toml`'s, or the
/// defaults before `sesh init`.
fn identity_limits(dir: &Path) -> sesh_core::IdentitySettings {
    crate::config::Config::load(dir)
        .map(|c| c.gateway.identity)
        .unwrap_or_default()
}

/// Sets or clears an agent's display name and persona. Nothing else of
/// the agent changes: its id, token, owner, features, runtime, secrets
/// and data stay as they are (specs/024 FR-006). A value that breaks its
/// rule is refused and nothing is written.
pub fn set(dir: &Path, name: &str, change: &Identity) -> Result<String> {
    if change.is_empty() {
        bail!(
            "nothing to change: give --display-name, --no-display-name, --persona, --no-persona or --scripts on|off"
        );
    }
    let mut file = load(dir)?;
    let Some(a) = file.agents.iter_mut().find(|a| a.name == name) else {
        bail!("no agent named {name}");
    };
    change.apply(a);
    a.validate_identity(&identity_limits(dir))?;
    let line = format!(
        "agent {name} is shown as {}{}{}. Run `sesh up` to apply it.",
        a.shown(),
        match &a.persona {
            Some(_) => ", with the persona you gave",
            None => ", with the default persona",
        },
        match change.scripts {
            Some(true) => ", and may send scripts (it gets an executor)",
            Some(false) => ", and may not send scripts (its executor is removed)",
            None => "",
        }
    );
    file.save(&gateway_dir(dir))?;
    Ok(line)
}

#[cfg(unix)]
fn restrict(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(())
}

#[cfg(not(unix))]
fn restrict(_path: &Path) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh data dir with the user ana.
    #[test]
    fn scripts_are_off_until_the_operator_turns_them_on() {
        // specs/038 FR-008 (data-model.md Agent.scripts).
        let d = tempdir("scripts");
        add(&d, "ana-main", &["web".into()], "ana", None).unwrap();
        assert!(!load(&d).unwrap().get("ana-main").unwrap().scripts);
        let text = std::fs::read_to_string(gateway_dir(&d).join("agents.toml")).unwrap();
        assert!(!text.contains("scripts"), "omitted when off: {text}");
        assert!(list(&d).unwrap()[0].contains("  no-scripts  "));
        let on = Identity::default().with_scripts(Some(true));
        let line = set(&d, "ana-main", &on).unwrap();
        assert!(line.contains("may send scripts"), "{line}");
        assert!(load(&d).unwrap().get("ana-main").unwrap().scripts);
        assert!(list(&d).unwrap()[0].contains("  scripts  "));
        let off = Identity::default().with_scripts(Some(false));
        assert!(set(&d, "ana-main", &off).unwrap().contains("may not send"));
        assert!(!load(&d).unwrap().get("ana-main").unwrap().scripts);
        // Granted when it is added.
        let served = crate::gateway_image::Served::parse(crate::host::fake::FAKE_FEATURES).unwrap();
        let msg = add_with(&d, "ana-two", &["web".into()], &served, "ana", None, &on).unwrap();
        assert!(msg.contains("gets an executor"), "{msg}");
        assert!(load(&d).unwrap().get("ana-two").unwrap().scripts);
    }

    #[test]
    fn set_changes_only_how_an_agent_is_shown() {
        // specs/024 US4 scenarios 1, 2 and 4; FR-006.
        let d = tempdir("set");
        add(
            &d,
            "ana-main",
            &["docs".into()],
            "ana",
            Some(crate::runtime::NAME),
        )
        .unwrap();
        let before = load(&d).unwrap().agents[0].clone();
        let token = std::fs::read_to_string(token_path(&d, "ana-main")).unwrap();
        assert_eq!(before.shown(), "sesh");
        assert!(list(&d).unwrap()[0].ends_with("shown as sesh"));

        let named =
            Identity::from_options(Some("max".into()), false, Some("Dry humour.".into()), false);
        let out = set(&d, "ana-main", &named).unwrap();
        assert!(
            out.contains("shown as max") && out.contains("sesh up"),
            "{out}"
        );
        assert!(!out.contains("Dry humour"), "a persona isn't echoed");
        let after = load(&d).unwrap().agents[0].clone();
        assert_eq!(
            (after.display_name.as_deref(), after.persona.as_deref()),
            (Some("max"), Some("Dry humour."))
        );
        // Nothing else moved.
        assert_eq!(
            (
                &after.name,
                &after.token_sha256,
                &after.owner,
                &after.features,
                &after.runtime
            ),
            (
                &before.name,
                &before.token_sha256,
                &before.owner,
                &before.features,
                &before.runtime
            )
        );
        assert_eq!(
            std::fs::read_to_string(token_path(&d, "ana-main")).unwrap(),
            token
        );
        assert!(list(&d).unwrap()[0].ends_with("shown as max, with a persona"));

        // One at a time: the other is left as it is.
        set(
            &d,
            "ana-main",
            &Identity::from_options(None, false, None, true),
        )
        .unwrap();
        let a = load(&d).unwrap().agents[0].clone();
        assert_eq!((a.display_name.as_deref(), a.persona), (Some("max"), None));
        // Clearing brings back the default.
        set(
            &d,
            "ana-main",
            &Identity::from_options(None, true, None, false),
        )
        .unwrap();
        assert_eq!(load(&d).unwrap().agents[0], before);

        // A refused value names the rule and changes nothing.
        for bad in ["", "two\nlines", &"m".repeat(33)] {
            let e = set(
                &d,
                "ana-main",
                &Identity::from_options(Some(bad.into()), false, None, false),
            )
            .unwrap_err()
            .to_string();
            assert!(e.contains("1-32 characters on one line"), "{bad:?}: {e}");
        }
        let e = set(
            &d,
            "ana-main",
            &Identity::from_options(None, false, Some("p".repeat(501)), false),
        )
        .unwrap_err()
        .to_string();
        assert!(e.contains("persona must be 1-500 characters"), "{e}");
        assert_eq!(load(&d).unwrap().agents[0], before);
        assert!(
            set(&d, "nobody", &named)
                .unwrap_err()
                .to_string()
                .contains("no agent named nobody")
        );
        assert!(
            set(&d, "ana-main", &Identity::default())
                .unwrap_err()
                .to_string()
                .contains("nothing to change")
        );
    }

    #[test]
    fn add_takes_a_display_name_and_refuses_a_bad_one_before_writing() {
        let d = tempdir("addid");
        let id = Identity::from_options(Some("max".into()), false, None, false);
        let served = crate::gateway_image::Served::parse(crate::host::fake::FAKE_FEATURES).unwrap();
        add_with(&d, "ana-main", &["docs".into()], &served, "ana", None, &id).unwrap();
        assert_eq!(load(&d).unwrap().agents[0].shown(), "max");
        let bad = Identity::from_options(Some("x".repeat(40)), false, None, false);
        assert!(add_with(&d, "ana-two", &["docs".into()], &served, "ana", None, &bad).is_err());
        assert!(load(&d).unwrap().get("ana-two").is_none());
        assert!(!token_path(&d, "ana-two").exists(), "no token was written");
    }

    fn tempdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sesh-agent-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        crate::secrets::ensure_private_dir(&d).unwrap();
        crate::user::add(&d, "ana", None).unwrap();
        d
    }

    #[test]
    fn an_agent_on_a_runtime_sesh_doesnt_run_is_reported_with_the_fix() {
        // ADR 0043 d30: nothing moves an agent from another runtime.
        let dir = tempdir("runtime");
        for (name, rt) in [
            ("old", Some(crate::runtime::NAME)),
            ("plain", None),
            ("cur", Some(crate::runtime::NAME)),
        ] {
            add(&dir, name, &["web".into()], "ana", rt).unwrap();
        }
        assert!(unknown_runtimes(&dir).unwrap().is_empty());
        let mut f = load(&dir).unwrap();
        f.agents[0].runtime = Some("an-older-runtime".into());
        f.save(&gateway_dir(&dir)).unwrap();
        let r = unknown_runtimes(&dir).unwrap();
        assert_eq!(r.len(), 1, "{r:?}");
        assert!(
            r[0].contains("agent old has runtime \"an-older-runtime\"")
                && r[0].contains("sesh agent remove old"),
            "{r:?}"
        );
        assert_eq!(
            load(&dir).unwrap().agents[0].runtime.as_deref(),
            Some("an-older-runtime"),
            "nothing is rewritten"
        );
    }

    #[test]
    fn add_stores_only_the_hash_for_the_gateway() {
        let dir = tempdir("add");
        let msg = add(
            &dir,
            "alice",
            &["web".into(), "weather".into()],
            "ana",
            None,
        )
        .unwrap();
        let token = std::fs::read_to_string(token_path(&dir, "alice")).unwrap();
        assert!(!msg.contains(&token), "the token must never be printed");
        let gw = std::fs::read_to_string(gateway_dir(&dir).join("agents.toml")).unwrap();
        assert!(!gw.contains(&token));
        assert_eq!(load(&dir).unwrap().by_token(&token).unwrap().name, "alice");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(token_path(&dir, "alice"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        assert!(
            add(&dir, "alice", &["web".into()], "ana", None).is_err(),
            "duplicate"
        );
    }

    #[test]
    fn every_agent_is_a_users_and_may_have_a_runtime() {
        // specs/016: the relay checks the owner, so personal runtimes are
        // fine; only a user owns an agent.
        let dir = tempdir("personal-rt");
        let msg = add(&dir, "anabot", &["web".into()], "ana", Some("agents-sdk")).unwrap();
        assert!(msg.contains("sesh user link ana --email"), "{msg}");
        for owner in ["household", "ben", ""] {
            let e = add(&dir, "x", &["web".into()], owner, None).unwrap_err();
            let e = e.to_string();
            assert!(
                e.contains("agents are personal") && e.contains("users: ana"),
                "{e}"
            );
        }
        assert!(ownerless(&dir).unwrap().is_empty());
        let mut f = load(&dir).unwrap();
        f.agents[0].owner = "gone".into();
        f.save(&gateway_dir(&dir)).unwrap();
        let o = ownerless(&dir).unwrap();
        assert_eq!(o.len(), 1, "{o:?}");
        assert!(
            o[0].contains("anabot")
                && o[0].contains("owner \"gone\", which isn't a user")
                && o[0].contains("sesh agent remove anabot")
        );
    }

    #[test]
    fn validates_names_and_features_from_the_gateways_list() {
        // L-OPS-032: the names are the gateway image's; none is the CLI's.
        let dir = tempdir("val");
        assert!(add(&dir, "Bad Name", &["web".into()], "ana", None).is_err());
        assert!(add(&dir, "bob", &[], "ana", None).is_err());
        // An old name, or a test-only feature outside stub mode: refused.
        for f in ["email", "search", "feeds", "task", "testgate"] {
            let e = add(&dir, "bob", &[f.into()], "ana", None).unwrap_err();
            assert!(e.to_string().contains("serves no feature"), "{e}");
        }
        let served = crate::gateway_image::Served {
            features: vec!["notes".into()],
            ..Default::default()
        };
        add_with(
            &dir,
            "bob",
            &["notes".into()],
            &served,
            "ana",
            None,
            &Identity::default(),
        )
        .unwrap();
        assert_eq!(load(&dir).unwrap().agents[0].features, ["notes"]);
    }

    #[test]
    fn a_runtime_agent_gets_an_api_key_and_loses_it_on_removal() {
        let dir = tempdir("rt");
        assert!(
            add(&dir, "h", &["web".into()], "ana", Some("other"))
                .unwrap_err()
                .to_string()
                .contains("the agent runtime is agents-sdk")
        );
        let msg = add(
            &dir,
            "house-hold",
            &["web".into()],
            "ana",
            Some("agents-sdk"),
        )
        .unwrap();
        assert!(
            msg.contains("agents-sdk agent after the next `sesh up`"),
            "{msg}"
        );
        let key = "AGENT_HOUSE_HOLD_API_KEY";
        let v = Secrets::load(&dir).unwrap().get(key).unwrap().to_string();
        assert!(v.len() >= 32 && !msg.contains(&v));
        assert_eq!(
            load(&dir)
                .unwrap()
                .get("house-hold")
                .unwrap()
                .runtime
                .as_deref(),
            Some("agents-sdk")
        );
        assert!(list(&dir).unwrap()[0].ends_with("  agents-sdk  no-scripts  shown as sesh"));
        remove(&dir, "house-hold").unwrap();
        assert!(Secrets::load(&dir).unwrap().get(key).is_none());
    }

    #[test]
    fn remove_revokes() {
        let dir = tempdir("rm");
        add(&dir, "bob", &["web".into()], "ana", None).unwrap();
        let token = std::fs::read_to_string(token_path(&dir, "bob")).unwrap();
        remove(&dir, "bob").unwrap();
        assert!(load(&dir).unwrap().by_token(&token).is_none());
        assert!(!token_path(&dir, "bob").exists());
        assert!(remove(&dir, "bob").is_err());
        assert!(list(&dir).unwrap().is_empty());
    }
}
