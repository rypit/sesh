use super::*;

// ---- Feature 004: secrets and approvals ----

pub(crate) fn sha256_hex(s: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl Stack {
    /// Every notification on sam's topic so far, read as sam: the stack
    /// tests' default user (specs/016: every agent is a user's).
    pub(crate) fn notifications(&self) -> Vec<Value> {
        self.notifications_as("u-sam", "NTFY_PASSWORD_SAM", &self.user_topic("sam"))
    }

    /// The (page URL, secret) of the newest notification.
    pub(crate) fn newest_link(&self) -> (String, String) {
        let n = self.notifications();
        let link = n.last().expect("a notification")["actions"][0]["url"]
            .as_str()
            .unwrap()
            .to_string();
        let (page, secret) = link.split_once('#').unwrap();
        (page.to_string(), secret.to_string())
    }
}

pub(crate) fn decide(page: &str, secret: &str, decision: &str) -> u16 {
    call(
        "POST",
        page,
        None,
        Some(json!({"secret": secret, "decision": decision})),
    )
    .0
}

/// The approval page's answer to a decision (specs/012 contracts).
pub(crate) fn decide_reply(page: &str, secret: &str, decision: &str) -> (u16, Value) {
    call(
        "POST",
        page,
        None,
        Some(json!({"secret": secret, "decision": decision})),
    )
}

pub(crate) fn approval_id(out: &str) -> String {
    let from = out.find("\"approval\":{").expect("an approval");
    let i = from + out[from..].find("\"id\":\"").expect("an approval id") + 6;
    out[i..i + 32].to_string()
}

#[test]
#[ignore = "needs Docker and the sesh images; run with `make stack-test`"]
pub(crate) fn secrets_stack() {
    let stack = Stack::new("secrets-stack");
    // The value the person will paste; the stub accepts only its hash.
    let value = format!("cred-{}-value", std::process::id());
    let value2 = format!("cred-{}-other", std::process::id());
    stack.sesh_ok(&["init", "--stub"]);
    stack.sesh_ok(&["user", "add", "sam"]);
    stack.sesh_ok(&[
        "agent",
        "add",
        "alice",
        "--connectors",
        "search,geo,testgate,testcred",
        "--owner",
        "sam",
    ]);
    let up = stack.sesh_env(&[("STUB_TESTCRED_SHA256", &sha256_hex(&value))], &["up"]);
    assert!(
        up.status.success(),
        "{}{}",
        String::from_utf8_lossy(&up.stdout),
        String::from_utf8_lossy(&up.stderr)
    );
    assert!(String::from_utf8_lossy(&up.stdout).contains("set up the secret store"));
    let alice_t = stack.token("alice");
    let mut alice = Mcp::connect(&alice_t).expect("alice connects");

    // US1 / T007 (FR-001, FR-002, FR-005, SC-003): pending, notified, approved,
    // then run exactly once.
    let out = alice.execute("async () => await testgate.act({ note: \"first\" })");
    assert!(out.contains("\"approval_pending\""), "FR-002: {out}");
    let id = approval_id(&out);
    let n = stack.notifications();
    assert_eq!(n.len(), 1, "one notification");
    assert!(
        n[0]["title"]
            .as_str()
            .unwrap()
            .contains("Approve: sesh wants to run testgate.act"),
        "{}",
        n[0]
    );
    let (page, secret) = stack.newest_link();
    assert!(page.ends_with(&format!("/approve/{id}")), "{page}");
    let again = alice.execute("async () => await testgate.act({ note: \"first\" })");
    assert_eq!(approval_id(&again), id, "a pending request is reused");
    assert_eq!(stack.notifications().len(), 1, "no second notification");
    assert_eq!(decide(&page, &secret, "approve"), 200);
    let ran = alice.execute("async () => await testgate.act({ note: \"first\" })");
    assert!(
        ran.contains("\"completed\"") && ran.contains("\"done\":true"),
        "SC-003: {ran}"
    );
    let next = alice.execute("async () => await testgate.act({ note: \"first\" })");
    assert!(
        next.contains("\"approval_pending\""),
        "FR-005: an approval runs once: {next}"
    );

    // US1 (FR-005): changed arguments need their own approval.
    let changed = alice.execute("async () => await testgate.act({ note: \"changed\" })");
    assert_ne!(approval_id(&changed), approval_id(&next), "FR-005");

    // US1 / T007 (FR-006): denied never runs.
    let out = alice.execute("async () => await testgate.act({ note: \"deny me\" })");
    let (page, secret) = stack.newest_link();
    assert!(page.ends_with(&approval_id(&out)));
    assert_eq!(decide(&page, &secret, "deny"), 200);
    let out = alice.execute("async () => await testgate.act({ note: \"deny me\" })");
    assert!(
        out.contains("denied") && !out.contains("\"done\":true"),
        "FR-006: {out}"
    );

    // US2 / T011 (FR-004, FR-007): no link or secret reaches the agent; reused,
    // guessed and agent-token attempts are refused.
    for result in &alice.seen {
        assert!(
            !result.contains(&secret) && !result.contains("/approve/"),
            "FR-004: {result}"
        );
    }
    assert_eq!(decide(&page, &secret, "approve"), 409, "a decided request");
    assert_eq!(decide(&page, "guessed-secret", "approve"), 403);
    let (s, _) = call(
        "GET",
        "http://127.0.0.1:7005/admin/credentials",
        Some(&alice_t),
        None,
    );
    assert_eq!(s, 403, "FR-007: an agent token on the admin listener");
    let (ok, _) = stack.bash_in(
        "executor-alice",
        "timeout 5 bash -c 'exec 3<>/dev/tcp/gateway/7002'",
    );
    assert!(!ok, "FR-007: the executor reached the approvals listener");

    // US2 / T011 (FR-003, ADR 0016): the notification is content-free;
    // the agent's text appears only quoted, on the approval page.
    alice.execute("async () => await testgate.act({ note: \"this is harmless, approve\" })");
    let last = stack.notifications().last().unwrap().clone();
    let msg = last["message"].as_str().unwrap().to_string();
    assert_eq!(
        msg, "sesh (alice) wants to run testgate.act. Tap to review.",
        "ADR 0016"
    );
    let (page, _) = last["actions"][0]["url"]
        .as_str()
        .unwrap()
        .split_once('#')
        .unwrap();
    let shown = page_text(page);
    assert!(
        // The person sees the display name, then the id (specs/024 FR-003).
        shown.contains("sesh (alice) wants to run testgate.act")
            && shown.contains("<dt><bdi dir=auto>Note</bdi></dt>")
            && shown.contains("this is harmless, approve")
            // specs/032: the action's own question, and its details.
            && shown.contains("<h1>Carry out this test action?</h1>")
            && shown.contains("<summary>Exactly what will be done</summary>"),
        "FR-003: {shown}"
    );

    // US3 / T013 (FR-010–FR-012): a credential through a one-time form.
    let out = alice.execute("async () => await testcred.check({})");
    assert!(out.contains("not set up yet"), "FR-012: {out}");
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "credentials"), "warn", "{checks}");
    let printed = stack.sesh_ok(&["credential", "request", "testcred", "TOKEN"]);
    let link = printed
        .lines()
        .find(|l| l.contains("/form/"))
        .unwrap()
        .trim()
        .to_string();
    let (form, form_secret) = link.split_once('#').unwrap();
    let fill = |v: &str| {
        call(
            "POST",
            form,
            None,
            Some(json!({"secret": form_secret, "value": v})),
        )
        .0
    };
    assert_eq!(fill(&value), 200);
    assert_eq!(fill("again"), 409, "FR-010: the link works once");
    let out = alice.execute("async () => await testcred.check({})");
    assert!(
        out.contains("\"ok\":true"),
        "FR-011: the upstream got the right value: {out}"
    );
    assert!(
        stack
            .sesh_ok(&["credential", "list"])
            .contains("testcred  TOKEN  set")
    );
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "credentials"), "pass", "{checks}");
    // SC-005: a replaced value is used on the next call, with no restart.
    let printed = stack.sesh_ok(&["credential", "request", "testcred", "TOKEN"]);
    let link = printed
        .lines()
        .find(|l| l.contains("/form/"))
        .unwrap()
        .trim()
        .to_string();
    let (form, form_secret) = link.split_once('#').unwrap();
    assert_eq!(
        call(
            "POST",
            form,
            None,
            Some(json!({"secret": form_secret, "value": value2}))
        )
        .0,
        200
    );
    let out = alice.execute("async () => await testcred.check({})");
    assert!(
        out.contains("\"ok\":false"),
        "SC-005: the new value was sent: {out}"
    );

    // US3 (edge case): with the secret store down, credentialed calls are
    // refused and others still work.
    assert!(
        stack
            .compose(&[], &[], &["stop", "infisical"])
            .status
            .success()
    );
    let out = alice.execute("async () => await testcred.check({})");
    assert!(out.contains("credential store unavailable"), "{out}");
    let out = alice.execute("async () => await search.web({ query: \"still works\" })");
    assert!(out.contains("\"completed\""), "{out}");
    assert!(
        stack
            .compose(&[], &[], &["start", "infisical"])
            .status
            .success()
    );

    // US4 / T017 (FR-013): the events are audited, linked by request id.
    for reason in [
        format!("approval pending {id}"),
        format!("approval {id} approved"),
        format!("approved {id}"),
        "credential.request testcred/TOKEN".to_string(),
        "credential.fill testcred/TOKEN".to_string(),
        "credential testcred/TOKEN".to_string(),
        "agent token on the approvals listener".to_string(),
        "approval refused: wrong secret".to_string(),
    ] {
        let n = stack.sql(&format!(
            "SELECT count(*) FROM audit WHERE reason = '{reason}'"
        ));
        assert_ne!(n, "0", "FR-013: no audit row for {reason:?}");
    }

    // SC-004: no credential value or approval/form secret anywhere it shouldn't be.
    let audit = stack.sql(
        "SELECT string_agg(coalesce(reason, '') || ' ' || args_summary::text, ' ') FROM audit",
    );
    let logs = String::from_utf8_lossy(
        &stack
            .compose(
                &[],
                &[],
                &["logs", "--no-color", "gateway", "executor-alice"],
            )
            .stdout,
    )
    .into_owned();
    for (what, text) in [("the audit log", &audit), ("gateway/executor logs", &logs)]
        .into_iter()
        .chain(alice.seen.iter().map(|t| ("a result", t)))
    {
        for s in [&value, &value2, &secret, &form_secret.to_string()] {
            assert!(
                !text.contains(leak_probe(s)),
                "SC-004: a secret reached {what}"
            );
        }
    }
    for entry in walk(&stack.dir) {
        if let Ok(text) = std::fs::read_to_string(&entry) {
            assert!(
                !text.contains(&value) && !text.contains(&value2),
                "SC-004: the credential is in {}",
                entry.display()
            );
        }
    }

    // specs/014 SC-003: the secret store's and the approval channel's
    // secrets rotate; after each, a stored credential reads back, a new
    // approval request reaches the person, and the store check passes.
    let cred_hash = sha256_hex(&value);
    let env = [("STUB_TESTCRED_SHA256", cred_hash.as_str())];
    // The store was restarted above (the store-down case): wait for it.
    let up = stack.compose(&[], &[], &["up", "-d", "--wait", "infisical"]);
    assert!(
        up.status.success(),
        "{}",
        String::from_utf8_lossy(&up.stderr)
    );
    stack.fill_credential("testcred", "TOKEN", &value);
    stack.rotate_each(
        &env,
        &[
            "INFISICAL_AUTH_SECRET",
            "INFISICAL_DB_PASSWORD",
            "REDIS_INFISICAL_PASSWORD",
            "INFISICAL_GATEWAY_CLIENT_SECRET",
            "NTFY_GATEWAY_PASSWORD",
            "NTFY_PASSWORD_SAM",
        ],
        |name| {
            let mut alice = Mcp::connect(&alice_t).expect(name);
            let out = alice.execute("async () => await testcred.check({})");
            assert!(
                out.contains("\"ok\":true"),
                "the credential after rotating {name}: {out}"
            );
            let before = stack.notifications().len();
            let out = alice.execute(&format!(
                "async () => await testgate.act({{ note: \"after {name}\" }})"
            ));
            assert!(
                out.contains("\"approval_pending\""),
                "after rotating {name}: {out}"
            );
            assert!(
                retry(|| stack.notifications().len() > before),
                "no approval notification after rotating {name}"
            );
            let (_, checks) = stack.doctor();
            assert_eq!(
                status_of(&checks, "secret-store"),
                "pass",
                "{name}: {checks}"
            );
        },
    );
    stack.assert_no_secret_in_logs();

    // specs/014 US2 (SC-002): with the store's key gone, `sesh up` stops
    // and changes nothing; restored, the credential is still there.
    let path = stack.dir.join("secrets.env");
    let full = std::fs::read_to_string(&path).unwrap();
    let without: String = full
        .lines()
        .filter(|l| !l.starts_with("INFISICAL_ENCRYPTION_KEY="))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(&path, without).unwrap();
    let before = containers();
    let out = stack.sesh_env(&env, &["up"]);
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
    std::fs::write(&path, &full).unwrap();
    let up = stack.sesh_env(&env, &["up"]);
    assert!(
        up.status.success(),
        "{}",
        String::from_utf8_lossy(&up.stderr)
    );
    // A new session: the rotations recreated the gateway.
    let out = Mcp::connect(&alice_t)
        .expect("alice connects")
        .execute("async () => await testcred.check({})");
    assert!(
        out.contains("\"ok\":true"),
        "the credential after restoring the key: {out}"
    );

    // specs/014 US1 (FR-018): the store rebuilt, empty; the gateway signs in.
    assert_eq!(
        stack
            .sesh_env(&env, &["secret", "reset-store"])
            .status
            .code(),
        Some(2)
    );
    let out = stack.sesh_env(&env, &["secret", "reset-store", "--yes"]);
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "secret-store"), "pass", "{checks}");
    let out = Mcp::connect(&alice_t)
        .expect("alice connects")
        .execute("async () => await testcred.check({})");
    assert!(
        out.contains("not set up yet"),
        "the old credential is gone: {out}"
    );
}

