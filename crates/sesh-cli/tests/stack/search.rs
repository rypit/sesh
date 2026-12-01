use super::*;

// ---- Feature 027: search across everything a person has (specs/027-search) ----

/// The tiny embedding and reranking models behind the router; the stub
/// keeps the chat.
const STACK: (&str, &str) = ("SESH_INFERENCE_STACK", "sesh-embed,sesh-rerank");

/// A `library.search` reply's JSON.
fn search(mcp: &mut Mcp, args: Value) -> Value {
    let out = mcp.execute(&format!("async () => await library.search({args})"));
    let start = out.find('{').unwrap_or(0);
    let v: Value = serde_json::from_str(&out[start..]).unwrap_or(Value::Null);
    let v = if v["result"].is_object() {
        v["result"].clone()
    } else {
        v
    };
    assert!(v["results"].is_array(), "library.search({args}): {out}");
    v
}

fn passages(v: &Value) -> Vec<String> {
    v["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["passage"].as_str().unwrap_or("").to_string())
        .collect()
}

/// Stops or starts the inference stack's container. By name: its
/// Compose overlay is written only by a `sesh` command run with
/// `SESH_INFERENCE_STACK`, and removed by the next one without it.
pub(crate) fn inference_container(action: &str) {
    let out = std::process::Command::new("docker")
        .args([action, "sesh-inference-1"])
        .output()
        .expect("run docker");
    assert!(
        out.status.success(),
        "docker {action} sesh-inference-1: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

impl Stack {
    /// Passages with no vector from the embedding model `tag`.
    fn waiting_for(&self, tag: &str) -> u64 {
        self.sql(&format!(
            "SELECT count(*) FROM index_passages WHERE embed_model IS DISTINCT FROM '{tag}'"
        ))
        .parse()
        .unwrap()
    }

    fn wait_embedded(&self, tag: &str) {
        let deadline = std::time::Instant::now() + Duration::from_secs(180);
        while self.waiting_for(tag) > 0 {
            assert!(
                std::time::Instant::now() < deadline,
                "passages still wait for {tag}: {}",
                self.sesh_ok(&["search", "status"])
            );
            std::thread::sleep(Duration::from_secs(3));
        }
    }
}

#[test]
#[ignore = "needs Docker and the dev images (with sesh-inference:dev); run with `make stack-test`"]
pub(crate) fn search_stack() {
    let stack = Stack::new("search-stack");
    stack.sesh_ok(&["init", "--stub"]);
    // Prune every minute, so the test sees an expired item go.
    let toml = stack.dir.join("sesh.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    assert!(text.contains("sweep_secs = 3600"), "{text}");
    std::fs::write(&toml, text.replace("sweep_secs = 3600", "sweep_secs = 60")).unwrap();
    stack.sesh_ok(&["user", "add", "ana"]);
    stack.sesh_ok(&["user", "add", "ben"]);
    for (a, owner) in [("anabot", "ana"), ("benbot", "ben")] {
        stack.sesh_ok(&[
            "agent",
            "add",
            a,
            "--connectors",
            "memory,library",
            "--owner",
            owner,
        ]);
    }
    let up = stack.sesh_env(&[STACK], &["up"]);
    assert!(
        up.status.success(),
        "sesh up: {}{}",
        String::from_utf8_lossy(&up.stdout),
        String::from_utf8_lossy(&up.stderr)
    );
    let tag = "test-embed/384";

    // US6: nothing indexed yet, both models set and answering.
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "search"), "pass", "{checks}");
    assert_eq!(status_of(&checks, "model-channel"), "pass", "{checks}");
    // research R4: sesh runs no embedding service of its own.
    let ps = stack.compose(&[], &[], &["ps", "--services"]);
    let services = String::from_utf8_lossy(&ps.stdout).into_owned();
    assert!(!services.lines().any(|s| s == "embed"), "{services}");
    assert!(!stack.networks_of("gateway").to_string().contains("embed"));

    let mut ana = Mcp::connect(&stack.token("anabot")).expect("anabot connects");
    let mut ben = Mcp::connect(&stack.token("benbot")).expect("benbot connects");
    for fact in [
        "The garage said the timing belt is due at 120,000 km",
        "Kari's birthday is on 3 May",
        "The recycling is collected every other Thursday",
        "The alarm code for the cabin is in the blue notebook",
    ] {
        let out = memory::remember(&mut ana, fact);
        assert!(out.contains("\"added\""), "{fact}: {out}");
    }
    memory::remember(&mut ben, "Ben's bike lock code is 4512");
    stack.wait_embedded(tag);

    // US1 (FR-002, SC-002): an exact phrase finds its passage first.
    let v = search(&mut ana, json!({"query": "\"timing belt is due\""}));
    let first = &v["results"][0];
    assert!(passages(&v)[0].contains("120,000 km"), "US1: {v}");
    assert_eq!(first["kind"], "memory");
    let matched = first["matched"].to_string();
    assert!(matched.contains("phrase"), "US1: {v}");
    // The words in another order aren't the phrase.
    let v = search(&mut ana, json!({"query": "\"belt timing due\""}));
    assert!(!v.to_string().contains("\"phrase\""), "US1: {v}");
    // In other words: found by meaning, by the real model.
    let v = search(&mut ana, json!({"query": "When was Kari born?"}));
    assert!(passages(&v)[0].contains("birthday"), "US1: {v}");
    assert!(
        v["results"][0]["matched"].to_string().contains("meaning"),
        "US1: {v}"
    );
    // US4 (FR-003): both steps ran, and the reply says so.
    assert_eq!(
        (&v["meaning"], &v["reranked"]),
        (&json!(true), &json!(true)),
        "{v}"
    );
    // FR-005: an unrelated question returns nothing rather than the nearest.
    let v = search(&mut ana, json!({"query": "zeppelin quarterly earnings"}));
    assert_eq!(v["results"], json!([]), "FR-005: {v}");
    // `memory.recall` is unchanged for agents, on the index.
    let got = memory::recall(&mut ana, "which day is the paper picked up");
    assert!(
        got.iter().any(|f| f.contains("recycling")),
        "FR-012: {got:?}"
    );

    // US3 (FR-007, FR-008): never another person's, whatever the arguments.
    let anas = first["ref"].as_str().unwrap().to_string();
    for args in [
        json!({"query": "\"timing belt is due\""}),
        json!({"query": "timing belt garage", "kind": "memory", "limit": 20}),
        json!({"query": "timing belt", "in": anas}),
        json!({"query": "ana garage 120,000 km"}),
    ] {
        let v = search(&mut ben, args.clone());
        assert!(
            !v.to_string().contains("120,000") && v["more"] == false,
            "SC-003: ben found ana's with {args}: {v}"
        );
    }
    let out =
        ben.execute("async () => await library.search({ query: \"timing belt\", owner: \"ana\" })");
    assert!(
        !out.contains("120,000"),
        "FR-007: a model can't pick the owner: {out}"
    );
    let v = search(&mut ben, json!({"query": "bike lock"}));
    assert!(passages(&v)[0].contains("4512"), "ben finds his own: {v}");

    // FR-015: the audit log holds that searches ran, never what was asked
    // or found; the models' calls are rows of the channel's, without content.
    assert!(
        stack.audit_count("connector = 'library' AND method = 'search' AND outcome = 'allowed'")
            >= 8
    );
    assert_ne!(
        stack.audit_count("connector = 'library' AND reason LIKE '%results%'"),
        0
    );
    for purpose in ["embed-query", "rerank"] {
        assert_ne!(
            stack.audit_count(&format!("connector = 'model' AND method = '{purpose}'")),
            0,
            "{purpose}"
        );
    }
    for text in ["timing belt", "Kari", "zeppelin", "4512", "120,000"] {
        assert_eq!(
            stack.audit_count(&format!("audit::text LIKE '%{text}%'")),
            0,
            "FR-015: {text} is in the audit log"
        );
    }

    // US6 (FR-016): the operator's status, in counts.
    let status = stack.sesh_ok(&["search", "status"]);
    assert!(
        status.contains("ana  memory  4 items  4 passages"),
        "{status}"
    );
    assert!(
        status.contains("ben  memory  1 items  1 passages"),
        "{status}"
    );
    assert!(
        status.contains("meaning: test-embed (384 numbers a passage)"),
        "{status}"
    );
    assert!(status.contains("reranking: on"), "{status}");
    assert!(
        !status.contains("timing") && !status.contains("4512"),
        "{status}"
    );

    // FR-019: the fixed question set, on real (tiny) models: a long
    // document in passages, exact phrases first, codes as written.
    let check = stack.sesh_ok(&["search", "check"]);
    assert!(
        check.contains("exact phrases first: 10 of 10"),
        "SC-002: {check}"
    );
    assert!(check.contains("codes and names: 10 of 10"), "{check}");
    let found: u64 = check
        .split_whitespace()
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    assert!(
        found >= 32,
        "a floor below SC-001, for tiny models: {check}"
    );
    assert!(!check.contains("no embedding model answered"), "{check}");
    assert_eq!(
        stack.sql("SELECT count(*) FROM index_items WHERE owner = 'sesh-search-check'"),
        "0",
        "the check's scratch owner is removed"
    );

    // US6: a rebuild marks every passage; search answers meanwhile, and
    // the vectors come back.
    let out = stack.sesh_ok(&["search", "rebuild"]);
    assert!(
        out.starts_with("5 passages will be embedded again"),
        "{out}"
    );
    let v = search(&mut ana, json!({"query": "\"blue notebook\""}));
    assert!(
        passages(&v)[0].contains("cabin"),
        "search during a rebuild: {v}"
    );
    stack.wait_embedded(tag);
    assert!(
        stack
            .sesh(&["search", "rebuild", "--owner", "zed"])
            .stderr
            .len()
            > 10
    );

    // FR-011a: an item whose time has passed is never returned, and the
    // index prunes it without anyone asking.
    stack.sql("UPDATE index_items SET expires_at = 1 WHERE owner = 'ana' AND id = (SELECT item FROM index_passages WHERE text LIKE '%blue notebook%')");
    let v = search(&mut ana, json!({"query": "\"blue notebook\""}));
    assert_eq!(v["results"], json!([]), "FR-011a: {v}");
    let deadline = std::time::Instant::now() + Duration::from_secs(150);
    while stack.sql("SELECT count(*) FROM index_items WHERE expires_at = 1") != "0" {
        assert!(
            std::time::Instant::now() < deadline,
            "FR-011a: never pruned"
        );
        std::thread::sleep(Duration::from_secs(5));
    }

    // FR-011: a forgotten fact leaves the index completely.
    let out = ana.execute(&format!(
        "async () => await memory.forget({{ id: \"{anas}\" }})"
    ));
    assert!(out.contains("forgotten"), "{out}");
    let v = search(&mut ana, json!({"query": "\"timing belt is due\""}));
    assert_eq!(v["results"], json!([]), "FR-011: {v}");
    assert_eq!(
        stack.sql(&format!(
            "SELECT count(*) FROM index_items WHERE ref = '{anas}'"
        )),
        "0"
    );
    assert_eq!(
        stack.sql("SELECT count(*) FROM index_passages WHERE text LIKE '%120,000%'"),
        "0",
        "its text and vector are gone"
    );
    // Deleted behind the gateway's back (the operator's SQL), it leaves too.
    stack.sql("DELETE FROM memories WHERE owner = 'ben'");
    assert_eq!(
        stack.sql("SELECT count(*) FROM index_items WHERE owner = 'ben'"),
        "0"
    );

    // FR-003, FR-014a: with both models down, search still answers on
    // phrases and words, and says what was skipped.
    inference_container("stop");
    let v = search(
        &mut ana,
        json!({"query": "\"every other Thursday\" recycling"}),
    );
    assert!(passages(&v)[0].contains("recycling"), "FR-014a: {v}");
    assert_eq!(
        (&v["meaning"], &v["reranked"]),
        (&json!(false), &json!(false)),
        "{v}"
    );
    let got = memory::recall(&mut ana, "recycling Thursday");
    assert!(got.iter().any(|f| f.contains("recycling")), "{got:?}");

    // Another embedding model behind the alias (here the stub's stand-in,
    // without the inference stack): every passage is embedded again by
    // it, and search works throughout.
    let up = stack.sesh(&["up"]);
    assert!(
        up.status.success(),
        "{}",
        String::from_utf8_lossy(&up.stderr)
    );
    let mut ana = Mcp::connect(&stack.token("anabot")).expect("anabot reconnects");
    stack.wait_embedded("stub-embed/384");
    let v = search(&mut ana, json!({"query": "Kari birthday"}));
    assert!(passages(&v)[0].contains("3 May"), "{v}");
    assert_eq!(
        (&v["meaning"], &v["reranked"]),
        (&json!(true), &json!(true)),
        "{v}"
    );
    let status = stack.sesh_ok(&["search", "status"]);
    assert!(
        status.contains("meaning: stub-embed (384 numbers a passage)"),
        "{status}"
    );
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "search"), "pass", "{checks}");
    assert_eq!(status_of(&checks, "network-layout"), "pass", "{checks}");
}
