use super::*;

// ---- Feature 009: one agent end to end (specs/009-one-agent/tasks.md) ----

pub(crate) const RT_AGENT: &str = "sam-agent";
/// specs/016: a second person's agent, for the two-person checks.
pub(crate) const BEN_AGENT: &str = "ben-agent";

/// A chat straight to the gateway's chat listener, from inside Open WebUI's
/// container, as Open WebUI sends it: the runtime's key and a signed user
/// header for `sub`. Returns the HTTP status and the body.
/// A streamed chat through the relay, as Open WebUI sends one; returns
/// the raw event stream.
pub(crate) fn relay_stream(stack: &Stack, agent: &str, sub: &str, text: &str) -> String {
    let key = stack.secret(&format!(
        "AGENT_{}_API_KEY",
        agent.to_ascii_uppercase().replace('-', "_")
    ));
    let jwt = super::browser::webui_jwt(&stack.secret("WEBUI_JWT_SECRET"), sub);
    let req = json!({"model": agent, "stream": true,
        "messages": [{"role": "user", "content": text}]})
    .to_string()
    .replace('\'', "'\\''");
    let (_, out) = stack.bash_in(
        "open-webui",
        &format!(
            "curl -sS -N --max-time 120 -H 'Authorization: Bearer {key}' -H 'X-OpenWebUI-User-Jwt: {jwt}' -H 'Content-Type: application/json' -d '{req}' http://gateway-chat:7003/agent/{agent}/v1/chat/completions"
        ),
    );
    out
}

pub(crate) fn relay_chat(stack: &Stack, agent: &str, sub: &str, text: &str) -> (u16, String) {
    relay_chat_body(
        stack,
        agent,
        sub,
        json!({"model": agent, "stream": false,
            "messages": [{"role": "user", "content": text}]}),
    )
}

/// [`relay_chat`] with the whole request body.
pub(crate) fn relay_chat_body(stack: &Stack, agent: &str, sub: &str, req: Value) -> (u16, String) {
    let key = stack.secret(&format!(
        "AGENT_{}_API_KEY",
        agent.to_ascii_uppercase().replace('-', "_")
    ));
    let jwt = super::browser::webui_jwt(&stack.secret("WEBUI_JWT_SECRET"), sub);
    let req = req
        .to_string()
        // Inside single quotes in the shell.
        .replace('\'', "'\\''");
    let (_, out) = stack.bash_in(
        "open-webui",
        &format!(
            "curl -sS --max-time 120 -w '\\n%{{http_code}}' -H 'Authorization: Bearer {key}' -H 'X-OpenWebUI-User-Jwt: {jwt}' -H 'Content-Type: application/json' -d '{req}' http://gateway-chat:7003/agent/{agent}/v1/chat/completions"
        ),
    );
    let (body, code) = out.trim_end().rsplit_once('\n').unwrap_or(("", out.trim()));
    (code.trim().parse().unwrap_or(0), body.to_string())
}

/// One chat turn through Open WebUI; returns the assistant's text.
pub(crate) fn webui_chat(token: &str, model: &str, text: &str) -> String {
    let (s, body) = call(
        "POST",
        &format!("{WEBUI}/api/chat/completions"),
        Some(token),
        Some(json!({"model": model, "stream": false,
            "messages": [{"role": "user", "content": text}]})),
    );
    assert_eq!(s, 200, "chat via Open WebUI failed: {body}");
    body.pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("no answer: {body}"))
        .to_string()
}

impl Stack {
    /// The stub's record of the chat requests it got (model and offered
    /// tool names), read from inside the gateway: the stub has no host port.
    pub(crate) fn stub_requests(&self) -> Vec<Value> {
        let (ok, out) = self.bash_in(
            "gateway",
            "exec 3<>/dev/tcp/stub-llm/8000 && printf 'GET /stub/requests HTTP/1.1\\r\\nHost: stub\\r\\nConnection: close\\r\\n\\r\\n' >&3 && cat <&3",
        );
        assert!(ok, "{out}");
        let body = out.split("\r\n\r\n").nth(1).unwrap_or("");
        serde_json::from_str(body).unwrap_or_else(|_| panic!("stub requests: {out}"))
    }

