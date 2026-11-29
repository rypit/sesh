use super::*;

// ---- Feature 014: durable secret-store setup and secret rotation ----

/// Each running container of the stack, by service: its id changes when
/// the service is recreated.
fn containers() -> std::collections::BTreeMap<String, String> {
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

#[test]
#[ignore = "needs Docker and the dev images; run with `make stack-test`"]
pub(crate) fn rotation_stack() {
    let stack = Stack::new("rotation-stack");
    let value = format!("cred-{}-rot", std::process::id());
    let env = [("STUB_TESTCRED_SHA256", sha256_hex(&value))];
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let sesh = |args: &[&str]| stack.sesh_env(&env, args);
    stack.sesh_ok(&["init", "--stub"]);
    stack.sesh_ok(&[
        "agent",
        "add",
        "alice",
        "--connectors",
        "search,feeds,testcred",
    ]);
    stack.sesh_ok(&[
        "agent",
        "add",
        "house",
        "--connectors",
        "search",
        "--runtime",
        "hermes",
    ]);
    let up = sesh(&["up"]);
    assert!(
        up.status.success(),
        "{}",
        String::from_utf8_lossy(&up.stderr)
    );
    stack.fill_credential("testcred", "TOKEN", &value);
    let alice_t = stack.token("alice");
    let works = |when: &str| {
        let mut alice =
            Mcp::connect(&alice_t).unwrap_or_else(|s| panic!("{when}: alice can't connect ({s})"));
        let out = alice.execute("async () => await testcred.check({})");
        assert!(
            out.contains("\"ok\":true"),
            "{when}: the stored credential: {out}"
        );
        let out = alice.execute("async () => await search.web({ query: \"oslo\" })");
        assert!(out.contains("\"completed\""), "{when}: a search: {out}");
        let (_, checks) = stack.doctor();
        for id in ["secret-store", "services-healthy"] {
            assert_eq!(status_of(&checks, id), "pass", "{when}: {id}: {checks}");
        }
    };
    works("before");

    // US3 / T017 (SC-003 to SC-005): every rotatable secret, one at a time.
    let listed: Value =
        serde_json::from_str(&stack.sesh_ok(&["secret", "list", "--json"])).unwrap();
    let all: Vec<(String, Vec<String>)> = listed
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["class"].as_str().unwrap().starts_with("rotate"))
        .map(|r| {
            (
                r["name"].as_str().unwrap().to_string(),
                r["readers"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|x| x.as_str().unwrap().to_string())
                    .collect(),
            )
        })
        .collect();
    assert!(all.len() > 20, "{all:?}");
    for (name, readers) in &all {
        let before = containers();
        let old = std::fs::read_to_string(stack.dir.join("secrets.env")).unwrap();
        let old_value = old
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{name}=")))
            .map(str::to_string);
        let started = std::time::Instant::now();
        let out = sesh(&["secret", "rotate", name, "--yes"]);
        let took = started.elapsed();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "{name}: {text}");
        assert!(text.contains(&format!("rotated {name}")), "{name}: {text}");
        assert!(
            took < Duration::from_secs(120),
            "SC-004: {name} took {took:?}"
        );
        let new = std::fs::read_to_string(stack.dir.join("secrets.env")).unwrap();
        let new_value = new
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{name}=")))
            .map(str::to_string);
        assert_ne!(old_value, new_value, "{name} wasn't changed");
        for v in [&old_value, &new_value].into_iter().flatten() {
            assert!(
                !text.contains(v.as_str()),
                "SC-005: {name}'s value was printed"
            );
        }
        // SC-004: only its readers were recreated.
        let after = containers();
        for (svc, id) in &before {
            if after.get(svc) != Some(id) {
                assert!(
                    readers.contains(svc),
                    "SC-004: rotating {name} recreated {svc}, which doesn't read it"
                );
            }
        }
        works(name);
    }

    // SC-005: no secret in any service's log. Setup-only values are ids
    // and an email (Infisical logs its own ids), not secrets.
    let setup_only: Vec<String> = listed
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["class"] == "setup only")
        .map(|r| r["name"].as_str().unwrap().to_string())
        .collect();
    let values: Vec<(String, String)> = std::fs::read_to_string(stack.dir.join("secrets.env"))
        .unwrap()
        .lines()
        .filter_map(|l| {
            l.split_once('=')
                .map(|(k, v)| (k.to_string(), v.to_string()))
        })
        .filter(|(k, v)| v.len() >= 16 && !setup_only.contains(k))
        .collect();
    let logs = stack.compose(&[], &[], &["logs", "--no-color"]);
    let logs = String::from_utf8_lossy(&logs.stdout);
    for (k, v) in &values {
        assert!(
            !logs.contains(v.as_str()),
            "SC-005: {k}'s value in the services' logs"
        );
    }

    // US2 / T017 (SC-002): with the store's key gone, `sesh up` stops and
    // changes nothing; restored from the backup, the credential is there.
    let path = stack.dir.join("secrets.env");
    let full = std::fs::read_to_string(&path).unwrap();
    let backup = stack.dir.join("secrets.env.keep");
    std::fs::write(&backup, &full).unwrap();
    let without: String = full
        .lines()
        .filter(|l| !l.starts_with("INFISICAL_ENCRYPTION_KEY="))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(&path, without).unwrap();
    let before = containers();
    let out = sesh(&["up"]);
    assert_eq!(
        out.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("INFISICAL_ENCRYPTION_KEY (keep)") && err.contains("backups/secrets/"),
        "{err}"
    );
    assert_eq!(containers(), before, "FR-007: sesh up changed the stack");
    std::fs::copy(&backup, &path).unwrap();
    let up = sesh(&["up"]);
    assert!(
        up.status.success(),
        "{}",
        String::from_utf8_lossy(&up.stderr)
    );
    works("restored");

    // US1 / T017 (FR-018): the store rebuilt, empty; the gateway signs in.
    let out = sesh(&["secret", "reset-store"]);
    assert_eq!(out.status.code(), Some(2), "refused without --yes");
    let out = sesh(&["secret", "reset-store", "--yes"]);
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "secret-store"), "pass", "{checks}");
    let mut alice = Mcp::connect(&alice_t).expect("alice connects");
    let out = alice.execute("async () => await testcred.check({})");
    assert!(
        out.contains("not set up yet"),
        "the old credential is gone: {out}"
    );
}
