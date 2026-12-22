//! `sesh agent add/set/remove/list` (specs/002-gateway-core/contracts/cli.md,
//! specs/075).
//!
//! The agent's id (a UUID, ADR 0073) and token are made here; the token is
//! stored only in `$SESH_DATA_DIR/agents/<id>.token` (0600) for the agent's container,
//! and never printed. The gateway sees only its SHA-256, in
//! `$SESH_DATA_DIR/gateway/agents.toml`.

use crate::secrets::{self, Secrets, ensure_private_dir, random_token};
use anyhow::{Result, bail};
use sesh_core::{Agent, AgentsFile, new_agent_id, token_hash};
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

pub fn token_path(dir: &Path, id: &str) -> PathBuf {
    dir.join("agents").join(format!("{id}.token"))
}

/// How the operator names `a`: `<owner>/<name>` (ADR 0073 d4).
pub fn reference(a: &Agent) -> String {
    format!("{}/{}", a.owner, a.name)
}

/// A reference quoted for a shell, if its name needs it.
fn quoted(a: &Agent) -> String {
    let r = reference(a);
    if r.chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c))
    {
        r
    } else {
        format!("'{}'", r.replace('\'', "'\\''"))
    }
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
                reference(a),
                a.runtime.as_deref().unwrap_or_default(),
                crate::runtime::NAME,
                quoted(a)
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
                reference(a),
                a.owner,
                a.id
            )
        })
        .collect())
}

/// The features an agent is granted (specs/107): those of `profile`, as
/// the gateway lists them, then each of `features` not among them. An
/// unknown profile names the gateway's.
pub fn granted(
    profile: Option<&str>,
    features: &[String],
    served: &crate::gateway_image::Served,
) -> Result<Vec<String>> {
    let mut out: Vec<String> = match profile {
        None => vec![],
        Some(p) => match served.profile(p) {
            Some(f) => f.to_vec(),
            None => {
                let names: Vec<&str> = served.profiles.iter().map(|(n, _)| n.as_str()).collect();
                bail!(
                    "there's no profile {p:?}; the profiles are {}",
                    names.join(", ")
                )
            }
        },
    };
    for f in features {
        if !out.contains(f) {
            out.push(f.clone());
        }
    }
    Ok(out)
}

/// [`add_with`] for a test, with the fake gateway's features.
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