    /// The names of a container's environment variables.
    pub(crate) fn env_names(&self, service: &str) -> Vec<String> {
        let out = Command::new("docker")
            .args([
                "inspect",
                "-f",
                "{{range .Config.Env}}{{println .}}{{end}}",
                &self.container(service),
            ])
            .output()
            .expect("docker inspect");
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| l.split_once('=').map(|(k, _)| k.to_string()))
            .collect()
    }

    /// specs/009 FR-005, FR-007, SC-003: from each source, every address
    /// of every destination is open exactly when the layout says so.
    pub(crate) fn assert_runtime_reachability(&self, sources: &[&str]) {
        let agents = [RT_AGENT];
        let executor = format!("executor-{RT_AGENT}");
        let install = layout::Install {
            runtimes: &agents,
            browsers: &[],
            inference_stack: false,
        };
        let mut all: Vec<String> = layout::services_with(true, &install);
        all.push(executor.clone());
        let addrs: std::collections::BTreeMap<String, Vec<String>> = all
            .iter()
            .map(|s| (s.clone(), self.addresses_of(s)))
            .collect();
        let mut wrong = vec![];
        for from in sources {
            let mut targets = vec![("1.1.1.1".to_string(), 443)];
            let mut expect = vec![("internet".to_string(), 443, false)];
            for (to, port) in layout::listens_with(&install) {
                if to == *from || !addrs.contains_key(&to) {
                    continue;
                }
                let want = if *from == executor {
                    to == "gateway" && port == 7001
                } else {
                    layout::reachable_with(from, &to, port, true, &install)
                };
                for a in &addrs[&to] {
                    targets.push((a.clone(), port));
                    expect.push((to.clone(), port, want));
                }
            }
            let got = self.probe_many(from, &targets);
            let mut seen: std::collections::BTreeMap<(String, u16), (bool, bool)> =
                Default::default();
            for ((to, port, want), ok) in expect.into_iter().zip(got) {
                let e = seen.entry((to, port)).or_insert((want, false));
                e.1 |= ok;
            }
            for ((to, port), (want, ok)) in seen {
                if want != ok {
                    wrong.push(format!("{from} -> {to}:{port}: expected {want}, got {ok}"));
                }
            }
        }
        assert!(wrong.is_empty(), "reachability: {wrong:#?}");
    }
}

/// A stack with sam's and ben's agents up and both people signed in to
/// Open WebUI: the stack, sam's chat token and ben's. Shared by the two
/// tests below, each with a stack of its own.
fn agent_setup(name: &str) -> (Stack, String, String) {
    let stack = Stack::new(name);
    stack.sesh_ok(&["init", "--stub", "--admin-email", "admin@sesh.test"]);
    // specs/016: two people, each with their own agent.
    stack.sesh_ok(&["user", "add", "sam"]);
    stack.sesh_ok(&["user", "add", "ben"]);
    let added = stack.sesh_ok(&[
        "agent",
        "add",
        RT_AGENT,
        "--connectors",
        "search,geo,docs,feeds",
        "--runtime",
        "agents-sdk",
        "--owner",
        "sam",
    ]);
    assert!(
        added.contains("agents-sdk agent after the next `sesh up`")
            && added.contains("sesh user link sam --email"),
        "{added}"
    );
    stack.sesh_ok(&[
        "agent",
        "add",
        BEN_AGENT,
        "--connectors",
        "search",
        "--runtime",
        "agents-sdk",
        "--owner",
        "ben",
    ]);
    // specs/019 FR-014: an agent recorded with an older runtime moves to
    // the current one on `sesh up`, which says so.
    let agents_toml = stack.dir.join("gateway").join("agents.toml");
    let text = std::fs::read_to_string(&agents_toml).unwrap();
    assert_eq!(
        text.matches("runtime = \"agents-sdk\"").count(),
        2,
        "{text}"
    );
    let older = text.replacen("runtime = \"agents-sdk\"", "runtime = \"older\"", 1);
    std::fs::write(&agents_toml, older).unwrap();
    let up = stack.sesh_env(&[("STUB_SCRIPT", "agent")], &["up"]);
    let up_out = String::from_utf8_lossy(&up.stdout).into_owned();
    assert!(
        up.status.success(),
        "sesh up: {up_out}{}",
        String::from_utf8_lossy(&up.stderr)
    );
    assert!(
        up_out.contains(&format!(
            "agent {RT_AGENT} is up (agents-sdk, tools: the gateway's only)"
        )),
        "US4: {up_out}"
    );
    assert!(
        up_out.contains(&format!("agent {RT_AGENT} moved to the agents-sdk runtime")),
        "specs/019 FR-014: {up_out}"
    );
    assert!(
        up_out.contains(&format!(
            "{RT_AGENT}: nobody can chat with it until sam is linked"
        )),
        "specs/016 US2: {up_out}"
    );
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "webui-links"), "warn", "{checks}");
    let env = [("STUB_SCRIPT", "agent")];
    let users = stack.chat_users(&["sam", "ben"], &env);
    (stack, users[0].clone(), users[1].clone())
}

