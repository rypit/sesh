use super::*;

// ---- Feature 023: long tasks (specs/023-long-tasks/tasks.md) ----

/// A main chat's title: the agent's display name, `sesh` unless the
/// operator set one (specs/024 FR-003).
const MAIN_CHAT: &str = "sesh";

/// The texts of `token`'s main chat with `agent`, oldest first, each
/// with the addresses embedded under it.
fn main_chat(token: &str, agent: &str) -> Vec<(String, Vec<String>)> {
    let mut all = vec![];
    for path in ["/api/v1/chats/", "/api/v1/chats/pinned"] {
        let (s, list) = call("GET", &format!("{WEBUI}{path}"), Some(token), None);
        assert_eq!(s, 200, "{list}");
        all.extend(list.as_array().cloned().unwrap_or_default());
    }
    let Some(id) = all
        .iter()
        .find(|c| c["title"] == agent)
        .and_then(|c| c["id"].as_str())
    else {
        return vec![];
    };
    let (s, chat) = call(
        "GET",
        &format!("{WEBUI}/api/v1/chats/{id}"),
        Some(token),
        None,
    );
    assert_eq!(s, 200, "{chat}");
    let history = &chat["chat"]["history"];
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
    out
}

/// The ids of `owner`'s tasks whose `sesh task list --all` line has `state`.
fn tasks_in(stack: &Stack, owner: &str, state: &str) -> Vec<String> {
    stack
        .sesh_ok(&["task", "list", owner, "--all"])
        .lines()
        .filter(|l| l.contains(state))
        .filter_map(|l| l.split_whitespace().next().map(String::from))
        .collect()
}

/// How many results titled `title` with this status line are in the chat.
fn results(token: &str, title: &str, status: &str) -> usize {
    let head = format!("**{title}** · background task · {status}");
    main_chat(token, MAIN_CHAT)
        .iter()
        .filter(|(m, _)| m.starts_with(&head))
        .count()
}

