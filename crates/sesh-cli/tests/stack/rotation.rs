use super::*;

// ---- Feature 014: secret rotation, in each feature's own stack test ----
//
// Every rotatable secret is rotated by the stack test that knows best
// whether its service still works afterwards (`Stack::rotate`), so the
// rotations run in parallel across the CI matrix. The guard test below
// fails if a rotatable secret is rotated by no stack test.

/// Each running container of the stack, by service: its id changes when
/// the service is recreated.
pub(crate) fn containers() -> std::collections::BTreeMap<String, String> {
    let out = Command::new("docker")
        .args([
            "ps",
            "--filter",
            "label=com.docker.compose.project=sesh",
            "--format",
            "{{.Label \"com.docker.compose.service\"}} {{.ID}}",
        ])
        .output()
        .expect("docker ps");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.split_once(' '))
        .map(|(s, id)| (s.to_string(), id.to_string()))
        .collect()
}

fn value_of(stack: &Stack, name: &str) -> Option<String> {
    std::fs::read_to_string(stack.dir.join("secrets.env"))
        .unwrap()
        .lines()
        .find_map(|l| l.strip_prefix(&format!("{name}=")))
        .map(str::to_string)
}

impl Stack {
    /// `sesh secret rotate <name> --yes`, with `env` as the test's own
    /// `sesh up` uses (rotation runs `sesh up`). Checks (specs/014 SC-003
    /// to SC-005): it succeeds in under 2 minutes, the value changes, no
    /// value is printed, and only the secret's readers are recreated. The
    /// caller then checks its service still works.
    pub(crate) fn rotate(&self, env: &[(&str, &str)], name: &str) {
        let listed: Value =
            serde_json::from_str(&self.sesh_ok(&["secret", "list", "--json"])).unwrap();
        let row = listed
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"] == name)
            .unwrap_or_else(|| panic!("no secret {name}: {listed}"));
        let readers: Vec<String> = row["readers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_string())
            .collect();
        let before = containers();
        let old = value_of(self, name);
        let started = std::time::Instant::now();
        let out = self.sesh_env(env, &["secret", "rotate", name, "--yes"]);
        let took = started.elapsed();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "rotating {name}: {text}");
        assert!(text.contains(&format!("rotated {name}")), "{name}: {text}");
        assert!(
            took < Duration::from_secs(120),
            "SC-004: {name} took {took:?}"
        );
        let new = value_of(self, name);
        assert_ne!(old, new, "{name} wasn't changed");
        for v in [&old, &new].into_iter().flatten() {
            assert!(
                !text.contains(v.as_str()),
                "SC-005: {name}'s value was printed"
            );
        }
        let after = containers();
        // Recreated: there before and after, with a new container. One
        // that's gone was an orphan `sesh up` removed (a removed agent's).
        for (svc, id) in &before {
            if after.get(svc).is_some_and(|now| now != id) {
                assert!(
                    readers.contains(svc),
                    "SC-004: rotating {name} recreated {svc}, which doesn't read it"
                );
            }
        }
    }

    /// Rotates each of `names` in turn, then runs `check(name)`: the
    /// stack test's own proof that its service still works. The guard
    /// test reads the names from these calls.
    pub(crate) fn rotate_each(&self, env: &[(&str, &str)], names: &[&str], check: impl Fn(&str)) {
        // Settle the stack first: a rotation runs `sesh up`, which would
        // also apply any change the test made before (a removed user's
        // channel, an agent's orphan), and SC-004 counts only the secret's.
        let up = self.sesh_env(env, &["up"]);
        assert!(
            up.status.success(),
            "{}",
            String::from_utf8_lossy(&up.stderr)
        );
        for name in names {
            self.rotate(env, name);
            check(name);
        }
    }