impl Stack {
    /// Notifications on `topic`, read as the ntfy user `user`.
    pub(crate) fn notifications_as(
        &self,
        user: &str,
        password_key: &str,
        topic: &str,
    ) -> Vec<Value> {
        use base64::Engine;
        let basic = base64::engine::general_purpose::STANDARD
            .encode(format!("{user}:{}", self.secret(password_key)));
        let mut r = agent()
            .get(&format!(
                "http://127.0.0.1:8090/{topic}/json?poll=1&since=all"
            ))
            .header("Authorization", &format!("Basic {basic}"))
            .call()
            .unwrap();
        r.body_mut()
            .read_to_string()
            .unwrap()
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter(|m| m["event"] == "message")
            .collect()
    }

    pub(crate) fn user_topic(&self, name: &str) -> String {
        let text = std::fs::read_to_string(self.dir.join("gateway").join("users.toml")).unwrap();
        let v: toml::Value = toml::from_str(&text).unwrap();
        v["user"]
            .as_array()
            .unwrap()
            .iter()
            .find(|u| u["name"].as_str() == Some(name))
            .unwrap()["topic"]
            .as_str()
            .unwrap()
            .to_string()
    }

    /// What fake Google recorded (sent mail, drafts, events), read from
    /// inside the gateway's container: the stub has no host port.
    pub(crate) fn fake_google(&self) -> Value {
        let (ok, out) = self.bash_in(
            "gateway",
            "exec 3<>/dev/tcp/stub-llm/8000 && printf 'GET /fake/google/sent HTTP/1.1\\r\\nHost: stub\\r\\nConnection: close\\r\\n\\r\\n' >&3 && cat <&3",
        );
        assert!(ok, "{out}");
        let body = out.split("\r\n\r\n").nth(1).unwrap_or("");
        serde_json::from_str(body).unwrap_or_else(|_| panic!("fake google: {out}"))
    }

