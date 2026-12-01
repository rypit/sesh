use super::*;

// ---- Feature 022: schedules (specs/022-schedules/tasks.md, slice 1) ----

/// A message's text and the addresses embedded under it.
type Message = (String, Vec<String>);

/// The id and messages of `token`'s chat with this title, oldest first.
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
        "search,geo,schedule,testgate",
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
        a.contains("approval_pending"),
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
        "Each time, the agent is asked",
        "[agent:brief] Tell me today's first three sailings.",
        "every day at 07:00",
        "Run by",
        "Where results go",
        "May notify me during quiet hours",
    ] {
        assert!(
            text.contains(want),
            "the approval page shows {want:?}: {text}"
        );
    }
    assert!(html.contains("data-choice=\"where\"") && html.contains("data-choice=\"loud\""));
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
            .contains("[agent:brief]")
    );
    let (chat, msgs) = chat_messages(sam, RT_AGENT).expect("sam's main chat");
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
        chat_messages(ben, RT_AGENT).is_none(),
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
    let (_, msgs) = chat_messages(sam, RT_AGENT).unwrap();
    let (result, embeds) = msgs.last().unwrap().clone();
    assert!(
        result.starts_with("**Ferry sailings** · scheduled\n\nBrief: "),
        "{result}"
    );
    // A gated call that waits takes the place of the script's result,
    // so the reply says what was asked for; the audit shows the reads.
    assert!(
        result.contains("testgate.act needs the person's approval"),
        "{result}"
    );
    // US4: the gated call the run made is a card on the result.
    assert_eq!(embeds.len(), 1, "one card: {embeds:?}");
    assert!(embeds[0].contains("/card/"), "{embeds:?}");
    // FR-024: the notification says who and where, never what.
    let all = stack.notifications();
    assert_eq!(
        all.len(),
        notes + 2,
        "the run's approval request, and its result"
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
        chat_messages(sam, RT_AGENT)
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
    assert!(a.contains("approval_pending"), "{a}");
    stack.approve_newest();
    let quiet = schedule_id(&stack, "sam", "Harbour watch");
    let (notes, count) = (
        stack.notifications().len(),
        chat_messages(sam, RT_AGENT).unwrap().1.len(),
    );
    let ran = stack.sesh_ok(&["schedule", "run", "sam", &quiet]);
    assert!(ran.contains("nothing to report"), "{ran}");
    assert_eq!(chat_messages(sam, RT_AGENT).unwrap().1.len(), count);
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
        chat_messages(sam, RT_AGENT)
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

    stack.sesh_ok(&["down"]);
}