    /// SC-005: no secret in any service's log. Setup-only values are ids
    /// and an email (Infisical logs its own ids), not secrets.
    pub(crate) fn assert_no_secret_in_logs(&self) {
        let listed: Value =
            serde_json::from_str(&self.sesh_ok(&["secret", "list", "--json"])).unwrap();
        let setup_only: Vec<&str> = listed
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["class"] == "setup only")
            .map(|r| r["name"].as_str().unwrap())
            .collect();
        let logs = self.compose(&[], &[], &["logs", "--no-color"]);
        let logs = String::from_utf8_lossy(&logs.stdout);
        for line in std::fs::read_to_string(self.dir.join("secrets.env"))
            .unwrap()
            .lines()
        {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            if v.len() >= 16 && !setup_only.contains(&k) {
                assert!(
                    !logs.contains(v),
                    "SC-005: {k}'s value in the services' logs"
                );
            }
        }
    }
}

/// The names in each `.rotate_each(env, &[…], |name| …)` in the stack
/// tests' sources: every string before the check's `|`.
fn rotated_names() -> Vec<String> {
    let mut out = vec![];
    for src in SOURCES {
        for part in src.split(".rotate_each(").skip(1) {
            let args = part.split('|').next().unwrap_or("");
            out.extend(args.split('"').skip(1).step_by(2).map(str::to_string));
        }
    }
    out
}

#[test]
pub(crate) fn every_rotatable_secret_is_rotated_by_a_stack_test() {
    // specs/014 SC-003: what `sesh secret list` calls rotatable, on an
    // install with an agent runtime and a user (their keys are per name),
    // each rotated in some stack test; an agent's or user's keys by any
    // name. No Docker needed: `sesh init`, `agent add` and `user add`
    // write only files.
    let dir = std::env::temp_dir().join(format!("sesh-rotation-guard-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let sesh = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_sesh"))
            .args(args)
            .env("SESH_DATA_DIR", &dir)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    sesh(&["init", "--stub"]);
    sesh(&["user", "add", "guarduser"]);
    // `sesh agent add` asks the gateway image which features there are,
    // which needs Docker: the runtime agent's key is named here instead,
    // as `agent add` would write it (no value is a secret: a temp dir).
    let env = dir.join("secrets.env");
    let mut text = std::fs::read_to_string(&env).unwrap();
    text.push_str("AGENT_GUARDBOT_API_KEY=placeholder\n");
    std::fs::write(&env, text).unwrap();
    // The keys `sesh up` makes (router keys, a runtime's keys) aren't
    // written until it runs: name them as they would be.
    let mut names: Vec<String> = vec![
        "WEBUI_ROUTER_KEY".into(),
        "EVAL_ROUTER_KEY".into(),
        "AGENT_GUARDBOT_ROUTER_KEY".into(),
        "INFISICAL_GATEWAY_CLIENT_SECRET".into(),
    ];
    let listed: Value = serde_json::from_str(&sesh(&["secret", "list", "--json"])).unwrap();
    for r in listed.as_array().unwrap() {
        if r["class"].as_str().unwrap().starts_with("rotate") {
            names.push(r["name"].as_str().unwrap().to_string());
        }
    }
    names.sort();
    names.dedup();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(names.len() > 20, "the listing found too few: {names:?}");
    let rotated = rotated_names();
    let per_name = |n: &str| {
        n.strip_prefix("AGENT_GUARDBOT_")
            .map(|rest| ("AGENT_", format!("_{rest}")))
            .or_else(|| {
                n.strip_prefix("NTFY_PASSWORD_GUARDUSER")
                    .map(|_| ("NTFY_PASSWORD_", String::new()))
            })
    };
    let missing: Vec<&String> = names
        .iter()
        .filter(|n| {
            !rotated.iter().any(|r| match per_name(n) {
                Some((pre, post)) => {
                    r.starts_with(pre) && r.ends_with(&post) && r.len() > pre.len() + post.len()
                }
                None => r == *n,
            })
        })
        .collect();
    assert!(
        missing.is_empty(),
        "no stack test rotates {missing:?}; add it to a `stack.rotate_each(…)` step in the stack test that checks its service"
    );
}