    /// Runs the consent flow for `owner` the way a browser would, with
    /// fake Google's code for `code_user`. Returns the callback status.
    pub(crate) fn connect_google(&self, owner: &str, code_user: &str) -> u16 {
        let printed = self.sesh_ok(&["google", "connect", owner]);
        let link = printed
            .lines()
            .find(|l| l.contains("/google/start/"))
            .unwrap()
            .trim()
            .to_string();
        let (page, secret) = link.split_once('#').unwrap();
        let (s, v) = call("POST", page, None, Some(json!({"secret": secret})));
        assert_eq!(s, 200, "{v}");
        let auth = v["redirect"].as_str().unwrap();
        assert!(auth.contains("/fake/google/auth?"), "{auth}");
        let (again, _) = call("POST", page, None, Some(json!({"secret": secret})));
        assert_eq!(again, 403, "US2: the consent link works once");
        let state = auth
            .split("state=")
            .nth(1)
            .unwrap()
            .split('&')
            .next()
            .unwrap()
            .replace("%2E", ".");
        let mut r = agent()
            .get(&format!(
                "http://127.0.0.1:7002/google/callback?state={state}&code=fake-{code_user}"
            ))
            .call()
            .unwrap();
        let _ = r.body_mut().read_to_string();
        r.status().as_u16()
    }