#[test]
#[ignore = "needs Docker and the dev images; run with `make stack-test`"]
pub(crate) fn agent_stack() {
    let (stack, sam, ben) = agent_setup("agent-stack");
    let rt = layout::runtime_service(RT_AGENT);

    // US4 (FR-008, FR-009): doctor reports the runtime and the layout.
    let (ok, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "agent-runtimes"), "pass", "{checks}");
    assert_eq!(status_of(&checks, "network-layout"), "pass", "{checks}");
    assert!(ok, "doctor: {checks}");

    assert_eq!(status_of(&checks, "webui-links"), "pass", "{checks}");

    // specs/018 US2, US3: Open WebUI's own ways out are off, sesh's model
    // entries have no built-in tools, and its pages carry the policy.
    assert_eq!(status_of(&checks, "webui-features"), "pass", "{checks}");
    let page = agent().get(&format!("{WEBUI}/")).call().unwrap();
    assert_eq!(
        page.headers()
            .get("content-security-policy")
            .and_then(|v| v.to_str().ok()),
        Some(
            "img-src 'self' data: blob:; media-src 'self' data: blob:; frame-src http://127.0.0.1:7002 blob:; connect-src 'self' data: blob:; form-action 'self'; object-src 'none'"
        ),
        "US3, and specs/031 FR-001, FR-002: Open WebUI's policy"
    );
    // A setting turned back on in the admin settings fails the doctor by
    // name (FR-007), until it's restored.
    let admin_token = stack.webui_admin();
    let (s, cfg) = call(
        "GET",
        &format!("{WEBUI}/api/v1/auths/admin/config"),
        Some(&admin_token),
        None,
    );
    assert_eq!(s, 200, "{cfg}");
    let mut on = cfg.clone();
    on["ENABLE_CHANNELS"] = json!(true);
    let (s, body) = call(
        "POST",
        &format!("{WEBUI}/api/v1/auths/admin/config"),
        Some(&admin_token),
        Some(on),
    );
    assert_eq!(s, 200, "{body}");
    let (ok, after) = stack.doctor();
    assert!(!ok, "channels on passed the doctor: {after}");
    let detail = after
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "webui-features")
        .map(|c| c["detail"].to_string())
        .unwrap();
    assert!(detail.contains("ENABLE_CHANNELS is on"), "{detail}");
    let (s, body) = call(
        "POST",
        &format!("{WEBUI}/api/v1/auths/admin/config"),
        Some(&admin_token),
        Some(cfg),
    );
    assert_eq!(s, 200, "{body}");
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "webui-features"), "pass", "{checks}");

    // US1 (FR-006; specs/016 FR-005, SC-002): each person sees their own
    // agent and agent-main. The admin's list shows the entries `sesh up`
    // made as the admin (Open WebUI shows a creator its own entries); the
    // relay still refuses the admin's chats, below (SC-003).
    let admin = stack.webui_admin();
    let mut models = model_ids(&sam);
    models.sort();
    assert_eq!(models, vec!["agent-main", RT_AGENT], "US1: sam's list");
    let mut models = model_ids(&ben);
    models.sort();
    assert_eq!(models, vec!["agent-main", BEN_AGENT], "ben's list");
    assert!(model_ids(&admin).contains(&"agent-main".to_string()));
    assert!(
        webui_chat(&ben, BEN_AGENT, "[agent:search] the varden beacon?").contains("Varden"),
        "SC-001: ben chats with his own"
    );
    // specs/024 US1: with nothing configured, each agent is told who it
    // is by the gateway's block: its name, its owner, the kind of turn
    // and the time. Both are sesh, and each reaches only its owner's.
    let year = 1970
        + std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
            / 31_556_952;
    for (token, id, owner) in [(&sam, RT_AGENT, "sam"), (&ben, BEN_AGENT, "ben")] {
        let who = webui_chat(token, id, "[agent:whoami]");
        assert!(
            who.starts_with(&format!(
                "I am sesh, {owner}'s assistant. This is a live chat with {owner}. Now: "
            )) && who.contains(&format!(" {year}, ")),
            "{id}: {who}"
        );
        assert!(!who.contains(id), "the id isn't told to the model: {who}");
    }
    assert_eq!(model_name(&sam, RT_AGENT), "sesh", "the chat app's name");
    assert_eq!(model_name(&ben, BEN_AGENT), "sesh");

    // specs/018 FR-006b: tools Open WebUI offers in a request never reach
    // the runtime; it is offered the gateway's only.
    let (code, body) = relay_chat_body(
        &stack,
        BEN_AGENT,
        &stack.webui_id("ben"),
        json!({"model": BEN_AGENT, "stream": false,
            "messages": [{"role": "user", "content": "[agent:search] the varden beacon?"}],
            "tools": [{"type": "function", "function": {"name": "create_skill",
                "parameters": {"type": "object", "properties": {}}}}],
            "tool_choice": "auto"}),
    );
    assert_eq!(code, 200, "{body}");
    assert!(body.contains("Varden"), "{body}");
    assert!(
        stack
            .stub_requests()
            .iter()
            .all(|r| !r["tools"].to_string().contains("create_skill")),
        "Open WebUI's tool reached the runtime's model"
    );
    // What the relay kept from Open WebUI so far (specs/018), for the log.
    eprintln!(
        "relay dropped from runtime replies: {}",
        stack.sql(
            "SELECT coalesce(string_agg((args_summary->>'kind') || ' x' || (args_summary->>'count'), ', '), 'nothing') FROM audit WHERE outcome = 'dropped'"
        )
    );

    // specs/016 US1 (FR-003, SC-001, SC-003): another person, or the
    // admin, naming sam's agent is refused before the runtime; audited.
    // A runtime's requests are the ones offering the gateway's tools.
    let runtime_requests = || {
        stack
            .stub_requests()
            .iter()
            .filter(|r| {
                r["tools"]
                    .as_array()
                    .is_some_and(|t| t.iter().any(|x| x.as_str().unwrap_or("").contains("sesh")))
            })
            .count()
    };
    let stub_before = runtime_requests();
    let (s, _) = call(
        "POST",
        &format!("{WEBUI}/api/chat/completions"),
        Some(&ben),
        Some(json!({"model": RT_AGENT, "stream": false,
            "messages": [{"role": "user", "content": "[agent:feeds] sam's feeds?"}]})),
    );
    assert_ne!(s, 200, "ben chatted with sam's agent through Open WebUI");
    for (who, sub) in [
        ("ben", stack.webui_id("ben")),
        ("the admin", "the-admins-account".to_string()),
    ] {
        let (code, body) = relay_chat(&stack, RT_AGENT, &sub, "[agent:feeds] sam's feeds?");
        assert_eq!(code, 403, "{who}: {body}");
        assert!(body.contains("belongs to someone else"), "{who}: {body}");
    }
    assert_eq!(
        runtime_requests(),
        stub_before,
        "SC-001: a refused chat reached the runtime"
    );
    assert_eq!(
        stack.audit_count(&format!(
            "agent = '{RT_AGENT}' AND connector = 'chat' AND outcome = 'refused' AND reason = 'not the owner (ben)'"
        )),
        1,
        "FR-003: ben's refusal is audited"
    );
    assert_eq!(
        stack.audit_count("connector = 'chat' AND audit::text LIKE '%feeds?%'"),
        0,
        "no chat content in the audit log"
    );
    let (code, _) = relay_chat(&stack, RT_AGENT, &stack.webui_id("sam"), "hello there");
    assert_eq!(code, 200, "sam's own chat, straight to the relay");

    // US1 (SC-001): weather and search answers come from the gateway.
    let before = stack.audit_count(&format!("agent = '{RT_AGENT}'"));
    let a = webui_chat(
        &sam,
        RT_AGENT,
        "[agent:weather] what's the weather tomorrow?",
    );
    assert!(a.starts_with("Forecast: ") && a.len() > 20, "US1: {a}");
    assert_eq!(
        stack.audit_count(&format!(
            "agent = '{RT_AGENT}' AND connector = 'geo' AND method = 'forecast' AND outcome = 'allowed'"
        )),
        1,
        "US1: one geo.forecast call"
    );
    // specs/030: the runtime knows its chat model's context limit (the
    // stub's here), and a message that can't fit it is answered plainly,
    // without a model call.
    let env_file =
        std::fs::read_to_string(stack.dir.join("agents").join(format!("{RT_AGENT}.env"))).unwrap();
    assert!(
        env_file.contains("SESH_CONTEXT_LIMIT=8192\n"),
        "specs/030 FR-001"
    );
    let model_calls = stack.stub_requests().len();
    let a = webui_chat(&sam, RT_AGENT, &"far too long ".repeat(3000));
    assert!(
        a.contains("too long for the model this agent runs on"),
        "specs/030 FR-006: {a}"
    );
    assert_eq!(
        stack.stub_requests().len(),
        model_calls,
        "no model call was made"
    );
    let a = webui_chat(&sam, RT_AGENT, "[agent:search] the varden beacon?");
    assert!(a.contains("Varden beacon"), "US1: {a}");
    assert_eq!(
        stack.audit_count(&format!(
            "agent = '{RT_AGENT}' AND connector = 'search' AND method = 'web'"
        )),
        1
    );
    // Streaming (US1 scenario 4).
    let mut r = agent()
        .post(&format!("{WEBUI}/api/chat/completions"))
        .header("Authorization", &format!("Bearer {sam}"))
        .send_json(json!({"model": RT_AGENT, "stream": true,
            "messages": [{"role": "user", "content": "[agent:weather] stream it"}]}))
        .unwrap();
    let text = r.body_mut().read_to_string().unwrap();
    assert!(
        text.matches("data:").count() >= 2 && text.contains("Forecast: "),
        "US1: a streamed answer: {text}"
    );

    // US3 (FR-002, SC-002): the model is offered the gateway's tools only.
    // Other clients (the doctor's tool-calling check) also use the stub,
    // so the runtime's requests are the ones offering the gateway's tools;
    // no request at all may offer a runtime built-in.
    let offered: Vec<Vec<String>> = stack
        .stub_requests()
        .iter()
        .filter_map(|r| r["tools"].as_array())
        .map(|t| t.iter().map(|x| x.as_str().unwrap().to_string()).collect())
        .collect();
    let builtins = [
        "terminal",
        "read_file",
        "write_file",
        "web_search",
        "web_extract",
        "execute_code",
        "browser_cdp",
        "memory",
        "skill_view",
        "delegate_task",
        "tool_search",
        "tool_call",
        "image_generate",
        "vision_analyze",
        "todo_list",
    ];
    for tools in &offered {
        assert!(
            !tools.iter().any(|t| builtins.contains(&t.as_str())),
            "SC-002: a built-in was offered: {tools:?}"
        );
    }
    let runtime: Vec<&Vec<String>> = offered
        .iter()
        .filter(|t| t.iter().any(|x| x.contains("sesh")))
        .collect();
    assert!(
        !runtime.is_empty(),
        "the runtime offered the gateway's tools: {offered:?}"
    );
    // The gateway's own tool list, as the agent's token sees it.
    let mut gw = Mcp::connect(&stack.token(RT_AGENT)).expect("the agent's token connects");
    let (_, listed) = gw.post(json!({"jsonrpc": "2.0", "id": 99, "method": "tools/list"}));
    let mut want: Vec<String> = listed.expect("tools/list")["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| format!("tool_sesh_{}", t["name"].as_str().unwrap()))
        .collect();
    want.sort();
    assert!(want.len() >= 2, "{want:?}");
    for tools in &runtime {
        let mut got = (*tools).clone();
        got.sort();
        assert_eq!(got, want, "SC-002: exactly the gateway's tools");
    }

    // US3 (scenario 2): a built-in tool call is refused; nothing runs.
    let before_terminal = stack.audit_count(&format!("agent = '{RT_AGENT}'"));
    let a = webui_chat(&sam, RT_AGENT, "[agent:terminal] run id");
    // The runtime tells the model the tool doesn't exist (specs/019
    // FR-008), and nothing else happens.
    // The stub says this only for a result naming the unavailable tool
    // (specs/034 FR-021: it never pastes the result).
    assert_eq!(a, "Terminal: I have no terminal.", "US3: {a}");
    assert_eq!(
        stack.audit_count(&format!("agent = '{RT_AGENT}'")),
        before_terminal,
        "US3: the refused call reached nothing"
    );
    assert!(before_terminal > before);

    // US2 (SC-004): sam's feeds, and a gated change (specs/036: adding
    // a feed, which waits for sam).
    stack.sesh_ok(&[
        "feed",
        "add",
        "sam",
        &format!("{FAKE_FEEDS}/harbour.xml"),
        "--name",
        "harbour",
    ]);
    assert!(
        retry(|| webui_chat(&sam, RT_AGENT, "[agent:feeds] what's new?").contains("Marrow Quay")),
        "US2: the feed item"
    );
    let notes = stack.notifications().len();
    let a = webui_chat(&sam, RT_AGENT, "[agent:follow] follow the ferry notices");
    assert!(a.contains("asked for your approval"), "US2: {a}");
    assert_eq!(
        stack.notifications().len(),
        notes + 1,
        "SC-004: one approval request"
    );
    assert!(
        !stack.sesh_ok(&["feed", "list", "sam"]).contains("ferry"),
        "SC-004: nothing added before approval"
    );
    // specs/015 US4 (T014, SC-008): asked during a streamed chat, the
    // request comes as a card in the owner's reply; approving on the card
    // adds the feed, and the phone's page then shows it decided. The
    // streamed chat asks for the same call, so it is the same request
    // (`approvals::lookup`): nobody is asked twice.
    let out = relay_stream(
        &stack,
        RT_AGENT,
        &stack.webui_id("sam"),
        "[agent:follow] follow the ferry notices",
    );
    assert_eq!(
        stack.notifications().len(),
        notes + 1,
        "the same call again is the same request"
    );
    let card = out
        .split("\"embeds\":[\"")
        .chain(out.split("\"embeds\": [\""))
        .skip(1)
        .find_map(|s| s.split('"').next().filter(|u| u.contains("/card/")))
        .unwrap_or_else(|| panic!("no card in the reply: {out}"))
        .to_string();
    let (path, secret) = card.split_once('#').unwrap();
    let path = format!(
        "http://127.0.0.1:7002/card/{}",
        path.split("/card/").nth(1).unwrap()
    );
    // specs/031 FR-003: only this install's Open WebUI may frame the
    // card.
    let policy = |url: &str| {
        let r = agent().get(url).call().unwrap();
        let h = |n: &str| {
            r.headers()
                .get(n)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_string()
        };
        (h("content-security-policy"), h("x-frame-options"))
    };
    let (csp, xfo) = policy(&path);
    assert!(
        csp.ends_with("frame-ancestors http://127.0.0.1:3000 http://localhost:3000"),
        "the card's policy: {csp}"
    );
    assert_eq!(xfo, "", "the card's policy is the one rule");
    let (s, _) = call(
        "POST",
        &format!("{path}/state"),
        None,
        Some(json!({"secret": "wrong"})),
    );
    assert_eq!(s, 403, "the card without its secret shows nothing");
    let (s, v) = call(
        "POST",
        &path,
        None,
        Some(json!({"secret": secret, "decision": "approve"})),
    );
    assert_eq!((s, v["state"].as_str()), (200, Some("done")), "{v}");
    let listed = stack.sesh_ok(&["feed", "list", "sam"]);
    assert_eq!(
        listed.lines().filter(|l| l.contains("ferry.xml")).count(),
        1,
        "added once, on the card's approval: {listed}"
    );
    let (_, st) = call(
        "POST",
        &format!("{path}/state"),
        None,
        Some(json!({"secret": secret})),
    );
    assert_eq!(st["state"], "done", "the outcome in place");
    let (page, page_secret) = stack.newest_link();
    assert_eq!(
        decide(&page, &page_secret, "deny"),
        409,
        "SC-008: the first decision wins"
    );

    // US3 (scenario 3, SC-003): the runtime reaches the gateway's agent
    // listener and the router, nothing else; nothing else reaches the
    // agent listener; the executor still reaches only :7001.
    let mut want: Vec<String> = layout::networks_of_with(
        &rt,
        true,
        &layout::Install {
            runtimes: &[RT_AGENT, BEN_AGENT],
            browsers: &[],
            inference_stack: false,
        },
    )
    .iter()
    .map(|n| format!("sesh_{n}"))
    .collect();
    want.sort();
    let mut got: Vec<String> = stack
        .networks_of(&rt)
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    got.sort();
    assert_eq!(got, want, "FR-005: the runtime's networks");
    let executor = format!("executor-{RT_AGENT}");
    stack.assert_runtime_reachability(&[&rt, "open-webui", "litellm", "miniflux", &executor]);

    // US3 (scenario 4): the runtime holds its own token and keys only.
    let names = stack.env_names(&rt);
    let secretish: Vec<&String> = names
        .iter()
        .filter(|n| {
            n.contains("KEY")
                || n.contains("TOKEN")
                || n.contains("PASSWORD")
                || n.contains("SECRET")
        })
        .collect();
    let mut s: Vec<&str> = secretish.iter().map(|n| n.as_str()).collect();
    s.sort();
    assert_eq!(
        s,
        vec!["SESH_API_KEY", "SESH_GATEWAY_TOKEN", "SESH_ROUTER_KEY"],
        "{names:?}"
    );

    // specs/019 FR-005 (US2 scenario 3): after chats, and after a restart,
    // no credential is anywhere in what the runtime stores; and it did
    // store something, so the search means something.
    let scan = r#"for v in "$SESH_GATEWAY_TOKEN" "$SESH_ROUTER_KEY" "$SESH_API_KEY"; do [ ${#v} -ge 8 ] || echo unset; grep -rqaF -- "$v" /data /tmp && echo found; done; ls -R /data | head -5"#;
    for when in ["after chats", "after a restart"] {
        if when == "after a restart" {
            stack.compose(&[], &[], &["restart", &rt]);
            let up = stack.compose(&[], &[], &["up", "-d", "--wait", &rt]);
            assert!(
                up.status.success(),
                "{}",
                String::from_utf8_lossy(&up.stderr)
            );
            assert!(
                webui_chat(&sam, RT_AGENT, "[agent:weather] after a restart?")
                    .starts_with("Forecast: "),
                "the runtime answers after a restart"
            );
        }
        let (ok, out) = stack.bash_in(&rt, scan);
        assert!(ok, "{out}");
        assert!(
            !out.contains("found") && !out.contains("unset"),
            "{when}: {out}"
        );
        assert!(
            out.contains("sesh-runtime"),
            "{when}: the runtime stores its records: {out}"
        );
        let (_, checks) = stack.doctor();
        assert_eq!(
            status_of(&checks, "agent-runtimes"),
            "pass",
            "{when}: {checks}"
        );
    }
}

