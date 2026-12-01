use super::browser::{BANK, NEWS};
use super::*;

// ---- Feature 013: the production settings are tested too ----

/// `SESH_STUB_STRICT=1`: the stub stack without the testing relaxations
/// (specs/013 research.md R8).
const STRICT: (&str, &str) = ("SESH_STUB_STRICT", "1");

#[test]
#[ignore = "needs Docker and the dev images; run with `make stack-test`"]
pub(crate) fn production_stack() {
    let stack = Stack::new("prod-stack");
    stack.sesh_ok(&["init", "--stub"]);
    stack.sesh_ok(&["user", "add", "sam"]);
    // FR-015 (4): the test-only connectors aren't offered.
    let refused = stack.sesh_env(
        &[STRICT],
        &[
            "agent",
            "add",
            "tester",
            "--connectors",
            "testgate",
            "--owner",
            "sam",
        ],
    );
    assert!(
        !refused.status.success(),
        "SC-006: a strict stack accepted testgate"
    );
    let added = stack.sesh_env(
        &[STRICT],
        &[
            "agent",
            "add",
            "house",
            "--connectors",
            "search,browser",
            "--owner",
            "sam",
        ],
    );
    assert!(added.status.success(), "{added:?}");
    // Granted by hand, as gateway_stack does: the gateway still refuses it.
    let gateway_dir = stack.dir.join("gateway");
    let mut agents = sesh_core::AgentsFile::load(&gateway_dir).unwrap();
    agents
        .agents
        .iter_mut()
        .find(|a| a.name == "house")
        .unwrap()
        .connectors
        .push("testgate".into());
    agents.save(&gateway_dir).unwrap();
    let up = stack.sesh_env(&[STRICT], &["up"]);
    assert!(
        up.status.success(),
        "sesh up: {}{}",
        String::from_utf8_lossy(&up.stdout),
        String::from_utf8_lossy(&up.stderr)
    );
    assert!(
        !stack.dir.join("compose/compose.relax.yaml").exists(),
        "FR-014: a strict stack wrote the relaxations"
    );
    // specs/025 FR-011: nothing of the test-only inference stack.
    assert!(
        !stack.dir.join("compose/compose.inference.yaml").exists(),
        "specs/025: a strict stack wrote the inference stack's overlay"
    );
    let running = stack.compose(&[], &[], &["ps", "--services"]);
    let running = String::from_utf8_lossy(&running.stdout).into_owned();
    assert!(
        running.contains("gateway") && !running.lines().any(|s| s.trim() == "inference"),
        "specs/025: the inference stack is running in a strict stack: {running}"
    );
    let mut house = Mcp::connect(&stack.token("house")).expect("house connects");
    let found = house.tool("search", json!({"query": "testgate act"}));
    assert!(!found.contains("testgate."), "SC-006: {found}");
    let out = house.execute("async () => await testgate.act({})");
    assert!(
        !out.contains("\"completed\"") && !out.contains("approval_pending"),
        "SC-006: testgate ran on a strict stack: {out}"
    );

    // FR-015 (2): the browser refuses the fake site's private address.
    let out = house.execute(&format!(
        "async () => await browser.read({{ url: \"{NEWS}/article\" }})"
    ));
    assert!(
        out.contains("home network") && !out.contains("1873"),
        "SC-006: the browser reached a private address: {out}"
    );

    // FR-015 (3): no login is filled on a site the browser can't
    // properly reach; the plain-http rule itself is sites.rs's unit test.
    stack.store_site_login("sam", "fake-bank.test", "ana@example.org", "hunter2-x");
    house.execute(&format!(
        "async () => await browser.open({{ url: \"{BANK}/login\" }})"
    ));
    let out = house.execute("async () => await browser.login({ site: \"fake-bank.test\" })");
    assert!(!out.contains("\"ok\":true"), "SC-006: {out}");
    assert!(
        !stack.sites_seen().iter().any(|s| s["kind"] == "login"),
        "SC-006: a login was filled on a strict stack"
    );

    // FR-015 (1), specs/020 US2: the gateway refuses the fake publisher's
    // private address itself, before Miniflux is called.
    let out = stack.sesh_env(
        &[STRICT],
        &[
            "feed",
            "add",
            "sam",
            &format!("{FAKE_FEEDS}/ferry.xml"),
            "--name",
            "ferry",
        ],
    );
    assert!(
        !out.status.success(),
        "SC-006: a feed on a private address was added: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    let why = String::from_utf8_lossy(&out.stderr);
    assert!(
        why.contains("feeds can't point at the home network"),
        "specs/020 SC-002: the gateway's own refusal: {why}"
    );
    // The second layer (specs/020 FR-010): Miniflux's own refusal stays on.
    let id = stack.compose(&[], &[STRICT], &["ps", "-q", "miniflux"]);
    let id = String::from_utf8_lossy(&id.stdout).trim().to_string();
    let env = Command::new("docker")
        .args(["inspect", "--format", "{{json .Config.Env}}", &id])
        .output()
        .unwrap();
    let env = String::from_utf8_lossy(&env.stdout);
    assert!(
        env.contains("PATH") && !env.contains("FETCHER_ALLOW_PRIVATE_NETWORKS=1"),
        "Miniflux's private-address refusal is on: {env}"
    );
}