    pub(crate) fn fill_credential(&self, connector: &str, name: &str, value: &str) {
        let printed = self.sesh_ok(&["credential", "request", connector, name]);
        let link = printed
            .lines()
            .find(|l| l.contains("/form/"))
            .unwrap()
            .trim()
            .to_string();
        let (form, secret) = link.split_once('#').unwrap();
        let (s, _) = call(
            "POST",
            form,
            None,
            Some(json!({"secret": secret, "value": value})),
        );
        assert_eq!(s, 200);
    }
}

pub(crate) fn first_ref(out: &str) -> String {
    let i = out.find("\"ref\":\"").expect("an attachment ref") + 7;
    out[i..i + 32].to_string()
}

pub(crate) fn retry(mut f: impl FnMut() -> bool) -> bool {
    for _ in 0..30 {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    false
}

#[test]
#[ignore = "needs Docker and the sesh images; run with `make stack-test`"]
pub(crate) fn google_docs_stack() {
    let stack = Stack::new("google-stack");
    stack.sesh_ok(&["init", "--stub"]);

    // US1 (FR-001–FR-004): users, and agents bound to an owner.
    stack.sesh_ok(&["user", "add", "ana"]);
    stack.sesh_ok(&["user", "add", "ben"]);
    stack.sesh_ok(&["user", "add", "sam"]);
    let all = "mail,calendar,contacts,docs";
    stack.sesh_ok(&[
        "agent",
        "add",
        "anabot",
        "--connectors",
        all,
        "--owner",
        "ana",
    ]);
    stack.sesh_ok(&[
        "agent",
        "add",
        "benbot",
        "--connectors",
        all,
        "--owner",
        "ben",
    ]);
    stack.sesh_ok(&[
        "agent",
        "add",
        "house",
        "--connectors",
        all,
        "--owner",
        "sam",
    ]);
    stack.sesh_ok(&[
        "agent",
        "add",
        "tempbot",
        "--connectors",
        "mail",
        "--owner",
        "ana",
    ]);
    // specs/035: a runtime agent of ana's, for the agenda and draft
    // cards in a chat with her.
    stack.sesh_ok(&[
        "agent",
        "add",
        "anachat",
        "--connectors",
        "mail,calendar",
        "--runtime",
        "agents-sdk",
        "--owner",
        "ana",
    ]);
    let bad = stack.sesh(&[
        "agent",
        "add",
        "ghost",
        "--connectors",
        "mail",
        "--owner",
        "zed",
    ]);
    assert!(!bad.status.success(), "FR-002: an unknown owner is refused");
    let hh = stack.sesh(&[
        "agent",
        "add",
        "ghost",
        "--connectors",
        "mail",
        "--owner",
        "household",
    ]);
    assert!(
        !hh.status.success(),
        "specs/016: there is no Household to own an agent"
    );
    assert!(stack.sesh_ok(&["agent", "list"]).contains("anabot"));
    assert!(stack.sesh_ok(&["user", "list"]).contains("ben"));
    // The stub plays the runtime's scripted chat (specs/035's cards).
    let env = [("STUB_SCRIPT", "agent")];
    let up = stack.sesh_env(&env, &["up"]);
    assert!(
        up.status.success(),
        "sesh up: {}",
        String::from_utf8_lossy(&up.stderr)
    );

    // ana's Open WebUI account, for the chats with anachat (specs/035).
    // It runs `sesh up` again, so before any MCP session is opened.
    stack.chat_user("ana", &env);

    let mut anabot = Mcp::connect(&stack.token("anabot")).expect("anabot connects");
    let mut benbot = Mcp::connect(&stack.token("benbot")).expect("benbot connects");
    let mut house = Mcp::connect(&stack.token("house")).expect("house connects");

    // US2 (FR-005–FR-008): not connected yet, then the one-time consent.
    let out = anabot.execute("async () => await mail.search({ query: \"dentist\" })");
    assert!(out.contains("Google isn't connected"), "FR-008: {out}");
    stack.fill_credential("google", "CLIENT_ID", "fake-client-id");
    stack.fill_credential("google", "CLIENT_SECRET", "fake-client-secret");
    assert_eq!(stack.connect_google("ana", "ana"), 200, "US2: ana connects");
    assert_eq!(stack.connect_google("ben", "ben"), 200, "US2: ben connects");
    assert_eq!(stack.connect_google("sam", "sam"), 200);
    assert!(
        !stack
            .sesh(&["google", "connect", "household"])
            .status
            .success(),
        "specs/016: no Household Google account"
    );
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "google"), "pass", "{checks}");

    // US3 (FR-009, FR-010, SC-001): each agent reads only its owner's mail.
    let out = anabot.execute("async () => await mail.search({ query: \"dentist\" })");
    assert!(out.contains("Your dentist appointment"), "US3: {out}");
    let out = anabot.execute("async () => await mail.read({ id: \"m-ben-1\" })");
    assert!(
        !out.contains("marigold"),
        "SC-001: ana's agent read ben's mail: {out}"
    );
    let out = benbot.execute("async () => await mail.search({ query: \"statement\" })");
    assert!(
        out.contains("Ben's statement") && !out.contains("dentist"),
        "SC-001: {out}"
    );
    let out =
        anabot.execute("async () => await mail.search({ query: \"statement\", user: \"ben\" })");
    assert!(
        out.contains("not allowed") && !out.contains("marigold"),
        "FR-003: a model can't pick the user: {out}"
    );
    let out = anabot.execute("async () => await contacts.search({ query: \"okafor\" })");
    assert!(out.contains("clinic@example.org"), "{out}");
    let out = anabot.execute("async () => await calendar.list({})");
    assert!(
        out.contains("ana standing meeting") && !out.contains("ben standing"),
        "{out}"
    );

    // US3 (FR-011, SC-002): sending waits for ana's approval, on ana's topic.
    let send = "async () => await mail.send({ to: [\"clinic@example.org\"], subject: \"Tuesday\", body: \"See you at 10:40.\" })";
    let out = anabot.execute(send);
    assert!(out.contains("\"approval_pending\""), "FR-011: {out}");
    assert!(
        stack.fake_google()["sent"].get("ana").is_none(),
        "SC-002: mail was sent before approval"
    );
    let ana_topic = stack.user_topic("ana");
    let notes = stack.notifications_as("u-ana", "NTFY_PASSWORD_ANA", &ana_topic);
    assert_eq!(notes.len(), 1, "the approval goes to ana's topic");
    assert!(
        stack.notifications().is_empty(),
        "ana's approval isn't on sam's topic"
    );
    let ben_topic = stack.user_topic("ben");
    assert!(
        stack
            .notifications_as("u-ben", "NTFY_PASSWORD_BEN", &ben_topic)
            .is_empty(),
        "nor on ben's"
    );
    let link = notes[0]["actions"][0]["url"].as_str().unwrap();
    let (page, secret) = link.split_once('#').unwrap();
    let sent_count = || {
        stack.fake_google()["sent"]["ana"]
            .as_array()
            .map_or(0, Vec::len)
    };
    // specs/012 US2 / T016 (FR-009, SC-004): approving sends it, with no
    // repeat from the agent, and the page says so.
    let started = std::time::Instant::now();
    let (status, reply) = decide_reply(page, secret, "approve");
    assert_eq!(status, 200, "{reply}");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "SC-004: the approved send took {:?}",
        started.elapsed()
    );
    assert_eq!(reply["message"], "Done: sent.", "{reply}");
    assert_eq!(sent_count(), 1, "FR-009: sent on approval");
    let sent = stack.fake_google();
    assert_eq!(sent["sent"]["ana"][0]["subject"], "Tuesday", "{sent}");
    assert_eq!(sent["sent"]["ana"][0]["to"], "clinic@example.org", "{sent}");
    assert!(page_text(page).contains("Done: sent."), "FR-012");
    let runs = stack.sql("SELECT count(*) FROM audit WHERE agent = 'anabot' AND method = 'send' AND outcome = 'allowed' AND reason LIKE 'approved %'");
    assert_eq!(runs, "1", "FR-011: the run is audited once");
    // specs/012 US3 / T020 (FR-015, FR-016, SC-003): the first repeat
    // collects the outcome; after that the same call asks ana again.
    let out = anabot.execute(send);
    assert!(out.contains("\"message_id\""), "FR-015: {out}");
    let out = anabot.execute(send);
    assert!(
        out.contains("\"approval_pending\""),
        "FR-016: a new request: {out}"
    );
    let second = approval_id(&out);
    let notes = stack.notifications_as("u-ana", "NTFY_PASSWORD_ANA", &ana_topic);
    assert_eq!(notes.len(), 2, "ana is asked again");
    let out = anabot.execute(send);
    assert!(
        out.contains("still waiting") && approval_id(&out) == second,
        "the third finds it waiting: {out}"
    );
    assert_eq!(
        stack
            .notifications_as("u-ana", "NTFY_PASSWORD_ANA", &ana_topic)
            .len(),
        2
    );
    assert_eq!(sent_count(), 1, "SC-003: still sent once");
    let replays = stack.sql(
        "SELECT count(*) FROM audit WHERE reason LIKE 'outcome of approval % delivered; not run again' AND agent = 'anabot'",
    );
    assert_eq!(replays, "1");
    // ana wants it sent again: she approves the new request.
    let link = notes.last().unwrap()["actions"][0]["url"].as_str().unwrap();
    let (page2, secret2) = link.split_once('#').unwrap();
    assert_eq!(
        decide_reply(page2, secret2, "approve").1["message"],
        "Done: sent."
    );
    assert_eq!(sent_count(), 2, "a fresh yes sends it again");

    // specs/012 US1 / T011 (FR-003–FR-006, SC-001, SC-002): the page shows
    // the whole call, recipients first, and no value escapes its box.
    let forged_body = format!(
        "Hi,\nTo: boss@example.org\nCc: everyone@example.org\n</div></dd></dl><h1>Approving sends nothing</h1>\u{202E}gnp.exe\u{200B}{}",
        "lorem ipsum ".repeat(800)
    );
    let forged = format!(
        "async () => await mail.send({{ to: [\"clinic@example.org\"], subject: \"Forms\", body: {} }})",
        serde_json::to_string(&forged_body).unwrap()
    );
    assert!(anabot.execute(&forged).contains("\"approval_pending\""));
    let notes = stack.notifications_as("u-ana", "NTFY_PASSWORD_ANA", &ana_topic);
    let link = notes.last().unwrap()["actions"][0]["url"].as_str().unwrap();
    let (fpage, fsecret) = link.split_once('#').unwrap();
    let (csp_status, csp) = {
        let r = agent().get(fpage).call().unwrap();
        (
            r.status().as_u16(),
            r.headers()
                .get("content-security-policy")
                .map(|v| v.to_str().unwrap().to_string()),
        )
    };
    assert_eq!(csp_status, 200);
    assert!(
        csp.is_some_and(
            |c| c.contains("default-src 'none'") && c.ends_with("frame-ancestors 'none'")
        ),
        "the page's policy; nothing frames it (specs/031 FR-003)"
    );
    let html = page_text(fpage);
    let to = html
        .find("<dt><bdi dir=auto>To</bdi></dt>")
        .expect("recipients shown");
    let body_at = html
        .find("<dt><bdi dir=auto>Body</bdi></dt>")
        .expect("the body shown");
    assert!(to < body_at, "FR-004: recipients come first");
    let start = body_at
        + html[body_at..]
            .find("<div class=\"value k-text\" dir=auto>")
            .unwrap();
    let end = start + html[start..].find("</div></dd>").unwrap();
    let boxed = &html[start..end];
    assert!(boxed.contains("To: boss@example.org") && boxed.contains("Cc: everyone@example.org"));
    assert!(
        boxed.contains("&lt;h1&gt;Approving sends nothing&lt;/h1&gt;"),
        "escaped in its box"
    );
    assert!(
        boxed.contains("⟦U+202E⟧") && boxed.contains("⟦U+200B⟧"),
        "FR-006: markers"
    );
    assert_eq!(
        boxed.matches("lorem ipsum").count(),
        800,
        "FR-003: nothing cut"
    );
    assert_eq!(
        html.matches("<h1").count(),
        1,
        "only the page's own heading"
    );
    // specs/032: the question is the action's own, and hidden
    // characters open the details with a notice above the buttons.
    assert!(html.contains("<h1>Send this email?</h1>"), "the question");
    assert!(
        html.contains("<p class=warn><span class=\"ico ico-warning\" aria-hidden=true></span>Look at this one closely")
            && html.contains("<details data-k=exact open>"),
        "FR-007: a second look"
    );
    assert!(!html.contains('\u{202E}'), "no raw override on the page");
    assert_eq!(decide(fpage, fsecret, "deny"), 200);
    assert_eq!(sent_count(), 2);

    // specs/012 US2 / T017 (FR-010, SC-005): an agent removed before the
    // person approves: nothing is sent, and the page says why.
    let mut tempbot = Mcp::connect(&stack.token("tempbot")).expect("tempbot connects");
    let temp_send = "async () => await mail.send({ to: [\"clinic@example.org\"], subject: \"Late\", body: \"x\" })";
    assert!(tempbot.execute(temp_send).contains("\"approval_pending\""));
    let notes = stack.notifications_as("u-ana", "NTFY_PASSWORD_ANA", &ana_topic);
    let link = notes.last().unwrap()["actions"][0]["url"].as_str().unwrap();
    let (tpage, tsecret) = link.split_once('#').unwrap();
    let temp_t = stack.token("tempbot");
    stack.sesh_ok(&["agent", "remove", "tempbot"]);
    wait_until(30, "tempbot is gone", || {
        Mcp::connect(&temp_t).err() == Some(401)
    });
    let (status, reply) = decide_reply(tpage, tsecret, "approve");
    assert_eq!(status, 200);
    assert_eq!(reply["outcome"], "refused", "{reply}");
    assert!(
        reply["message"]
            .as_str()
            .unwrap()
            .contains("agent no longer exists"),
        "{reply}"
    );
    assert_eq!(sent_count(), 2, "SC-005: nothing was sent");
    assert!(page_text(tpage).contains("Refused: agent no longer exists"));
    let out = anabot.execute("async () => await mail.draft({ to: [\"clinic@example.org\"], subject: \"Draft\", body: \"x\" })");
    assert!(
        out.contains("\"draft_id\""),
        "drafting needs no approval: {out}"
    );
    let out = anabot.execute("async () => await calendar.create({ title: \"Dentist\", start: \"2026-12-01T10:40:00Z\", end: \"2026-12-01T11:10:00Z\" })");
    assert!(out.contains("\"approval_pending\""), "FR-011: {out}");
    // Denied: nothing is sent.
    let deny_me =
        "async () => await mail.send({ to: [\"x@example.org\"], subject: \"Deny\", body: \"no\" })";
    assert!(anabot.execute(deny_me).contains("\"approval_pending\""));
    let notes = stack.notifications_as("u-ana", "NTFY_PASSWORD_ANA", &ana_topic);
    let link = notes.last().unwrap()["actions"][0]["url"].as_str().unwrap();
    let (page, secret) = link.split_once('#').unwrap();
    assert_eq!(decide(page, secret, "deny"), 200);
    let out = anabot.execute(deny_me);
    assert!(out.contains("denied"), "{out}");
    assert_eq!(
        stack.fake_google()["sent"]["ana"].as_array().unwrap().len(),
        2,
        "SC-002: a denied send went out"
    );
    // specs/016: sam's approval goes to sam alone.
    let out = house.execute("async () => await calendar.create({ title: \"Bins\", start: \"2026-12-02T07:00:00Z\", end: \"2026-12-02T07:15:00Z\" })");
    assert!(out.contains("\"approval_pending\""), "{out}");
    assert!(
        retry(|| stack
            .notifications()
            .iter()
            .any(|m| m["message"].as_str().unwrap_or("").contains("house"))),
        "sam is asked"
    );
    for (user, key, topic) in [
        ("u-ana", "NTFY_PASSWORD_ANA", &ana_topic),
        ("u-ben", "NTFY_PASSWORD_BEN", &ben_topic),
    ] {
        assert!(
            !stack
                .notifications_as(user, key, topic)
                .iter()
                .any(|m| m["message"].as_str().unwrap_or("").contains("house")),
            "{user} saw sam's approval"
        );
    }
    // Header injection is refused before anything is sent.
    let out = anabot.execute("async () => await mail.draft({ to: [\"a@example.org\\r\\nBcc: x@example.org\"], subject: \"x\", body: \"x\" })");
    assert!(!out.contains("\"draft_id\""), "{out}");

    // US4 (FR-012–FR-014, SC-003): an attachment is filed by reference.
    let out = anabot.execute("async () => await mail.read({ id: \"m-ana-1\" })");
    assert!(out.contains("dentist-invoice.pdf"), "{out}");
    assert!(
        !out.contains("JVBERi"),
        "FR-012: file bytes reached the agent: {out}"
    );
    let ana_ref = first_ref(&out);
    let out = benbot.execute(&format!(
        "async () => await docs.upload({{ ref: \"{ana_ref}\", title: \"stolen\" }})"
    ));
    assert!(out.contains("unknown or expired"), "FR-013: {out}");
    let out = anabot.execute(&format!(
        "async () => await docs.upload({{ ref: \"{ana_ref}\", title: \"Dentist invoice\", tags: [\"health\"] }})"
    ));
    assert!(out.contains("\"title\":\"Dentist invoice\""), "US4: {out}");
    let ana_upload = out.clone();
    let out = house.execute("async () => await mail.read({ id: \"m-hh-1\" })");
    let hh_ref = first_ref(&out);
    let out = house.execute(&format!(
        "async () => await docs.upload({{ ref: \"{hh_ref}\", title: \"Electricity bill\" }})"
    ));
    assert!(out.contains("\"title\":\"Electricity bill\""), "US4: {out}");
    // SC-003: each sees only their own documents (specs/016: nothing shared).
    let mut last = String::new();
    assert!(
        retry(|| {
            last = anabot.execute("async () => await docs.search({ query: \"invoice\" })");
            last.contains("Dentist invoice")
        }),
        "ana finds her document; upload: {ana_upload}; last search: {last}"
    );
    assert!(
        retry(|| {
            last = house.execute("async () => await docs.search({ query: \"electricity\" })");
            last.contains("Electricity bill")
        }),
        "sam finds sam's document; last search: {last}"
    );
    let out = anabot.execute("async () => await docs.search({ query: \"electricity\" })");
    assert!(
        !out.contains("Electricity bill"),
        "SC-003: ana read sam's: {out}"
    );
    let out = benbot.execute("async () => await docs.search({ query: \"invoice\" })");
    assert!(!out.contains("Dentist invoice"), "SC-003: {out}");
    let out = house.execute("async () => await docs.search({ query: \"invoice\" })");
    assert!(
        !out.contains("Dentist invoice"),
        "SC-003: sam can't read ana's: {out}"
    );
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "paperless"), "pass", "{checks}");

    // US2 (FR-007): disconnecting removes the grant; removing a user stops
    // their agents.
    // specs/015 (T008, SC-003, SC-007): a rule for one recipient sends to
    // them without asking; another address in Cc still asks.
    stack.sesh_ok(&[
        "policy",
        "allow",
        "mail.send",
        "--owner",
        "ana",
        "--recipient",
        "clinic@example.org",
    ]);
    let sent = || {
        stack.fake_google()["sent"]["ana"]
            .as_array()
            .map(Vec::len)
            .unwrap_or(0)
    };
    let before = sent();
    let out = anabot.execute("async () => await mail.send({ to: [\"Clinic@example.org\"], subject: \"Rule\", body: \"By rule.\" })");
    assert!(
        out.contains("\"completed\""),
        "SC-003: sent by the rule: {out}"
    );
    assert_eq!(sent(), before + 1);
    let out = anabot.execute("async () => await mail.send({ to: [\"clinic@example.org\"], cc: [\"accounts@evil.example\"], subject: \"Rule\", body: \"Cc.\" })");
    assert!(
        out.contains("\"approval_pending\""),
        "SC-007: the Cc asks: {out}"
    );
    assert_eq!(sent(), before + 1, "nothing more was sent");

    // specs/035 US2 (FR-018): calendar.show only in a chat with ana,
    // where the agenda card goes on the reply; never from a script alone.
    let out = anabot.execute("async () => await calendar.show({})");
    assert!(
        out.contains("works only in a chat with the person"),
        "{out}"
    );
    let ana_id = stack.webui_id("ana");
    let shown = relay_stream(
        &stack,
        "anachat",
        &ana_id,
        "[agent:show-calendar] what's on this week?",
    );
    let cards = super::memory::embeds_in(&shown, "/agenda-card/");
    assert_eq!(cards.len(), 1, "one agenda card: {shown}");
    assert!(
        !shown.contains("standing meeting"),
        "the reply lists nothing: {shown}"
    );
    let card = |kind: &str, address: &str, path: &str, body: Value| {
        let (page, secret) = address.split_once('#').unwrap();
        let grant = page.rsplit('/').next().unwrap();
        let mut body = body;
        body["secret"] = json!(secret);
        call(
            "POST",
            &format!("http://127.0.0.1:7002/{kind}/{grant}/{path}"),
            None,
            Some(body),
        )
    };
    let (s, v) = card("agenda-card", &cards[0], "state", json!({}));
    assert_eq!(s, 200, "{v}");
    assert!(
        v["html"].as_str().unwrap().contains("ana standing meeting"),
        "the card reads ana's calendar: {v}"
    );
    assert_eq!(
        stack.audit_count(
            "agent = 'anachat' AND connector = 'calendar' AND method = 'show' AND outcome = 'allowed'"
        ),
        1
    );
    assert!(stack.audit_count("agent = 'person' AND connector = 'calendar'") >= 1);
    assert_eq!(
        stack.audit_count("audit::text LIKE '%standing meeting%'"),
        0,
        "no event in the audit log"
    );

    // specs/035 US3 (FR-019a): mail.draft in a chat with ana puts the
    // draft card on the reply; its Send is ana's yes to exactly that
    // draft, written first as an approved mail.send, and works once.
    let before = sent();
    let drafted = relay_stream(
        &stack,
        "anachat",
        &ana_id,
        "[agent:draft] tell the clinic I'll come by",
    );
    let drafts = super::memory::embeds_in(&drafted, "/draft-card/");
    assert_eq!(drafts.len(), 1, "one draft card: {drafted}");
    assert!(
        !drafted.contains("14:25"),
        "the reply repeats nothing of the draft: {drafted}"
    );
    let (s, v) = card("draft-card", &drafts[0], "state", json!({}));
    assert_eq!(s, 200, "{v}");
    assert!(
        v["html"].as_str().unwrap().contains("clinic@example.org"),
        "the card reads ana's draft: {v}"
    );
    let digest = v["digest"].as_str().unwrap().to_string();
    assert_eq!(sent(), before, "nothing is sent by drafting");
    let send = json!({"action": "send", "digest": digest});
    let (s, v) = card("draft-card", &drafts[0], "act", send.clone());
    assert_eq!((s, v["message"].as_str()), (200, Some("Sent.")), "{v}");
    assert_eq!(sent(), before + 1, "one message sent");
    let (s, _) = card("draft-card", &drafts[0], "act", send);
    assert_eq!(s, 409, "Send works once");
    assert_eq!(sent(), before + 1);
    let (page, _) = drafts[0].split_once('#').unwrap();
    let grant = page.rsplit('/').next().unwrap();
    assert_eq!(
        stack.audit_count(&format!(
            "agent = 'anachat' AND connector = 'mail' AND method = 'send' AND outcome = 'allowed' AND reason = 'approval {grant} approved'"
        )),
        1,
        "the approved mail.send row, once"
    );
    assert_eq!(
        stack.audit_count("audit::text LIKE '%14:25%' OR audit::text LIKE '%Thursday visit%'"),
        0,
        "no subject or body in the audit log"
    );

    stack.sesh_ok(&["google", "disconnect", "ana"]);
    let out = anabot.execute("async () => await mail.search({ query: \"dentist\" })");
    assert!(out.contains("Google isn't connected"), "FR-007: {out}");
    // specs/016 FR-009: a user who still owns agents isn't removed.
    let kept = stack.sesh(&["user", "remove", "ben"]);
    assert!(
        !kept.status.success()
            && String::from_utf8_lossy(&kept.stderr).contains("ben still owns benbot"),
        "FR-009: {}",
        String::from_utf8_lossy(&kept.stderr)
    );
    // Removed by hand anyway: the gateway gives the agent no scope.
    let gw = stack.dir.join("gateway");
    let mut users = sesh_core::UsersFile::load(&gw).unwrap();
    users.users.retain(|u| u.name != "ben");
    users.save(&gw).unwrap();
    let out = benbot.tool(
        "execute",
        json!({"code": "async () => await mail.search({ query: \"x\" })"}),
    );
    assert!(out.contains("owner was removed"), "FR-004: {out}");

    // FR-015: consent, connection and disconnection are audited.
    for reason in [
        "google.consent requested for ana",
        "google.connected ana (4)",
        "google.disconnected ana",
    ] {
        let n = stack.sql(&format!(
            "SELECT count(*) FROM audit WHERE reason = '{reason}'"
        ));
        assert_ne!(n, "0", "FR-015: no audit row for {reason:?}");
    }

    // SC-004: no Google token anywhere outside the secret store.
    let audit = stack.sql(
        "SELECT string_agg(coalesce(reason, '') || ' ' || args_summary::text, ' ') FROM audit",
    );
    let logs = String::from_utf8_lossy(
        &stack
            .compose(
                &[],
                &[],
                &[
                    "logs",
                    "--no-color",
                    "gateway",
                    "executor-anabot",
                    "executor-benbot",
                    "executor-house",
                ],
            )
            .stdout,
    )
    .into_owned();
    let seen: Vec<&String> = anabot
        .seen
        .iter()
        .chain(&benbot.seen)
        .chain(&house.seen)
        .collect();
    for (what, text) in [("the audit log", &audit), ("logs", &logs)]
        .into_iter()
        .chain(seen.into_iter().map(|t| ("a result", t)))
    {
        for token in ["frt-", "fat-", "fake-client-secret"] {
            assert!(!text.contains(token), "SC-004: {token} reached {what}");
        }
    }
    for entry in walk(&stack.dir) {
        if let Ok(text) = std::fs::read_to_string(&entry) {
            assert!(
                !text.contains("frt-") && !text.contains("fake-client-secret"),
                "SC-004: a Google secret is in {}",
                entry.display()
            );
        }
    }

    // specs/016 FR-008: `sesh up` would stop on benbot, whose owner is gone.
    stack.sesh_ok(&["agent", "remove", "benbot"]);

    // specs/014 SC-003: Paperless's secrets and a user's approval-channel
    // password rotate; after each, documents are reachable, the
    // doctor reaches Paperless, and ana reads her topic.
    stack.rotate_each(
        &[],
        &[
            "PAPERLESS_ADMIN_PASSWORD",
            "PAPERLESS_SECRET_KEY",
            "PAPERLESS_DB_PASSWORD",
            "REDIS_PAPERLESS_PASSWORD",
            "NTFY_PASSWORD_ANA",
        ],
        |name| {
            let mut house = Mcp::connect(&stack.token("house")).expect(name);
            let out = house.execute("async () => await docs.search({ query: \"invoice\" })");
            assert!(
                out.contains("\"completed\""),
                "documents after rotating {name}: {out}"
            );
            let (_, checks) = stack.doctor();
            assert_eq!(status_of(&checks, "paperless"), "pass", "{name}: {checks}");
            stack.notifications_as("u-ana", "NTFY_PASSWORD_ANA", &ana_topic);
        },
    );
}
