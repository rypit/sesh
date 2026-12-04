use super::*;

// ---- Feature 022: schedules (specs/022-schedules/tasks.md) ----

/// A message's text and the addresses embedded under it.
type Message = (String, Vec<String>);

/// The id and messages of `token`'s chat with this title, oldest first.
/// A main chat's title: the agent's display name, `sesh` unless the
/// operator set one (specs/024 FR-003).
const MAIN_CHAT: &str = "sesh";

fn chat_messages(token: &str, title: &str) -> Option<(String, Vec<Message>)> {
    // Open WebUI lists pinned chats apart from the rest.
    let mut all = vec![];
    for path in ["/api/v1/chats/", "/api/v1/chats/pinned"] {
        let (s, list) = call("GET", &format!("{WEBUI}{path}"), Some(token), None);
        assert_eq!(s, 200, "{list}");
        all.extend(list.as_array().cloned().unwrap_or_default());
    }
    let id = all.iter().find(|c| c["title"] == title)?["id"]
        .as_str()?
        .to_string();
    let (s, chat) = call(
        "GET",
        &format!("{WEBUI}/api/v1/chats/{id}"),
        Some(token),
        None,
    );
    assert_eq!(s, 200, "{chat}");
    let history = &chat["chat"]["history"];
    // From the newest message back to the first.
    let mut out = vec![];
    let mut at = history["currentId"].as_str().map(str::to_string);
    while let Some(m) = at {
        let msg = &history["messages"][&m];
        if msg.is_null() {
            break;
        }
        let embeds = msg["embeds"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|e| e.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        out.push((msg["content"].as_str().unwrap_or("").to_string(), embeds));
        at = msg["parentId"].as_str().map(str::to_string);
    }
    out.reverse();
    Some((id, out))
}

/// The id of `owner`'s schedule with this name, from `sesh schedule list`.
fn schedule_id(stack: &Stack, owner: &str, name: &str) -> String {
    let out = stack.sesh_ok(&["schedule", "list", owner]);
    out.lines()
        .find(|l| l.contains(name))
        .and_then(|l| l.split_whitespace().next())
        .unwrap_or_else(|| panic!("no schedule named {name}: {out}"))
        .to_string()
}

/// Changes what the stub's fake pier page says.
fn set_pier(stack: &Stack, notice: &str) {
    let (ok, out) = stack.bash_in(
        "gateway",
        &format!(
            "exec 3<>/dev/tcp/stub-llm/8000 && printf 'POST /pier HTTP/1.1\\r\\nHost: fake-news.test:8000\\r\\nContent-Length: {}\\r\\nConnection: close\\r\\n\\r\\n{notice}' >&3 && cat <&3",
            notice.len()
        ),
    );
    assert!(ok && out.contains("Changed."), "{out}");
}

/// The doctor's row for check `id`.
fn check_row(checks: &Value, id: &str) -> String {
    checks
        .as_array()
        .and_then(|a| a.iter().find(|c| c["id"] == id))
        .map(|c| c.to_string())
        .unwrap_or_default()
}

#[test]
#[ignore = "needs Docker and the dev images"]
pub(crate) fn schedule_stack() {
    let stack = Stack::new("schedule-stack");
    stack.sesh_ok(&["init", "--stub", "--admin-email", "admin@sesh.test"]);
    stack.sesh_ok(&["user", "add", "sam"]);
    stack.sesh_ok(&["user", "add", "ben"]);
    stack.sesh_ok(&[
        "agent",
        "add",
        RT_AGENT,
        "--connectors",
        "search,geo,schedule,testgate,browser",
        "--runtime",
        "agents-sdk",
        "--owner",
        "sam",
    ]);
    stack.sesh_ok(&[
        "agent",
        "add",
        BEN_AGENT,
        "--connectors",
        "search,schedule",
        "--runtime",
        "agents-sdk",
        "--owner",
        "ben",
    ]);
    let env = [("STUB_SCRIPT", "agent")];
    let up = stack.sesh_env(&env, &["up"]);
    assert!(
        up.status.success(),
        "sesh up: {}{}",
        String::from_utf8_lossy(&up.stdout),
        String::from_utf8_lossy(&up.stderr)
    );
    // Not linked yet: a proposal is refused before anyone is asked.
    let users = stack.chat_users(&["sam", "ben"], &env);
    let (sam, ben) = (&users[0], &users[1]);

    // T008: linking made `sesh up` have Open WebUI issue each person's
    // chat key; it is in secrets.env and nowhere in the output.
    let key = stack.secret("WEBUI_CHAT_KEY_SAM");
    assert!(key.starts_with("sk-"), "a chat key was issued for sam");
    assert_ne!(key, stack.secret("WEBUI_CHAT_KEY_BEN"));
    // A later `sesh up` leaves a working key alone.
    let again = stack.sesh_env(&env, &["up"]);
    let again_out = String::from_utf8_lossy(&again.stdout).into_owned();
    assert!(again.status.success(), "{again_out}");
    assert!(
        !again_out.contains("issued an Open WebUI chat key"),
        "{again_out}"
    );
    assert!(!again_out.contains(&key), "no key in the output");
    assert_eq!(stack.secret("WEBUI_CHAT_KEY_SAM"), key);
    // T007: API keys are on, and limited to the chat routes.
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "webui-features"), "pass", "{checks}");
    let (s, _) = call(
        "GET",
        &format!("{WEBUI}/api/v1/chats/pinned"),
        Some(&key),
        None,
    );
    assert_eq!(s, 200, "the key works on the chat routes");
    for path in [
        "/api/v1/users/user/settings",
        "/api/models",
        "/api/v1/auths/",
    ] {
        let (s, _) = call("GET", &format!("{WEBUI}{path}"), Some(&key), None);
        assert_eq!(s, 403, "the key reaches nothing else: {path}");
    }

    // US1: sam asks for a schedule; the gateway asks sam, in its own
    // words, with the two choices only sam makes.
    let notes = stack.notifications().len();
    let a = webui_chat(sam, RT_AGENT, "[agent:schedule] every morning please");
    assert!(
        a.contains("asked for your approval"),
        "the proposal waits for sam: {a}"
    );
    assert_eq!(stack.notifications().len(), notes + 1, "one request");
    assert!(
        stack
            .sesh_ok(&["schedule", "list", "sam"])
            .contains("sam has no schedules"),
        "nothing exists before the yes"
    );
    let (page, secret) = stack.newest_link();
    let html = agent()
        .get(&page)
        .call()
        .unwrap()
        .body_mut()
        .read_to_string()
        .unwrap();
    // The page as a person reads it: its text, tags removed.
    let text = page_text(&page);
    for want in [
        "Each time, the agent will be asked",
        "Tell me today's first three sailings.",
        "every day at 07:00",
        "Run by",
        "Post results in",
        "It may notify me during quiet hours",
    ] {
        assert!(
            text.contains(want),
            "the approval page shows {want:?}: {text}"
        );
    }
    // The choices' controls, named by their place (specs/035).
    assert!(html.contains("type=radio name=c0") && html.contains("type=checkbox name=c1"));
    assert!(
        !html.contains("Always allow"),
        "no standing rule for a schedule"
    );
    // An answer to a choice the request doesn't offer is refused.
    let (s, _) = call(
        "POST",
        &page,
        None,
        Some(
            json!({"secret": secret, "decision": "approve", "choices": {"where": "chat:someone-elses"}}),
        ),
    );
    assert_eq!(s, 400);
    let (s, v) = call(
        "POST",
        &page,
        None,
        Some(
            json!({"secret": secret, "decision": "approve", "choices": {"where": "main", "loud": false}}),
        ),
    );
    assert_eq!((s, v["state"].as_str()), (200, Some("done")), "{v}");

    // The schedule exists, and the gateway's opening message is in sam's
    // main chat with the agent: a new, pinned chat in sam's account only.
    let id = schedule_id(&stack, "sam", "Ferry sailings");
    let listed = stack.sesh_ok(&["schedule", "list", "sam"]);
    assert!(
        listed.contains("every day at 07:00") && listed.contains("active"),
        "{listed}"
    );
    assert!(
        !listed.contains("sailings."),
        "no request text without --full: {listed}"
    );
    assert!(
        stack
            .sesh_ok(&["schedule", "list", "sam", "--full"])
            .contains("Tell me today's first three sailings.")
    );
    let (chat, msgs) = chat_messages(sam, MAIN_CHAT).expect("sam's main chat");
    assert!(
        msgs.last()
            .unwrap()
            .0
            .contains("This schedule is approved."),
        "{msgs:?}"
    );
    let (s, pinned) = call(
        "GET",
        &format!("{WEBUI}/api/v1/chats/pinned"),
        Some(sam),
        None,
    );
    assert!(
        s == 200 && pinned.to_string().contains(&chat),
        "the main chat is pinned"
    );
    assert!(
        chat_messages(ben, MAIN_CHAT).is_none(),
        "nothing in ben's account"
    );
    let (s, _) = call(
        "GET",
        &format!("{WEBUI}/api/v1/chats/{chat}"),
        Some(&stack.webui_admin()),
        None,
    );
    assert_eq!(s, 401, "the Open WebUI admin can't read it");

    // The operator runs it now (quickstart step 3): a run of the agent,
    // three connectors, one gated call; the result is posted to the chat.
    let notes = stack.notifications().len();
    let ran = stack.sesh_ok(&["schedule", "run", "sam", &id]);
    assert!(ran.contains("done, posted to the chat"), "{ran}");
    let (_, msgs) = chat_messages(sam, MAIN_CHAT).unwrap();
    let (result, embeds) = msgs.last().unwrap().clone();
    assert!(
        result.starts_with("**Ferry sailings** · scheduled\n\nBrief: "),
        "{result}"
    );
    // A gated call that waits takes the place of the script's result,
    // so the reply says approval was asked for; the audit shows the reads.
    assert!(result.contains("asked for your approval"), "{result}");
    // US4: the gated call the run made is a card on the result; then
    // the schedules card, showing this schedule first (specs/034).
    assert_eq!(embeds.len(), 2, "two cards: {embeds:?}");
    assert!(embeds[0].contains("/card/"), "{embeds:?}");
    assert!(
        embeds[1].contains("/schedules-card/") && embeds[1].contains(&format!("?s={id}#")),
        "{embeds:?}"
    );
    // FR-017: the card moved to the result; no two messages in a row
    // carry this schedule's card.
    let mark = format!("?s={id}#");
    let has = |m: &(String, Vec<String>)| m.1.iter().any(|e| e.contains(&mark));
    assert!(
        msgs.windows(2).all(|w| !(has(&w[0]) && has(&w[1]))),
        "{msgs:?}"
    );
    // FR-024: the notification says who and where, never what.
    let all = stack.notifications();
    let titles: Vec<&str> = all.iter().filter_map(|n| n["title"].as_str()).collect();
    assert_eq!(
        all.len(),
        notes + 2,
        "the run's approval request, and its result: {titles:?}"
    );
    let posted = all
        .iter()
        .find(|n| n["title"] == "Your agent posted a result")
        .unwrap_or_else(|| panic!("{all:?}"));
    let said = posted.to_string();
    assert!(
        said.contains(RT_AGENT) && said.contains(&format!("/c/{chat}")),
        "{said}"
    );
    for leak in ["Ferry", "sailing", "Brief", "varden"] {
        assert!(!said.contains(leak), "content in a notification: {said}");
    }

    // The card decides, as sam; the gateway then tells the chat.
    let (path, card_secret) = embeds[0].split_once('#').unwrap();
    let card = format!(
        "http://127.0.0.1:7002/card/{}",
        path.split("/card/").nth(1).unwrap()
    );
    let (s, v) = call(
        "POST",
        &card,
        None,
        Some(json!({"secret": card_secret, "decision": "approve"})),
    );
    assert_eq!((s, v["state"].as_str()), (200, Some("done")), "{v}");
    wait_until(90, "the outcome reaches the chat", || {
        chat_messages(sam, MAIN_CHAT)
            .unwrap()
            .1
            .iter()
            .any(|(m, _)| m.contains("You approved testgate.act."))
    });

    // US1: sam replies in that chat, and the agent answers with the
    // result in view (through the relay, as Open WebUI sends it).
    let (s, body) = relay_chat_body(
        &stack,
        RT_AGENT,
        &stack.webui_id("sam"),
        json!({"model": RT_AGENT, "stream": false, "messages": [
            {"role": "user", "content": "check the ferry for me"},
            {"role": "assistant", "content": result},
            {"role": "user", "content": "[agent:search] and the last one back?"}]}),
    );
    assert_eq!(s, 200, "{body}");
    assert!(body.contains("Found: "), "{body}");

    // FR-020: a run with nothing to report posts nothing, rings nobody.
    let a = webui_chat(sam, RT_AGENT, "[agent:schedule-quiet] watch the harbour");
    assert!(a.contains("asked for your approval"), "{a}");
    stack.approve_newest();
    let quiet = schedule_id(&stack, "sam", "Harbour watch");
    let (notes, count) = (
        stack.notifications().len(),
        chat_messages(sam, MAIN_CHAT).unwrap().1.len(),
    );
    let ran = stack.sesh_ok(&["schedule", "run", "sam", &quiet]);
    assert!(ran.contains("nothing to report"), "{ran}");
    assert_eq!(chat_messages(sam, MAIN_CHAT).unwrap().1.len(), count);
    assert_eq!(stack.notifications().len(), notes);

    // US3 and SC-008: one person's schedules are nobody else's.
    assert!(
        stack
            .sesh_ok(&["schedule", "list", "ben"])
            .contains("ben has no schedules")
    );
    let (s, body) = relay_chat(
        &stack,
        BEN_AGENT,
        &stack.webui_id("ben"),
        "[agent:schedules] mine?",
    );
    assert_eq!(s, 200, "{body}");
    assert!(
        !body.contains("Ferry") && !body.contains("Harbour"),
        "{body}"
    );
    let other = stack.sesh(&["schedule", "cancel", "ben", &id]);
    assert!(!other.status.success(), "ben has no such schedule");
    // Sam's own agent lists them.
    let (_, body) = relay_chat(
        &stack,
        RT_AGENT,
        &stack.webui_id("sam"),
        "[agent:schedules] mine?",
    );
    assert!(
        body.contains("Ferry sailings") && body.contains("Harbour watch"),
        "{body}"
    );
    // specs/034 US2: asked to show them, the reply carries the card and
    // names none of them.
    let shown = super::agent::relay_stream(
        &stack,
        RT_AGENT,
        &stack.webui_id("sam"),
        "[agent:show-schedules] what have you got scheduled?",
    );
    let cards = super::memory::embeds_in(&shown, "/schedules-card/");
    assert_eq!(cards.len(), 1, "one card: {shown}");
    // The reply's text, joined from its streamed pieces.
    let said: String = shown
        .lines()
        .filter_map(|l| l.strip_prefix("data: "))
        .filter_map(|d| serde_json::from_str::<Value>(d).ok())
        .filter_map(|v| {
            v["choices"][0]["delta"]["content"]
                .as_str()
                .map(String::from)
        })
        .collect();
    // specs/034 FR-019: the card alone, no text of the gateway's, and
    // the agent's own short reply (FR-021).
    assert_eq!(said, "There you are.", "{shown}");
    // specs/035 FR-001, SC-002: the agent is now given the schedules'
    // names, states and next runs with the card, and its reply still
    // names none of them nor pastes the summary.
    assert!(
        !shown.contains("Ferry")
            && !shown.contains("Harbour")
            && !shown.contains("Untrusted data")
            && !shown.contains("next_run"),
        "{shown}"
    );
    assert!(
        stack.audit_count(&format!(
            "agent = '{RT_AGENT}' AND connector = 'schedule' AND method = 'show' AND outcome = 'allowed'"
        )) >= 1,
        "the show is a read the audit log keeps"
    );
    assert_eq!(
        stack.audit_count(
            "connector = 'schedule' AND method = 'show' AND audit::text LIKE '%Ferry%'"
        ),
        0,
        "no schedule's name in the audit log"
    );
    let (card, card_secret) = cards[0].split_once('#').unwrap();
    assert!(!card.contains('?'), "no focus: {card}");
    let (s, v) = call(
        "POST",
        &format!("{card}/state"),
        None,
        Some(json!({"secret": card_secret})),
    );
    assert_eq!(s, 200, "{v}");
    let all = v["html"].as_str().unwrap_or_default();
    assert!(
        all.contains("<h1>Your schedules and tasks</h1>")
            && all.contains("Ferry sailings")
            && all.contains("Harbour watch"),
        "{all}"
    );

    // US3, specs/034: the gateway's own posts carry the schedules card,
    // showing that schedule first. The grant's secret is in the card's
    // fragment only, and no post has an address in its text.
    let (_, msgs) = chat_messages(sam, MAIN_CHAT).unwrap();
    let frame = msgs
        .iter()
        .flat_map(|m| m.1.iter())
        .find(|e| e.contains("/schedules-card/"))
        .unwrap_or_else(|| panic!("no card on the gateway's posts: {msgs:?}"))
        .clone();
    assert!(
        msgs.iter().all(|m| !m.0.contains("/schedules/")
            && !m.0.contains("/schedules-card/")
            && !m.0.contains("/frame/")),
        "{msgs:?}"
    );
    let (path, grant_secret) = frame.split_once('#').unwrap();
    let (path, focus) = path.split_once('?').expect("a focus");
    assert!(focus.starts_with("s="), "{frame}");
    let grant = path.split("/schedules-card/").nth(1).unwrap();
    // The card is a page only this install's Open WebUI may frame, and
    // the address older messages hold serves it too.
    for shell in [
        format!("http://127.0.0.1:7002/schedules-card/{grant}"),
        format!("http://127.0.0.1:7002/frame/{grant}"),
    ] {
        let mut r = agent().get(&shell).call().unwrap();
        let csp = r
            .headers()
            .get("content-security-policy")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_string();
        assert!(
            csp.ends_with("frame-ancestors http://127.0.0.1:3000 http://localhost:3000"),
            "{shell}: {csp}"
        );
        let page = r.body_mut().read_to_string().unwrap();
        assert!(
            page.contains("<title>Schedules and tasks</title>") && !page.contains("Ferry"),
            "{page}"
        );
    }
    let mine = format!("http://127.0.0.1:7002/schedules-card/{grant}");
    let person = |route: &str, mut body: Value| {
        body["secret"] = json!(grant_secret);
        call("POST", &format!("{mine}/{route}"), None, Some(body))
    };
    let (s, v) = person("state", json!({}));
    let shown = v["html"].as_str().unwrap_or("").to_string();
    assert_eq!(s, 200, "{v}");
    assert!(
        shown.contains("Ferry sailings") && shown.contains("Harbour watch"),
        "{shown}"
    );
    let (s, v) = call(
        "POST",
        &format!("{mine}/state"),
        None,
        Some(json!({"secret": "0".repeat(64)})),
    );
    assert_eq!(s, 403, "the card's address alone opens nothing");
    assert!(
        v["message"]
            .as_str()
            .unwrap_or_default()
            .starts_with("This card expired."),
        "{v}"
    );
    // Sam pauses and resumes one; the operator sees who did it.
    let (s, v) = person("act", json!({"schedule": quiet, "action": "pause"}));
    assert_eq!(s, 200, "{v}");
    assert!(
        stack
            .sesh_ok(&["schedule", "list", "sam"])
            .contains("paused (person)")
    );
    let (s, v) = person("act", json!({"schedule": quiet, "action": "resume"}));
    assert_eq!(s, 200, "{v}");
    let (s, _) = person("act", json!({"schedule": quiet, "action": "run"}));
    assert_eq!(s, 400, "the card offers only the person's actions");

    // FR-007a: in a schedule's last week the gateway offers, once, to
    // extend it; only sam (or the operator) can.
    let notes = stack.notifications().len();
    stack.sql(&format!(
        "UPDATE schedules SET ends_at = extract(epoch from now())::bigint + 3 * 86400 WHERE id = '{quiet}'"
    ));
    wait_until(60, "the offer to extend", || {
        chat_messages(sam, MAIN_CHAT)
            .unwrap()
            .1
            .iter()
            .any(|(m, _)| m.contains("choose Extend"))
    });
    wait_until(15, "the offer's notification", || {
        stack.notifications()[notes..]
            .iter()
            .any(|n| n["title"] == "A schedule is about to end")
    });
    let (s, v) = person("act", json!({"schedule": quiet, "action": "extend"}));
    assert_eq!((s, v["message"].as_str()), (200, Some("Extended.")), "{v}");
    assert_eq!(
        stack.sql(&format!(
            "SELECT ends_at - extract(epoch from now())::bigint > 7 * 86400 FROM schedules WHERE id = '{quiet}'"
        )),
        "t"
    );

    // US2: a schedule that watches a page. The gateway reads the page
    // itself; an unchanged page starts no run and posts nothing.
    let a = webui_chat(sam, RT_AGENT, "[agent:schedule-watch] watch the pier");
    assert!(a.contains("asked for your approval"), "{a}");
    let (page, _) = stack.newest_link();
    let text = page_text(&page);
    assert!(
        text.contains("Watches this page") && text.contains("http://fake-news.test:8000/pier"),
        "{text}"
    );
    stack.approve_newest();
    let watch = schedule_id(&stack, "sam", "Pier notice");
    let check_now = || {
        stack.sql(&format!(
            "UPDATE schedules SET next_run_at = extract(epoch from now())::bigint WHERE id = '{watch}'"
        ));
    };
    let tasks_of = |kind: &str| {
        stack
            .sql(&format!(
                "SELECT count(*) FROM tasks WHERE schedule = '{watch}' AND kind = '{kind}' AND status = 'done'"
            ))
            .parse::<u32>()
            .unwrap()
    };
    let (notes, count) = (
        stack.notifications().len(),
        chat_messages(sam, MAIN_CHAT).unwrap().1.len(),
    );
    for seen in 1..=2 {
        check_now();
        wait_until(120, "a check of the page", || tasks_of("check") == seen);
    }
    let first = stack.sql(&format!(
        "SELECT page_digest FROM schedules WHERE id = '{watch}'"
    ));
    assert_eq!(first.len(), 64, "only a digest of the page is kept");
    assert_eq!(tasks_of("run"), 0, "an unchanged page starts no run");
    assert_eq!(chat_messages(sam, MAIN_CHAT).unwrap().1.len(), count);
    assert_eq!(stack.notifications().len(), notes);
    // The page changes: one run, and its result is in the chat.
    set_pier(&stack, "Closed for repairs until Friday.");
    check_now();
    wait_until(120, "the run a changed page starts", || {
        chat_messages(sam, MAIN_CHAT)
            .unwrap()
            .1
            .last()
            .unwrap()
            .0
            .starts_with("**Pier notice** · scheduled\n\nFound: ")
    });
    assert_eq!((tasks_of("check"), tasks_of("run")), (2, 1));
    let second = stack.sql(&format!(
        "SELECT page_digest FROM schedules WHERE id = '{watch}'"
    ));
    assert!(second.len() == 64 && second != first);
    check_now();
    wait_until(120, "a check after the change", || tasks_of("check") == 3);
    assert_eq!(tasks_of("run"), 1, "the same page again starts no run");

    // US5: sam's own quiet hours, set on sam's page. Inside them a run
    // still posts, and nothing rings: not its result, not its request.
    let (s, _) = person(
        "settings",
        json!({"quiet_from": "22:00", "quiet_to": "", "daily_max": 10, "results_on": true}),
    );
    assert_eq!(s, 400, "quiet hours have both ends or neither");
    let hour = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        / 3600;
    let at = |h: u64| format!("{:02}:00", h % 24);
    let quiet_hours = json!({"quiet_from": at(hour + 21), "quiet_to": at(hour + 3), "daily_max": 10, "results_on": true});
    let (s, v) = person("settings", quiet_hours);
    assert_eq!(s, 200, "{v}");
    let results = || {
        stack
            .notifications()
            .iter()
            .filter(|n| n["title"] == "Your agent posted a result")
            .count()
    };
    let (notes, count, rang) = (
        stack.notifications().len(),
        chat_messages(sam, MAIN_CHAT).unwrap().1.len(),
        results(),
    );
    let ran = stack.sesh_ok(&["schedule", "run", "sam", &id]);
    assert!(ran.contains("posted to the chat"), "{ran}");
    assert_eq!(chat_messages(sam, MAIN_CHAT).unwrap().1.len(), count + 1);
    assert_eq!(
        stack.notifications().len(),
        notes,
        "nothing rings in quiet hours"
    );
    // A schedule sam lets through rings all the same.
    let (s, v) = person("act", json!({"schedule": id, "action": "loud_on"}));
    assert_eq!(s, 200, "{v}");
    let ran = stack.sesh_ok(&["schedule", "run", "sam", &id]);
    assert!(ran.contains("posted to the chat"), "{ran}");
    wait_until(15, "the loud schedule's notification", || {
        results() == rang + 1
    });
    // When quiet hours end, one notification says something waits, and
    // not what.
    let (s, v) = person(
        "settings",
        json!({"quiet_from": "", "quiet_to": "", "daily_max": 10, "results_on": true}),
    );
    assert_eq!(s, 200, "{v}");
    wait_until(90, "the notification after quiet hours", || {
        stack
            .notifications()
            .iter()
            .any(|n| n["title"] == "While your notifications were quiet")
    });
    let after: Vec<Value> = stack
        .notifications()
        .into_iter()
        .filter(|n| n["title"] == "While your notifications were quiet")
        .collect();
    assert_eq!(after.len(), 1, "one notification for all of it: {after:?}");
    let said = after[0].to_string();
    assert!(said.contains("ask for your approval"), "{said}");
    for leak in ["Ferry", "sailing", "Brief", "testgate"] {
        assert!(!said.contains(leak), "content in a notification: {said}");
    }

    // The operator pauses, resumes and cancels; a cancelled one never
    // runs again, and the chat says who did it.
    assert!(
        stack
            .sesh_ok(&["schedule", "pause", "sam", &id])
            .contains("paused")
    );
    assert!(
        stack
            .sesh_ok(&["schedule", "list", "sam"])
            .contains("paused (operator)")
    );
    assert!(
        stack
            .sesh_ok(&["schedule", "resume", "sam", &id])
            .contains("resumed")
    );
    assert!(
        stack
            .sesh_ok(&["schedule", "cancel", "sam", &id])
            .contains("cancelled")
    );
    let gone = stack.sesh(&["schedule", "run", "sam", &id]);
    assert!(!gone.status.success(), "a cancelled schedule doesn't run");
    assert!(
        chat_messages(sam, MAIN_CHAT)
            .unwrap()
            .1
            .last()
            .unwrap()
            .0
            .contains("cancelled by the operator")
    );

    // FR-011, FR-032: each run was recorded before and after, by ids
    // only; no request or result text is in the audit log, and the
    // posted result is no longer held by the gateway.
    let runs = stack.sql(
        "SELECT outcome FROM audit WHERE connector = 'schedule' AND method = 'run' AND agent <> 'operator' ORDER BY id",
    );
    assert!(
        runs.contains("attempted") && runs.contains("allowed"),
        "{runs}"
    );
    let leaks = stack.sql(
        "SELECT count(*) FROM audit WHERE args_summary::text ILIKE '%sailing%' OR reason ILIKE '%sailing%' OR reason ILIKE '%Brief:%'",
    );
    assert_eq!(leaks.trim(), "0");
    let held =
        stack.sql("SELECT count(*) FROM tasks WHERE result IS NOT NULL AND posted_at IS NOT NULL");
    assert_eq!(held.trim(), "0");
    let tasks = stack.sql("SELECT status FROM tasks ORDER BY due_at");
    assert!(
        tasks.contains("done") && tasks.contains("nothing"),
        "{tasks}"
    );
    // While the run was in progress, the agent's own calls named it.
    let named = stack.sql(
        "SELECT count(*) FROM audit WHERE connector = 'testgate' AND args_summary::text LIKE '%\"schedule\"%'",
    );
    assert_ne!(named.trim(), "0", "the run's calls name the schedule");
    // The run read with two more connectors before its gated call.
    let reads = stack.sql(
        "SELECT count(DISTINCT connector) FROM audit WHERE connector IN ('search', 'geo') AND args_summary::text LIKE '%\"schedule\"%'",
    );
    assert_eq!(reads.trim(), "2", "search and geo, during the run");
    // A schedule's name is the person's own words: never in the log.
    let names = stack.sql(
        "SELECT count(*) FROM audit WHERE args_summary::text ILIKE '%Ferry%' OR args_summary::text ILIKE '%Harbour%' OR reason ILIKE '%Ferry%'",
    );
    assert_eq!(names.trim(), "0");

    // The doctor: nothing is stuck (it notes that no time zone is set),
    // and each person's chat key is accepted. A key replaced behind
    // sesh's back is reported, and `sesh up` has a new one issued.
    let (_, checks) = stack.doctor();
    let row = check_row(&checks, "schedules");
    assert!(
        row.contains("no time zone is set") && !row.contains("paused") && !row.contains("waited"),
        "{row}"
    );
    assert_eq!(status_of(&checks, "webui-chat-keys"), "pass", "{checks}");
    let (s, _) = call(
        "POST",
        &format!(
            "{WEBUI}/api/v1/users/{}/api_key/rotate",
            stack.webui_id("sam")
        ),
        Some(&stack.webui_admin()),
        None,
    );
    assert_eq!(s, 200, "the key is replaced in Open WebUI");
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "webui-chat-keys"), "fail", "{checks}");
    assert!(
        check_row(&checks, "webui-chat-keys").contains("sam"),
        "{checks}"
    );
    let up = stack.sesh_env(&env, &["up"]);
    let up_out = String::from_utf8_lossy(&up.stdout).into_owned();
    assert!(up.status.success(), "{up_out}");
    assert!(up_out.contains("issued an Open WebUI chat key"), "{up_out}");
    assert_ne!(stack.secret("WEBUI_CHAT_KEY_SAM"), key);
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "webui-chat-keys"), "pass", "{checks}");
    // The schedules are where they were, and run with the new key.
    let ran = stack.sesh_ok(&["schedule", "run", "sam", &quiet]);
    assert!(ran.contains("nothing to report"), "{ran}");

    // specs/024 US1 scenario 2: a scheduled run is told who it is, and
    // that nobody is in the chat, by the gateway's block.
    let a = webui_chat(sam, RT_AGENT, "[agent:schedule-whoami] say who you are");
    assert!(a.contains("asked for your approval"), "{a}");
    stack.approve_newest();
    let roll = schedule_id(&stack, "sam", "Roll call");
    let ran = stack.sesh_ok(&["schedule", "run", "sam", &roll]);
    assert!(ran.contains("done, posted to the chat"), "{ran}");
    let (_, msgs) = chat_messages(sam, MAIN_CHAT).unwrap();
    let (said, _) = msgs.last().unwrap().clone();
    assert!(
        said.starts_with(
            "**Roll call** · scheduled\n\nI am sesh, sam's assistant. This is a scheduled run. Nobody is in the chat. Now: "
        ),
        "{said}"
    );

    stack.sesh_ok(&["down"]);
}