#[test]
#[ignore = "needs Docker and the dev images"]
pub(crate) fn task_stack() {
    let stack = Stack::new("task-stack");
    stack.sesh_ok(&["init", "--stub", "--admin-email", "admin@sesh.test"]);
    stack.sesh_ok(&["user", "add", "sam"]);
    stack.sesh_ok(&["user", "add", "ben"]);
    for (agent, connectors, owner) in [
        (RT_AGENT, "search,geo,task,testgate,browser", "sam"),
        (BEN_AGENT, "search,task", "ben"),
    ] {
        stack.sesh_ok(&[
            "agent",
            "add",
            agent,
            "--connectors",
            connectors,
            "--runtime",
            "agents-sdk",
            "--owner",
            owner,
        ]);
    }
    let env = [("STUB_SCRIPT", "agent")];
    let up = stack.sesh_env(&env, &["up"]);
    assert!(
        up.status.success(),
        "sesh up: {}{}",
        String::from_utf8_lossy(&up.stdout),
        String::from_utf8_lossy(&up.stderr)
    );
    let users = stack.chat_users(&["sam", "ben"], &env);
    let (sam, _ben) = (&users[0], &users[1]);
    assert_eq!(
        stack.sql("SELECT max(version) FROM schema_version"),
        sesh_core::SCHEMA_VERSION.to_string()
    );

    // US1: sam hands over an errand. Nothing asks; the reply carries the
    // gateway's schedules card, which says a task started, and no text of
    // the gateway's (specs/034 FR-019).
    let notes = stack.notifications().len();
    let a = super::agent::relay_stream(
        &stack,
        RT_AGENT,
        &stack.webui_id("sam"),
        "[agent:task] compare the crossings",
    );
    let cards = super::memory::embeds_in(&a, "/schedules-card/");
    assert_eq!(cards.len(), 1, "the gateway shows it: {a}");
    let said: String = a
        .lines()
        .filter_map(|l| l.strip_prefix("data: "))
        .filter_map(|d| serde_json::from_str::<Value>(d).ok())
        .filter_map(|v| {
            v["choices"][0]["delta"]["content"]
                .as_str()
                .map(String::from)
        })
        .collect();
    assert_eq!(said, "I'll carry on with that in the background.", "{a}");
    assert_eq!(stack.notifications().len(), notes, "nobody was asked");
    // The operator's list: ids, states and times, and no content unasked.
    let listed = stack.sesh_ok(&["task", "list", "sam"]);
    assert!(listed.contains(RT_AGENT), "{listed}");
    assert!(
        !listed.contains("Crossings") && !listed.contains("Compare"),
        "{listed}"
    );
    let full = stack.sesh_ok(&["task", "list", "sam", "--full"]);
    assert!(
        full.contains("Crossings") && full.contains("Compare the three crossings."),
        "{full}"
    );

    // It is worked in three pieces with nobody in the chat, and its
    // result is posted under the gateway's status line.
    wait_until(240, "the task's result in the chat", || {
        results(sam, "Crossings", "Finished, nothing was changed") == 1
    });
    let msgs = main_chat(sam, MAIN_CHAT);
    let (result, embeds) = msgs.last().unwrap().clone();
    assert!(
        result.contains("\n\nTask: ") && result.contains("Hollin"),
        "the last piece's reply: {result}"
    );
    assert_eq!(
        stack.sql("SELECT pieces || ' ' || state FROM long_tasks WHERE title = 'Crossings'"),
        "3 done"
    );
    assert_eq!(
        stack.sql("SELECT count(*) FROM long_tasks WHERE result IS NOT NULL"),
        "0",
        "a result is kept only until it is posted"
    );
    // FR-023: the notification says who and where, never what.
    wait_until(15, "the notification", || {
        stack.notifications().len() == notes + 1
    });
    let said = stack.notifications().last().unwrap().to_string();
    assert!(
        said.contains("Your agent finished a task") && said.contains(RT_AGENT),
        "{said}"
    );
    for leak in ["Crossings", "Hollin", "Compare", "ferry"] {
        assert!(!said.contains(leak), "content in a notification: {said}");
    }
    // Each piece was audited before and after, and its calls name the task.
    assert_eq!(
        stack.sql(
            "SELECT count(*) FROM audit WHERE connector = 'task' AND method = 'piece' AND outcome = 'allowed'"
        ),
        "3"
    );
    assert_ne!(
        stack.sql(
            "SELECT count(*) FROM audit WHERE connector = 'search' AND args_summary::text LIKE '%\"task\"%'"
        ),
        "0"
    );
    // The steps are kept for sam, and nothing of them is in the audit log.
    assert_ne!(
        stack.sql(
            "SELECT count(*) FROM task_steps WHERE connector = 'search' AND summary ILIKE '%Varden%'"
        ),
        "0"
    );
    let leaks = stack.sql(
        "SELECT count(*) FROM audit WHERE args_summary::text ILIKE '%crossing%' OR reason ILIKE '%crossing%' \
         OR args_summary::text ILIKE '%Varden%' OR reason ILIKE '%Hollin%'",
    );
    assert_eq!(leaks, "0");

    // US4, specs/034: Activity, on sam's schedules card under the
    // result, which shows the task first and its steps to sam only.
    let frame = embeds
        .iter()
        .find(|e| e.contains("/schedules-card/"))
        .unwrap_or_else(|| panic!("no card under the result: {embeds:?}"));
    let (path, grant_secret) = frame.split_once('#').unwrap();
    let (mine, focus) = path.split_once('?').expect("a focus");
    let task = focus.strip_prefix("t=").expect("the task first");
    let (s, v) = call(
        "POST",
        &format!("{mine}/state"),
        None,
        Some(json!({"secret": grant_secret, "task": task})),
    );
    let shown = v["html"].as_str().unwrap_or("").to_string();
    assert_eq!(s, 200, "{v}");
    for want in [
        "<h1><bdi dir=auto>Crossings</bdi></h1>",
        "<summary>Activity</summary>",
        "<bdi dir=auto>search.web</bdi>: <bdi dir=auto>ok</bdi>",
        "Finished",
    ] {
        assert!(shown.contains(want), "the card shows {want:?}: {shown}");
    }

    // SC-008: none of it is ben's.
    assert!(
        stack
            .sesh_ok(&["task", "list", "ben", "--all"])
            .contains("ben has no tasks")
    );
    let (s, body) = relay_chat(
        &stack,
        BEN_AGENT,
        &stack.webui_id("ben"),
        "[agent:tasks] mine?",
    );
    assert_eq!(s, 200, "{body}");
    assert!(!body.contains("Crossings"), "{body}");
    let (_, body) = relay_chat(
        &stack,
        RT_AGENT,
        &stack.webui_id("sam"),
        "[agent:tasks] mine?",
    );
    assert!(
        body.contains("Crossings"),
        "sam's own agent sees it: {body}"
    );

    // US2: a task whose change needs sam. It waits, with a card in the
    // chat; sam approves an errand's change long after the reply ended.
    let a = webui_chat(sam, RT_AGENT, "[agent:task-gated-start] book it");
    assert_eq!(
        a, "I'll carry on with that in the background.",
        "no text of the gateway's"
    );
    wait_until(120, "the task waits for sam", || {
        !tasks_in(&stack, "sam", "waiting (approval)").is_empty()
    });
    let card = main_chat(sam, MAIN_CHAT)
        .iter()
        .rev()
        .find(|(m, _)| m.contains("This task is waiting for your approval"))
        .and_then(|(_, e)| e.iter().find(|x| x.contains("/card/")).cloned())
        .expect("the request is a card in the chat");
    // A restart while it waits loses nothing (FR-017).
    stack.compose(&[], &[], &["restart", "gateway"]);
    wait_until(60, "the gateway is back", || {
        stack.sesh(&["task", "list", "sam"]).status.success()
    });
    assert_eq!(tasks_in(&stack, "sam", "waiting (approval)").len(), 1);
    // Each run of a change writes one attempt row before it acts.
    let ran = "SELECT count(*) FROM audit WHERE connector = 'testgate' AND outcome = 'attempted'";
    let rows = || {
        stack.sql(
            "SELECT outcome || ' / ' || coalesce(reason, '') FROM audit WHERE connector = 'testgate' ORDER BY id",
        )
    };
    assert_eq!(stack.sql(ran), "0", "nothing was changed before the yes");
    // The card was issued before the restart; the request's own page
    // (from the notification) decides all the same.
    let _ = card;
    stack.approve_newest();
    wait_until(180, "the task finishes after the yes", || {
        results(sam, "Booking", "Confirmed") == 1
    });
    let msgs = main_chat(sam, MAIN_CHAT);
    let done = &msgs.last().unwrap().0;
    assert!(
        done.contains("Changes made: testgate.act (confirmed)"),
        "{done}"
    );
    assert_eq!(
        stack.sql(ran),
        "1",
        "SC-002: the approved change, once: {}",
        rows()
    );

    // US5: the operator cancels a task in progress; the chat says who.
    webui_chat(sam, RT_AGENT, "[agent:task-gated-start] book another");
    wait_until(120, "the second booking waits", || {
        !tasks_in(&stack, "sam", "waiting (approval)").is_empty()
    });
    let id = tasks_in(&stack, "sam", "waiting (approval)").remove(0);
    assert!(
        stack
            .sesh_ok(&["task", "cancel", "sam", &id])
            .contains("cancelled")
    );
    assert!(
        !stack.sesh(&["task", "cancel", "ben", &id]).status.success(),
        "not ben's to cancel"
    );
    wait_until(90, "the chat says the operator cancelled it", || {
        results(sam, "Booking", "Stopped: the operator cancelled it") == 1
    });
    assert_eq!(
        stack.sql(ran),
        "1",
        "the withdrawn request never ran: {}",
        rows()
    );

    // specs/033 US1: in a chat turn, a login nobody stored gets the
    // gateway's card in the reply. The agent is told of a card and
    // never its address; without the card's secret it shows nothing.
    let sam_id = stack.webui_id("sam");
    let asked = super::agent::relay_stream(&stack, RT_AGENT, &sam_id, "[agent:login] my bank");
    let cards = super::memory::embeds_in(&asked, "/credential-card/");
    assert_eq!(cards.len(), 1, "one card: {asked}");
    let (card, card_secret) = cards[0].split_once('#').unwrap();
    let (s, v) = call(
        "POST",
        &format!("{card}/state"),
        None,
        Some(json!({"secret": card_secret})),
    );
    assert_eq!(s, 200, "{v}");
    let words = v["html"].as_str().unwrap_or_default();
    assert!(
        words.contains("Add your login for <bdi>fake-bank.test</bdi>?")
            && !words.contains("value="),
        "{words}"
    );
    let (s, _) = call(
        "POST",
        card,
        None,
        Some(json!({"secret": "wrong", "username": "x", "password": "y", "totp": ""})),
    );
    assert_eq!(s, 403, "a card without its secret stores nothing");
    assert_eq!(
        stack.sql("SELECT count(*) FROM audit WHERE reason LIKE '%credential-card%'"),
        "0",
        "no card's address is in the audit log"
    );

    // FR-016: a task that needs a site login nobody stored. It waits; a
    // card in the chat shows the gateway's own one-time form (specs/033);
    // once the login is saved the task carries on, and the agent never
    // sees it.
    let notes = stack.notifications().len();
    webui_chat(sam, RT_AGENT, "[agent:task-login-start] my bank page");
    wait_until(180, "the task waits for a login", || {
        !tasks_in(&stack, "sam", "waiting (login)").is_empty()
    });
    let waiting = tasks_in(&stack, "sam", "waiting (login)").remove(0);
    assert!(
        stack.sites_seen().is_empty(),
        "nothing was typed into the site"
    );
    let msgs = main_chat(sam, MAIN_CHAT);
    let (said, embeds) = msgs
        .iter()
        .rev()
        .find(|(m, _)| m.contains("needs a login for fake-bank.test"))
        .expect("the chat says a login is needed")
        .clone();
    assert!(said.starts_with("**sesh** · Statement"), "{said}");
    let frame = embeds
        .iter()
        .find(|e| e.contains("/task-login/"))
        .unwrap_or_else(|| panic!("no login card: {embeds:?}"));
    wait_until(15, "the notification that sam is needed", || {
        stack.notifications()[notes..]
            .iter()
            .any(|n| n["title"] == "Your agent needs you")
    });
    assert!(
        !stack.notifications()[notes..]
            .iter()
            .any(|n| n.to_string().contains("fake-bank")),
        "no site name in a notification"
    );
    // The card, as its script does it: sam's grant and the task give the
    // form, which is shown and saved in the card itself.
    let (path, grant_secret) = frame.split_once('#').unwrap();
    let mut parts = path.rsplit('/');
    let (task_id, grant) = (parts.next().unwrap(), parts.next().unwrap());
    assert_eq!(task_id, waiting);
    let (s, v) = call(
        "POST",
        &format!("http://127.0.0.1:7002/schedules-card/{grant}/act"),
        None,
        Some(json!({"secret": grant_secret, "task": task_id, "action": "login_card"})),
    );
    assert_eq!(s, 200, "{v}");
    let form = format!("http://127.0.0.1:7002{}", v["card"].as_str().unwrap());
    let form_secret = v["secret"].as_str().unwrap().to_string();
    let (s, shown) = call(
        "POST",
        &format!("{form}/state"),
        None,
        Some(json!({"secret": form_secret, "task": true})),
    );
    assert_eq!(s, 200, "{shown}");
    let words = shown["html"].as_str().unwrap_or_default();
    assert!(
        words.contains("a task is waiting")
            && words.contains("fake-bank.test")
            && !words.contains("Statement"),
        "{words}"
    );
    // Sam types the login in the card.
    let (s, b) = call(
        "POST",
        &form,
        None,
        Some(json!({"secret": form_secret, "task": true,
            "username": "ana@example.org", "password": "hunter2-x", "totp": ""})),
    );
    assert_eq!(s, 200, "{b}");
    assert!(!b.to_string().contains("hunter2-x"), "{b}");
    // Stored: the task carries on. A first login to a site still asks.
    wait_until(180, "the login asks sam, the first time", || {
        !tasks_in(&stack, "sam", "waiting (approval)").is_empty()
    });
    stack.approve_newest();
    wait_until(240, "the task finishes after the login", || {
        results(sam, "Statement", "Submitted") == 1
    });
    let msgs = main_chat(sam, MAIN_CHAT);
    let done = &msgs.last().unwrap().0;
    assert!(
        done.contains("browser.login (submitted)") && done.contains("Your account"),
        "{done}"
    );
    let seen = stack.sites_seen();
    assert_eq!(seen.len(), 1, "one login at the site: {seen:?}");
    assert_eq!(seen[0]["password_matched"], true, "{seen:?}");
    // The password is in no chat message, step or audit row.
    assert!(
        !format!("{msgs:?}").contains("hunter2-x"),
        "the chat never holds it"
    );
    assert_eq!(
        stack.sql(
            "SELECT (SELECT count(*) FROM task_steps WHERE summary LIKE '%hunter2%') + \
             (SELECT count(*) FROM audit WHERE args_summary::text LIKE '%hunter2%' OR reason LIKE '%hunter2%')"
        ),
        "0"
    );

    // specs/033 US5: asked what logins it has, the agent's reply carries
    // the gateway's card. It lists the site sam saved a login for, by
    // name alone, and sam can forget it there.
    let shown = super::agent::relay_stream(
        &stack,
        RT_AGENT,
        &sam_id,
        "[agent:show-logins] which logins?",
    );
    let lists = super::memory::embeds_in(&shown, "/logins-card/");
    assert_eq!(lists.len(), 1, "one card: {shown}");
    assert!(
        !shown.contains("fake-bank"),
        "the reply names no site: {shown}"
    );
    let (list, list_secret) = lists[0].split_once('#').unwrap();
    let (s, v) = call(
        "POST",
        &format!("{list}/state"),
        None,
        Some(json!({"secret": list_secret})),
    );
    assert_eq!(s, 200, "{v}");
    let words = v["html"].as_str().unwrap_or_default();
    assert!(
        words.contains("<bdi>fake-bank.test</bdi>") && !words.contains("hunter2"),
        "{words}"
    );
    let (s, v) = call(
        "POST",
        &format!("{list}/act"),
        None,
        Some(json!({"secret": list_secret, "action": "forget", "site": "fake-bank.test"})),
    );
    assert_eq!(s, 200, "{v}");
    assert!(
        !v["html"]
            .as_str()
            .unwrap_or_default()
            .contains("fake-bank.test"),
        "{v}"
    );
    assert_eq!(stack.sql("SELECT count(*) FROM site_logins"), "0");
    assert_eq!(
        stack.sql("SELECT count(*) FROM audit WHERE reason LIKE 'credential.forgotten browser/%'"),
        "1"
    );

    // The doctor finds nothing stuck.
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "tasks"), "pass", "{checks}");

    stack.sesh_ok(&["down"]);
}