/// Adds an agent called `name` for `owner`, with a new id (ADR 0073), a
/// persona and the scripts grant if `identity` gives them. The features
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
    let id = new_agent_id()?;
    let token = random_token()?;
    // Checked before anything is written (specs/024 data-model.md).
    let mut new = Agent {
        id: id.clone(),
        name: name.to_string(),
        token_sha256: token_hash(&token),
        features: features.to_vec(),
        runtime: runtime.map(str::to_string),
        // On unless the operator says otherwise (ADR 0097 d2).
        scripts: sesh_core::SCRIPTS_BY_DEFAULT,
        owner: owner.to_string(),
        persona: None,
    };
    identity.apply(&mut new);
    new.validate_identity(&identity_limits(dir))?;
    let shown = reference(&new);
    let scripts = new.scripts;
    file.agents.push(new);
    // A second agent of one owner's with this name (ADR 0073 d3).
    file.validate()?;
    ensure_private_dir(&dir.join("agents"))?;
    let path = token_path(dir, &id);
    std::fs::write(&path, &token)?;
    restrict(&path)?;
    std::fs::create_dir_all(gateway_dir(dir))?;
    file.save(&gateway_dir(dir))?;
    let mut msg = format!(
        "added agent {shown}, id {id} ({}); token in {} (not shown). Run `sesh up` to apply it.",
        features.join(", "),
        path.display()
    );
    // Said either way, since scripts are on unless turned off (ADR 0097 d2).
    msg.push_str(if scripts {
        "\nit may send scripts, and gets an executor at the next `sesh up` (`sesh agent set <id> --scripts off` turns them off)"
    } else {
        "\nit may not send scripts, and gets no executor"
    });
    if let Some(r) = runtime {
        // The key Open WebUI sends to the runtime (specs/009 research.md R7).
        let mut s = Secrets::load(dir)?;
        s.set(&secrets::agent_key(&id, secrets::API_KEY), &random_token()?);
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

/// Removes the agent `reference` names (ADR 0073 d4).
pub fn remove(dir: &Path, reference: &str) -> Result<String> {
    let mut file = load(dir)?;
    let gone = file.find(reference)?.clone();
    let id = gone.id.as_str();
    file.agents.retain(|a| a.id != id);
    file.save(&gateway_dir(dir))?;
    let _ = std::fs::remove_file(token_path(dir, id));
    let _ = std::fs::remove_file(crate::runtime::env_path(dir, id));
    let _ = std::fs::remove_dir_all(dir.join("agents").join(id));
    let mut s = Secrets::load(dir)?;
    let api = secrets::agent_key(id, secrets::API_KEY);
    if s.get(&api).is_some() {
        // The router key is revoked in LiteLLM by the next `sesh up`,
        // which still needs it to find the key; only the API key goes now.
        s.remove(&api);
        s.save(dir)?;
    }
    Ok(format!(
        "removed agent {}, id {id}; its token no longer works. Run `sesh up` to remove what ran for it.",
        self::reference(&gone)
    ))
}

/// One line an agent: how the operator names it (`<owner>/<name>`), its
/// id, features, runtime and scripts (specs/075).
pub fn list(dir: &Path) -> Result<Vec<String>> {
    Ok(load(dir)?
        .agents
        .iter()
        .map(|a| {
            format!(
                "{}  {}  {}  {}  {}{}",
                reference(a),
                a.id,
                a.features.join(","),
                a.runtime.as_deref().unwrap_or("-"),
                if a.scripts { "scripts" } else { "no-scripts" },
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
/// identity (specs/024 contracts/pages-and-cli.md, specs/075). `name`:
/// `None` leaves it, `Some(v)` renames. `persona`: `None` leaves it,
/// `Some(None)` clears it, `Some(Some(v))` sets it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Identity {
    pub name: Option<String>,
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
    pub fn from_options(name: Option<String>, persona: Option<String>, no_persona: bool) -> Self {
        Identity {
            name,
            persona: if no_persona {
                Some(None)
            } else {
                persona.map(Some)
            },
            scripts: None,
        }
    }

    fn is_empty(&self) -> bool {
        self.name.is_none() && self.persona.is_none() && self.scripts.is_none()
    }

    fn apply(&self, a: &mut Agent) {
        if let Some(n) = &self.name {
            a.name = n.clone();
        }
        if let Some(p) = &self.persona {
            a.persona = p.clone();
        }
        if let Some(on) = self.scripts {
            a.scripts = on;
        }
    }
}

/// The limits on a name and a persona: `sesh.toml`'s, or the
/// defaults before `sesh init`.
fn identity_limits(dir: &Path) -> sesh_core::IdentitySettings {
    crate::config::Config::load(dir)
        .map(|c| c.gateway.identity)
        .unwrap_or_default()
}

/// Renames the agent `reference` names, or sets or clears its persona or
/// its scripts grant. Nothing else of the agent changes: its id, token,
/// owner, features, runtime, secrets and data stay as they are (specs/024
/// FR-006, specs/075 US4). A value that breaks its rule, or a name its
/// owner's other agent has, is refused and nothing is written.
pub fn set(dir: &Path, reference: &str, change: &Identity) -> Result<String> {
    if change.is_empty() {
        bail!("nothing to change: give --name, --persona, --no-persona or --scripts on|off");
    }
    let mut file = load(dir)?;
    let id = file.find(reference)?.id.clone();
    let Some(a) = file.agents.iter_mut().find(|a| a.id == id) else {
        bail!("no agent {reference}");
    };
    change.apply(a);
    a.validate_identity(&identity_limits(dir))?;
    let line = format!(
        "agent {id} is {}{}{}. Run `sesh up` to apply it.",
        self::reference(a),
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
    // A name the owner's other agent has (ADR 0073 d3).
    file.validate()?;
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

    /// specs/107 T009 (FR-007): a profile grants the gateway's list of its
    /// features, with any named ones after; an unknown one writes nothing.
    #[test]
    fn a_profile_grants_its_features_and_any_named() {
        let served = crate::gateway_image::Served::parse(crate::host::fake::FAKE_FEATURES).unwrap();
        let essential = granted(Some("essential"), &[], &served).unwrap();
        assert_eq!(essential, served.profile("essential").unwrap());
        let personal = granted(Some("personal"), &["news".into(), "web".into()], &served).unwrap();
        let mut want = served.profile("personal").unwrap().to_vec();
        want.push("news".into());
        assert_eq!(personal, want, "news added once, web already in it");
        assert_eq!(granted(None, &["web".into()], &served).unwrap(), ["web"]);
        let e = granted(Some("everything"), &[], &served)
            .unwrap_err()
            .to_string();
        assert!(e.contains("essential, personal, complete"), "{e}");

        let dir = tempdir("profile");
        let f = granted(Some("essential"), &[], &served).unwrap();
        add_with(&dir, "a", &f, &served, "ana", None, &Identity::default()).unwrap();
        assert_eq!(load(&dir).unwrap().agents[0].features, essential);
    }

    /// The id of the agent `reference` names.
    fn id(dir: &Path, reference: &str) -> String {
        load(dir).unwrap().find(reference).unwrap().id.clone()
    }

    #[test]
    fn add_makes_a_uuid_and_a_name_the_owner_can_repeat_elsewhere() {
        // specs/075 US1, US2; ADR 0073 d1-d3.
        let d = tempdir("uuid");
        crate::user::add(&d, "ben", None).unwrap();
        let msg = add(&d, "sesh", &["web".into()], "ana", None).unwrap();
        let ana = id(&d, "ana/sesh");
        assert!(sesh_core::valid_agent_id(&ana), "{ana}");
        assert!(
            msg.contains(&format!("added agent ana/sesh, id {ana}")),
            "{msg}"
        );
        assert!(token_path(&d, &ana).exists());
        // The same name again for ana is refused, and nothing is written.
        let e = add(&d, "SESH", &["web".into()], "ana", None).unwrap_err();
        assert!(e.to_string().contains("ana has two agents called"), "{e}");
        assert_eq!(load(&d).unwrap().agents.len(), 1);
        assert_eq!(std::fs::read_dir(d.join("agents")).unwrap().count(), 1);
        // Another person's agent may have it.
        add(&d, "sesh", &["web".into()], "ben", None).unwrap();
        let ben = id(&d, "ben/sesh");
        assert_ne!(ana, ben);
        // A name is free text on one line.
        add(&d, "Max the Helper ☕", &["web".into()], "ana", None).unwrap();
        assert_eq!(
            load(&d)
                .unwrap()
                .find("ana/max the helper ☕")
                .unwrap()
                .name,
            "Max the Helper ☕"
        );
        for bad in ["", " padded", "two\nlines", &"m".repeat(33)] {
            let e = add(&d, bad, &["web".into()], "ana", None).unwrap_err();
            assert!(e.to_string().contains("1-32 characters"), "{bad:?}: {e}");
        }
        let lines = list(&d).unwrap();
        assert!(lines[0].starts_with(&format!("ana/sesh  {ana}  web  -  scripts")));
        assert!(lines[1].starts_with(&format!("ben/sesh  {ben}  ")));
        assert!(lines[2].starts_with("ana/Max the Helper ☕  "), "{lines:?}");
    }

    #[test]
    fn an_agent_is_named_by_owner_and_name_or_by_its_id() {
        // specs/075 US3; ADR 0073 d4.
        let d = tempdir("refer");
        add(&d, "sesh", &["web".into()], "ana", None).unwrap();
        add(&d, "max", &["web".into()], "ana", None).unwrap();
        let max = id(&d, "ana/max");
        let set_to = |name: &str| Identity::from_options(Some(name.into()), None, false);
        // By its whole id, and by its first 8 characters.
        let line = set(&d, &max, &set_to("Robin")).unwrap();
        assert!(
            line.contains(&format!("agent {max} is ana/Robin")),
            "{line}"
        );
        set(&d, &max[..8], &set_to("max")).unwrap();
        // A rename that would repeat the owner's other agent's name: refused.
        let e = set(&d, "ana/max", &set_to("Sesh")).unwrap_err();
        assert!(e.to_string().contains("two agents called"), "{e}");
        assert_eq!(load(&d).unwrap().get(&max).unwrap().name, "max");
        // Too short a prefix, or none that fits.
        for r in [&max[..7], "ana/nobody", "nobody"] {
            assert!(set(&d, r, &set_to("x")).is_err(), "{r}");
        }
        let out = remove(&d, &max[..8]).unwrap();
        assert!(
            out.contains(&format!("removed agent ana/max, id {max}")),
            "{out}"
        );
        assert!(load(&d).unwrap().get(&max).is_none());
    }

    #[test]
    fn scripts_are_on_until_the_operator_turns_them_off() {
        // specs/099 FR-001 to FR-004 (ADR 0097 d1, d2).
        let d = tempdir("scripts");
        let msg = add(&d, "main", &["web".into()], "ana", None).unwrap();
        assert!(
            msg.contains("may send scripts, and gets an executor"),
            "{msg}"
        );
        assert!(
            msg.contains("--scripts off"),
            "says how to turn them off: {msg}"
        );
        assert!(load(&d).unwrap().find("ana/main").unwrap().scripts);
        let text = std::fs::read_to_string(gateway_dir(&d).join("agents.toml")).unwrap();
        assert!(!text.contains("scripts"), "omitted when on: {text}");
        assert!(list(&d).unwrap()[0].ends_with("  scripts"));
        let off = Identity::default().with_scripts(Some(false));
        assert!(set(&d, "ana/main", &off).unwrap().contains("may not send"));
        assert!(!load(&d).unwrap().find("ana/main").unwrap().scripts);
        let text = std::fs::read_to_string(gateway_dir(&d).join("agents.toml")).unwrap();
        assert!(text.contains("scripts = false"), "written when off: {text}");
        assert!(list(&d).unwrap()[0].contains("  no-scripts"));
        let on = Identity::default().with_scripts(Some(true));
        let line = set(&d, "ana/main", &on).unwrap();
        assert!(line.contains("may send scripts"), "{line}");
        assert!(load(&d).unwrap().find("ana/main").unwrap().scripts);
        // Added without them (`sesh agent add --no-scripts`).
        let served = crate::gateway_image::Served::parse(crate::host::fake::FAKE_FEATURES).unwrap();
        let msg = add_with(&d, "two", &["web".into()], &served, "ana", None, &off).unwrap();
        assert!(
            msg.contains("may not send scripts, and gets no executor"),
            "{msg}"
        );
        assert!(!load(&d).unwrap().find("ana/two").unwrap().scripts);
    }

    #[test]
    fn set_changes_only_the_name_and_persona() {
        // specs/024 US4 scenarios 1, 2 and 4; FR-006; specs/075 US4.
        let d = tempdir("set");
        add(
            &d,
            "sesh",
            &["files".into()],
            "ana",
            Some(crate::runtime::NAME),
        )
        .unwrap();
        let before = load(&d).unwrap().agents[0].clone();
        let token = std::fs::read_to_string(token_path(&d, &before.id)).unwrap();

        let named = Identity::from_options(Some("max".into()), Some("Dry humour.".into()), false);
        let out = set(&d, "ana/sesh", &named).unwrap();
        assert!(
            out.contains("is ana/max") && out.contains("sesh up"),
            "{out}"
        );
        assert!(!out.contains("Dry humour"), "a persona isn't echoed");
        let after = load(&d).unwrap().agents[0].clone();
        assert_eq!(
            (after.name.as_str(), after.persona.as_deref()),
            ("max", Some("Dry humour."))
        );
        // Nothing else moved: not the id, the token or anything else.
        assert_eq!(
            (
                &after.id,
                &after.token_sha256,
                &after.owner,
                &after.features,
                &after.runtime
            ),
            (
                &before.id,
                &before.token_sha256,
                &before.owner,
                &before.features,
                &before.runtime
            )
        );
        assert_eq!(
            std::fs::read_to_string(token_path(&d, &before.id)).unwrap(),
            token
        );
        assert!(list(&d).unwrap()[0].ends_with(", with a persona"));

        // One at a time: the other is left as it is.
        set(&d, "ana/max", &Identity::from_options(None, None, true)).unwrap();
        let a = load(&d).unwrap().agents[0].clone();
        assert_eq!((a.name.as_str(), a.persona), ("max", None));
        set(
            &d,
            "ana/max",
            &Identity::from_options(Some("sesh".into()), None, false),
        )
        .unwrap();
        assert_eq!(load(&d).unwrap().agents[0], before);

        // A refused value names the rule and changes nothing.
        for bad in ["", "two\nlines", &"m".repeat(33)] {
            let e = set(
                &d,
                "ana/sesh",
                &Identity::from_options(Some(bad.into()), None, false),
            )
            .unwrap_err()
            .to_string();
            assert!(e.contains("1-32 characters on one line"), "{bad:?}: {e}");
        }
        let e = set(
            &d,
            "ana/sesh",
            &Identity::from_options(None, Some("p".repeat(501)), false),
        )
        .unwrap_err()
        .to_string();
        assert!(e.contains("persona must be 1-500 characters"), "{e}");
        assert_eq!(load(&d).unwrap().agents[0], before);
        assert!(
            set(&d, "ana/nobody", &named)
                .unwrap_err()
                .to_string()
                .contains("no agent ana/nobody")
        );
        assert!(
            set(&d, "ana/sesh", &Identity::default())
                .unwrap_err()
                .to_string()
                .contains("nothing to change")
        );
    }

    #[test]
    fn add_refuses_a_bad_persona_before_writing() {
        let d = tempdir("addid");
        let bad = Identity::from_options(None, Some("p".repeat(501)), false);
        let served = crate::gateway_image::Served::parse(crate::host::fake::FAKE_FEATURES).unwrap();
        assert!(add_with(&d, "sesh", &["files".into()], &served, "ana", None, &bad).is_err());
        assert!(load(&d).unwrap().agents.is_empty());
        assert!(
            !d.join("agents").exists() || std::fs::read_dir(d.join("agents")).unwrap().count() == 0,
            "no token was written"
        );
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
            r[0].contains("agent ana/old has runtime \"an-older-runtime\"")
                && r[0].contains("sesh agent remove ana/old"),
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
        let alice = id(&dir, "ana/alice");
        let token = std::fs::read_to_string(token_path(&dir, &alice)).unwrap();
        assert!(!msg.contains(&token), "the token must never be printed");
        let gw = std::fs::read_to_string(gateway_dir(&dir).join("agents.toml")).unwrap();
        assert!(!gw.contains(&token));
        assert_eq!(load(&dir).unwrap().by_token(&token).unwrap().id, alice);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(token_path(&dir, &alice))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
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
        let anabot = id(&dir, "ana/anabot");
        let mut f = load(&dir).unwrap();
        f.agents[0].owner = "gone".into();
        f.save(&gateway_dir(&dir)).unwrap();
        let o = ownerless(&dir).unwrap();
        assert_eq!(o.len(), 1, "{o:?}");
        assert!(
            o[0].contains("gone/anabot")
                && o[0].contains("owner \"gone\", which isn't a user")
                && o[0].contains(&format!("sesh agent remove {anabot}")),
            "{o:?}"
        );
    }

    #[test]
    fn validates_features_from_the_gateways_list() {
        // L-OPS-032: the names are the gateway image's; none is the CLI's.
        let dir = tempdir("val");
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
    fn a_runtime_agent_gets_an_api_key_by_its_id_and_loses_it_on_removal() {
        let dir = tempdir("rt");
        assert!(
            add(&dir, "h", &["web".into()], "ana", Some("other"))
                .unwrap_err()
                .to_string()
                .contains("the agent runtime is agents-sdk")
        );
        let msg = add(&dir, "house", &["web".into()], "ana", Some("agents-sdk")).unwrap();
        assert!(
            msg.contains("agents-sdk agent after the next `sesh up`"),
            "{msg}"
        );
        let house = id(&dir, "ana/house");
        let key = secrets::agent_key(&house, secrets::API_KEY);
        assert!(key.starts_with("AGENT_") && !key.contains('-'), "{key}");
        let v = Secrets::load(&dir).unwrap().get(&key).unwrap().to_string();
        assert!(v.len() >= 32 && !msg.contains(&v));
        assert_eq!(
            load(&dir).unwrap().get(&house).unwrap().runtime.as_deref(),
            Some("agents-sdk")
        );
        assert!(list(&dir).unwrap()[0].ends_with("  agents-sdk  scripts"));
        remove(&dir, "ana/house").unwrap();
        assert!(Secrets::load(&dir).unwrap().get(&key).is_none());
    }

    #[test]
    fn remove_revokes() {
        let dir = tempdir("rm");
        add(&dir, "bob", &["web".into()], "ana", None).unwrap();
        let bob = id(&dir, "ana/bob");
        let token = std::fs::read_to_string(token_path(&dir, &bob)).unwrap();
        remove(&dir, "ana/bob").unwrap();
        assert!(load(&dir).unwrap().by_token(&token).is_none());
        assert!(!token_path(&dir, &bob).exists());
        assert!(remove(&dir, "ana/bob").is_err());
        assert!(list(&dir).unwrap().is_empty());
    }
}