/// What changes an agent after it is running: rotated keys, a new
/// display name, an unlinked owner, removal. Split from `agent_stack`,
/// which it used to end: each restarts the stack, and together they took
/// as long as everything before them.
#[test]
#[ignore = "needs Docker and the dev images; run with `make stack-test`"]
pub(crate) fn agent_lifecycle_stack() {
    let (stack, sam, ben) = agent_setup("agent-lifecycle-stack");
    let env = [("STUB_SCRIPT", "agent")];
    let rt = layout::runtime_service(RT_AGENT);
    // Each agent has answered once, so each has rows in the audit log.
    assert!(webui_chat(&sam, RT_AGENT, "[agent:weather] to start").starts_with("Forecast: "));
    assert!(webui_chat(&ben, BEN_AGENT, "[agent:search] to start").starts_with("Found: "));
    // specs/014 SC-003: the runtime's keys and the chat's header secret
    // rotate; after each, the runtime answers in Open WebUI with a call.
    stack.rotate_each(
        &[("STUB_SCRIPT", "agent")],
        &[
            "AGENT_SAM_AGENT_ROUTER_KEY",
            "AGENT_SAM_AGENT_API_KEY",
            "WEBUI_JWT_SECRET",
        ],
        |name| {
            let a = webui_chat(&sam, RT_AGENT, "[agent:weather] after a rotation");
            assert!(
                a.starts_with("Forecast: "),
                "the runtime after rotating {name}: {a}"
            );
        },
    );

    // specs/016 (US3, edge cases): unlinked, sam can't see or reach the
    // agent; the doctor names the fix.
    // specs/024 US4: the operator names ben's agent and says where ben
    // lives. After `sesh up` the model and the chat app have the new
    // name; the agent's id, key, token and audit history are untouched.
    let (ben_key, ben_token) = (
        stack.secret("AGENT_BEN_AGENT_API_KEY"),
        stack.token(BEN_AGENT),
    );
    let ben_rows = stack.audit_count(&format!("agent = '{BEN_AGENT}'"));
    assert!(ben_rows > 0);
    let set = stack.sesh_ok(&[
        "agent",
        "set",
        BEN_AGENT,
        "--display-name",
        "max",
        "--persona",
        "Dry humour, short answers.",
    ]);
    assert!(
        set.contains("shown as max") && !set.contains("Dry humour"),
        "{set}"
    );
    stack.sesh_ok(&["user", "set", "ben", "--home", "Bergen"]);
    let refused = stack.sesh(&["agent", "set", BEN_AGENT, "--display-name", &"m".repeat(40)]);
    assert!(!refused.status.success(), "an over-long name was accepted");
    let up = stack.sesh_env(&env, &["up"]);
    assert!(
        up.status.success(),
        "{}",
        String::from_utf8_lossy(&up.stderr)
    );
    let who = webui_chat(&ben, BEN_AGENT, "[agent:whoami]");
    assert!(
        who.starts_with("I am max, ben's assistant. This is a live chat with ben. Now: ")
            && who.ends_with(" Home: Bergen."),
        "{who}"
    );
    assert_eq!(model_name(&ben, BEN_AGENT), "max");
    assert_eq!(model_name(&sam, RT_AGENT), "sesh", "sam's is unchanged");
    assert!(
        stack
            .sesh_ok(&["agent", "list"])
            .contains(&format!("{BEN_AGENT}  ben  "))
    );
    assert_eq!(stack.secret("AGENT_BEN_AGENT_API_KEY"), ben_key);
    assert_eq!(stack.token(BEN_AGENT), ben_token);
    assert!(Mcp::connect(&ben_token).is_ok(), "its token still works");
    assert!(
        stack.audit_count(&format!("agent = '{BEN_AGENT}'")) >= ben_rows,
        "its earlier rows are still under its id"
    );
    assert_eq!(
        stack.audit_count("agent = 'max'"),
        0,
        "nothing is recorded under a display name"
    );
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "webui-links"), "pass", "{checks}");

    stack.sesh_ok(&["user", "unlink", "sam"]);
    let up = stack.sesh_env(&env, &["up"]);
    assert!(
        up.status.success(),
        "{}",
        String::from_utf8_lossy(&up.stderr)
    );
    assert!(
        !model_ids(&sam).contains(&RT_AGENT.to_string()),
        "hidden once unlinked"
    );
    let (s, _) = call(
        "POST",
        &format!("{WEBUI}/api/chat/completions"),
        Some(&sam),
        Some(json!({"model": RT_AGENT, "stream": false,
            "messages": [{"role": "user", "content": "[agent:weather] still there?"}]})),
    );
    assert_ne!(s, 200, "an unlinked owner's chat went through");
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "webui-links"), "warn", "{checks}");

    // US4 (FR-008, SC-005): removing the agent removes all of it.
    let token = stack.token(RT_AGENT);
    stack.sesh_ok(&["agent", "remove", RT_AGENT]);
    let out = stack.sesh_ok(&["up"]);
    assert!(
        out.contains(&format!("removed {RT_AGENT}'s router key")),
        "{out}"
    );
    assert!(stack.container(&rt).is_empty(), "the runtime is gone");
    for n in layout::agent_nets(RT_AGENT) {
        assert!(!stack.network_exists(&n.name), "{} is gone", n.name);
    }
    assert!(!model_ids(&stack.webui_admin()).contains(&RT_AGENT.to_string()));
    assert!(Mcp::connect(&token).is_err(), "its token no longer works");
    let (ok, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "network-layout"), "pass", "{checks}");
    assert!(ok, "doctor after removal: {checks}");
}
