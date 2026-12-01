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
        (RT_AGENT, "search,geo,task,testgate", "sam"),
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
    // gateway's own line that a task started.
    let notes = stack.notifications().len();
    let a = webui_chat(sam, RT_AGENT, "[agent:task] compare the crossings");
    assert!(a.contains("Task: "), "{a}");
    assert!(
        a.contains("sesh: started in the background: Crossings."),
        "the gateway says so: {a}"
    );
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
        full.contains("Crossings") && full.contains("[agent:task-work]"),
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

    // US4: Activity, on sam's own page, opened from the frame under the
    // result. It shows the task and its steps to sam only.
    let frame = embeds
        .iter()
        .find(|e| e.contains("/frame/"))
        .unwrap_or_else(|| panic!("no frame under the result: {embeds:?}"));
    let (path, grant_secret) = frame.split_once('#').unwrap();
    let mine = format!(
        "http://127.0.0.1:7002/schedules/{}",
        path.split("/frame/").nth(1).unwrap()
    );
    let (s, v) = call(
        "POST",
        &format!("{mine}/state"),
        None,
        Some(json!({"secret": grant_secret})),
    );
    let shown = v["html"].as_str().unwrap_or("").to_string();
    assert_eq!(s, 200, "{v}");
    for want in [
        "<h2>Activity</h2>",
        "Crossings",
        "search.web: ok",
        "Finished",
    ] {
        assert!(shown.contains(want), "Activity shows {want:?}: {shown}");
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
    assert!(
        a.contains("sesh: started in the background: Booking."),
        "{a}"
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

    // The doctor finds nothing stuck.
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "tasks"), "pass", "{checks}");

    stack.sesh_ok(&["down"]);
}
