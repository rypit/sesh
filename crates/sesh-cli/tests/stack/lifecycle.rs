//! What an operator does to a household, on stub stacks with one
//! person's things in them, in three groups, each its own start:
//!
//! - `lifecycle_stack`: changes to a running install. `sesh up` setting
//!   up and changing a model, an owner unlinked and an agent removed,
//!   and `sesh down`.
//! - `secret_store_stack`: a login kept in the secret store across the
//!   rotations of the secrets that reach the store and the approval
//!   channel, and the store rebuilt.
//! - `restore_stack`: a backup, a wipe and a restore that brings all of
//!   a person's things back (a second start).

use super::*;

const SAM: &AgentName = &AgentName("sam-agent");
const BEN: &AgentName = &AgentName("ben-agent");
const ENV: [(&str, &str); 1] = [("STUB_SCRIPT", "agent")];
/// The fake bank's own password.
const PASSWORD: &str = "hunter2-x";
/// Stores sam's login for the fake bank through its card, as sam would.
fn store_login(s: &Stack, password: &str) {
    let out = s.sesh_ok(&["browser", "add_login", "sam", "--site", "fake-bank.test"]);
    let link = out
        .lines()
        .find(|l| l.contains("/p/core/login/"))
        .unwrap_or_else(|| panic!("no card address: {out}"))
        .trim();
    let (st, v) = Card::from_link(link).act(
        "save",
        json!({"username": "ana@example.org", "password": password}),
    );
    assert_eq!(st, 200, "storing the login: {v}");
}

/// Whether sam's agent's browser logs in to the fake bank with the stored
/// login: the secret store's round trip.
fn logs_in(s: &Stack) -> String {
    s.in_run(SAM, |m| {
        m.tool("browser_open", json!({"url": format!("{BANK_SITE}/login")}));
        m.tool("browser_login", json!({"site": "fake-bank.test"}))
    })
}

/// A stub-mode household with sam's agent (with a browser) and, if
/// `ben`, ben's: `sesh init`, the users and agents, and the first `sesh
/// up`, whose output it returns with `init`'s.
fn setup(s: &Stack, ben: bool) -> Vec<String> {
    let mut printed = vec![s.init(&["--stub", "--admin-email", "admin@sesh.test"])];
    s.user("sam");
    s.agent(
        SAM,
        "sam",
        "news,docs,memory,browser,schedule,files,testgate",
        true,
    );
    if ben {
        s.user("ben");
        s.agent(BEN, "ben", "web", true);
        // ben's agent is granted scripts: removing it takes its executor
        // too (L-OPS-039).
        s.grant_scripts(BEN);
    }
    printed.push(s.up(&ENV));
    printed
}

/// sam's rule for the fake bank and a login stored through its card,
/// which logs in (sam says yes to the first login's ask).
fn a_login(s: &Stack) {
    // Opening the bank would ask first in each new chat (specs/055).
    s.sesh_ok(&[
        "rules",
        "allow",
        "sam",
        "--action",
        "browser.open",
        "--site",
        "fake-bank.test",
    ]);
    s.sesh_ok(&[
        "rules",
        "allow",
        "sam",
        "--action",
        "browser.login",
        "--site",
        "fake-bank.test",
    ]);
    store_login(s, PASSWORD);
    let before = s.notifications("sam").len();
    if !logs_in(s).contains("\"ok\":true") {
        let (st, v) = s.newest_ask("sam", before).act("yes", json!({}));
        assert_eq!(st, 200, "{v}");
    }
    assert!(
        logs_in(s).contains("\"ok\":true"),
        "L-SEC-001: the stored login works"
    );
}

#[test]
#[ignore = "needs Docker and the dev images; run with `make stack-test`"]
pub(crate) fn lifecycle_stack() {
    let s = Stack::new("lifecycle-stack");
    s.step(
        "setup",
        "a stub-mode household: sam's agent with a browser, ben's agent",
    );
    // A kept stack (`SESH_STACK_DIR`) was set up before.
    let fresh = !s.dir.join("sesh.toml").exists();
    let mut printed = setup(&s, true);
    let first = printed.last().cloned().unwrap_or_default();

    s.step(
        "L-OPS-038",
        "`sesh up` sets up the secret store and says so, reports each runtime up with the gateway's tools only, and warns of an unlinked owner",
    );
    if fresh {
        assert!(
            first.contains("set up the secret store"),
            "L-OPS-038: {first}"
        );
        assert!(
            first.contains(&format!(
                "ben/{}: nobody can chat with it until ben is linked",
                BEN.0
            )),
            "L-OPS-038: the unlinked owner: {first}"
        );
    }
    assert!(
        first.contains(&format!(
            "agent sam/{} is up (agents-sdk, tools: the gateway's only)",
            SAM.0
        )),
        "L-OPS-038: {first}"
    );
    let people = s.people(&["sam", "ben"], &ENV);
    let ben_session = &people[1];

    s.step(
        "L-OPS-038",
        "a model change restarts only the router and doesn't recreate Open WebUI",
    );
    let webui = s.container("open-webui");
    s.sesh_ok(&[
        "init",
        "--inference-url",
        "http://stub-llm:8000/v1",
        "--model",
        "stub-raw-2",
    ]);
    let up = s.up(&ENV);
    assert!(up.contains("restarted litellm"), "L-OPS-038: {up}");
    assert_eq!(
        s.container("open-webui"),
        webui,
        "L-OPS-038: Open WebUI was recreated"
    );
    s.sesh_ok(&["init", "--stub"]);
    s.up(&ENV);

    voice(&s, &people[0]);

    s.step(
        "L-ISO-027",
        "after `sesh user unlink` and `sesh up`, Open WebUI no longer shows ben his agent, nor lets him chat with it",
    );
    s.sesh_ok(&["user", "unlink", "ben"]);
    s.up(&ENV);
    assert!(
        !model_ids(ben_session).contains(&BEN.to_string()),
        "L-ISO-027: still shown"
    );
    let (st, _) = call(
        "POST",
        &format!("{WEBUI}/api/chat/completions"),
        Some(ben_session),
        Some(json!({"model": BEN, "stream": false,
            "messages": [{"role": "user", "content": "[agent:web] still there?"}]})),
    );
    assert_ne!(st, 200, "L-ISO-027: an unlinked owner's chat went through");

    s.step(
        "L-OPS-039",
        "after `sesh agent remove` and `sesh up`, the agent's router key, runtime, networks, model entry and token are gone, and the doctor passes",
    );
    let token = s.token(BEN);
    s.sesh_ok(&["agent", "remove", BEN]);
    let out = s.up(&ENV);
    assert!(
        out.contains(&format!("removed {BEN}'s router key")),
        "L-OPS-039: {out}"
    );
    assert!(
        s.container(&layout::runtime_service(BEN)).is_empty(),
        "L-OPS-039: the runtime"
    );
    assert!(
        s.container(&format!("executor-{BEN}")).is_empty(),
        "L-OPS-039: the executor"
    );
    for n in layout::agent_nets(BEN) {
        assert!(!s.network_exists(&n.name), "L-OPS-039: {} is left", n.name);
    }
    assert!(
        !model_ids(&s.webui_admin()).contains(&BEN.to_string()),
        "L-OPS-039: the model entry"
    );
    assert!(
        Mcp::connect(&token).is_err(),
        "L-OPS-039: its token still works"
    );
    let (_, checks) = s.doctor();
    for c in ["executors-healthy", "network-layout"] {
        assert_eq!(status_of(&checks, c), "pass", "L-OPS-039: {checks}");
    }

    s.step(
        "specs/048 US3",
        "`sesh setup` on a set-up install asks nothing, keeps what is there, starts the stack and runs the doctor's checks",
    );
    let agents_before = std::fs::read(s.dir.join("gateway/agents.toml")).unwrap();
    let config_before = std::fs::read(s.dir.join("sesh.toml")).unwrap();
    // No terminal and no answers: a question would stop it with exit 2.
    let out = s.sesh_env(&ENV, &["setup"]);
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        matches!(out.status.code(), Some(0 | 1)),
        "specs/048: `sesh setup` asked for something or lacked a prerequisite: {said}"
    );
    for part in [
        "kept: the inference configuration",
        "kept: the people (",
        "kept: the agents (",
        "starting the stack",
        // The doctor's checks ran, after `sesh up`.
        "network-layout",
    ] {
        assert!(said.contains(part), "specs/048: no {part:?} in: {said}");
    }
    assert!(!said.contains("Set this up now?"), "specs/048: {said}");
    assert_eq!(
        std::fs::read(s.dir.join("gateway/agents.toml")).unwrap(),
        agents_before,
        "specs/048: the agents changed"
    );
    assert_eq!(
        std::fs::read(s.dir.join("sesh.toml")).unwrap(),
        config_before,
        "specs/048: sesh.toml changed"
    );
    // FR-010: the closing lines name the account that signs in. Its email
    // is kept in `secrets.env` but is an address, not a secret, so this
    // output is checked here, against every other value.
    if out.status.success() {
        let admin = s.secret("WEBUI_ADMIN_EMAIL");
        assert!(
            said.contains(&format!("Sign in as {admin}")),
            "specs/048: the account to sign in as isn't named: {said}"
        );
    }
    assert_printed_no_secret_but(&s, &[said], &["WEBUI_ADMIN_EMAIL"]);

    s.step("L-OPS-038", "`sesh down` stops the stack");
    printed.push(s.sesh_ok(&["down"]));
    assert!(
        containers().is_empty(),
        "L-OPS-038: containers left: {:?}",
        containers()
    );
    s.step("L-SEC-032", "nothing sesh printed holds a secret value");
    assert_printed_no_secret(&s, &printed);
}

#[test]
#[ignore = "needs Docker and the dev images; run with `make stack-test`"]
pub(crate) fn secret_store_stack() {
    let s = Stack::new("secret-store-stack");
    s.step("setup", "a stub-mode household: sam's agent with a browser");
    let mut printed = setup(&s, false);

    s.step("seed", "sam's rule and stored login for the fake bank");
    a_login(&s);

    rotations(&s, PASSWORD);

    s.step(
        "L-OPS-025",
        "`sesh secret reset-store --yes` rebuilds the store empty: the gateway signs in, secret-store passes, every old credential is gone",
    );
    let out = s.sesh_env(&ENV, &["secret", "reset-store", "--yes"]);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "L-OPS-025: {text}");
    printed.push(text);
    let (st, detail) = s.check("secret-store");
    assert_eq!(st, "pass", "L-OPS-025: {detail}");
    let out = logs_in(&s);
    assert!(
        !out.contains("\"ok\":true"),
        "L-OPS-025: the old login survived: {out}"
    );
    store_login(&s, PASSWORD);
    assert!(
        logs_in(&s).contains("\"ok\":true"),
        "L-OPS-025: a login stored again works"
    );

    s.step("L-SEC-032", "nothing sesh printed holds a secret value");
    assert_printed_no_secret(&s, &printed);
}

#[test]
#[ignore = "needs Docker and the dev images; run with `make stack-test`"]
pub(crate) fn restore_stack() {
    let s = Stack::new("restore-stack");
    s.step("setup", "a stub-mode household: sam's agent with a browser");
    let mut printed = setup(&s, false);
    let people = s.people(&["sam"], &ENV);
    let sam_session = &people[0];

    s.step(
        "seed",
        "sam's things: a memory, a rule, a feed, a document, a login, a schedule, quiet hours",
    );
    let fact = "The spare key is under the blue flowerpot";
    let out = s.call(SAM, "memory_remember", json!({"fact": fact}));
    assert!(out.contains("\"result\""), "{out}");
    if !s.sesh_ok(&["news", "list", "sam"]).contains("harbour") {
        s.sesh_ok(&[
            "news",
            "add",
            "sam",
            "--url",
            &format!("{FAKE_NEWS}/harbour.xml"),
            "--name",
            "harbour",
        ]);
    }
    let out = s.upload_document(
        SAM,
        "tide.pdf",
        "Tides",
        "High tide at six, the harbour log says.",
        "Tide log",
    );
    assert!(out.contains("\"result\""), "{out}");
    a_login(&s);
    let before = s.notifications("sam").len();
    let a = webui_chat(sam_session, SAM, "[agent:schedule] every morning please");
    assert!(a.contains("Schedule"), "{a}");
    let (st, v) = s
        .newest_ask("sam", before)
        .act("yes", json!({"choice_0": "main"}));
    assert_eq!(st, 200, "{v}");
    // Its runs have settled: one that ended between the archive and the
    // reads after it would make them differ for no fault of the restore.
    wait_until(240, "the runs have settled", || {
        s.sql("SELECT (SELECT count(*) FROM runs WHERE state <> 'ended') = 0") == "t"
    });
    s.sesh_ok(&[
        "schedule",
        "set_notifications",
        "sam",
        "--quiet-from",
        "22:00",
        "--quiet-to",
        "07:00",
        "--daily-max",
        "3",
        "--results-on",
        "false",
    ]);
    let notify_before = s.sesh_ok(&["schedule", "notifications", "sam"]);

    backup_and_restore(&s, fact, PASSWORD, &notify_before, &mut printed);

    s.step("L-SEC-032", "nothing sesh printed holds a secret value");
    assert_printed_no_secret(&s, &printed);
}

/// Voice in a running install (specs/095 FR-025): off until an alias
/// names a model; on, a person's recording comes back as text and text
/// as a clip in the install's voice, through Open WebUI and the router
/// to the stub; the key rotates; off again, the key and the overlay go.
fn voice(s: &Stack, person: &str) {
    const HEARS: &str = "stub-hears";
    const SPEAKS: &str = "stub-speaks";
    const VOICE: &str = "stub-voice";
    let overlay = s.dir.join("compose/voice.yaml");
    let doctor_passes = |when: &str| -> String {
        let (_, checks) = s.doctor();
        let (status, detail) = check_of(&checks, "voice");
        assert_eq!(
            status, "pass",
            "specs/095: the doctor's voice {when}: {detail}"
        );
        let (status, detail) = check_of(&checks, "webui-features");
        assert_eq!(status, "pass", "specs/095: webui-features {when}: {detail}");
        detail
    };
    // What the stub was asked to say or hear, newest last.
    let asked = |kind: &str| -> Vec<Value> {
        s.stub_requests()
            .into_iter()
            .filter_map(|r| r.get(kind).cloned())
            .collect()
    };
    let dictate = |when: &str| {
        let (st, v) = post_recording(
            &format!("{WEBUI}/api/v1/audio/transcriptions"),
            person,
            &silence(),
        );
        assert_eq!(
            (st, v["text"].as_str()),
            (200, Some(format!("stub transcript from {HEARS}").as_str())),
            "specs/095: a recording {when}: {v}"
        );
    };
    let read_aloud = |text: &str, when: &str| {
        // The person's own settings ask for another voice: the install's
        // is the one the model hears.
        let (st, kind, bytes) = post_for_file(
            &format!("{WEBUI}/api/v1/audio/speech"),
            person,
            json!({"input": text, "voice": "another-voice"}),
        );
        assert!(
            st == 200 && bytes > 0,
            "specs/095: a reply read aloud {when}: {st} {kind} ({bytes} bytes)"
        );
        let last = asked("speech").pop().expect("the stub was asked to speak");
        assert_eq!(
            last,
            json!({"model": SPEAKS, "voice": VOICE, "chars": text.chars().count()}),
            "specs/095: the voice {when}"
        );
    };

    s.step(
        "specs/095 FR-003, FR-013, FR-014",
        "voice is off until an alias names a model: no voice key, no overlay, the doctor says so, and nobody can start a call",
    );
    assert_eq!(s.secret_opt("VOICE_ROUTER_KEY"), None, "specs/095");
    assert!(!overlay.exists(), "specs/095: an overlay with voice off");
    let detail = doctor_passes("with voice off");
    assert!(detail.contains("voice is off"), "specs/095: {detail}");
    let (st, mine) = call(
        "GET",
        &format!("{WEBUI}/api/v1/users/permissions"),
        Some(person),
        None,
    );
    assert_eq!(
        (st, &mine["chat"]["call"]),
        (200, &json!(false)),
        "specs/095 FR-013: a person may start a call: {mine}"
    );

    s.step(
        "specs/095 FR-025",
        "turned on, `sesh up` makes Open WebUI a voice key of its own; a recording posted as a signed-in person comes back as text, and text as a clip in the install's voice whatever voice was asked for",
    );
    let config = s.dir.join("sesh.toml");
    let before = std::fs::read_to_string(&config).unwrap();
    let on = format!(
        "{}\n[voice]\nname = \"{VOICE}\"\n",
        before.replacen(
            "[aliases]\n",
            &format!("[aliases]\nvoice-in = \"{HEARS}\"\nvoice-out = \"{SPEAKS}\"\n"),
            1
        )
    );
    assert!(
        on.contains("voice-in"),
        "specs/095: no [aliases] in {before}"
    );
    std::fs::write(&config, on).unwrap();
    let out = s.up(&ENV);
    assert!(
        out.contains("created Open WebUI's voice router key"),
        "specs/095: {out}"
    );
    let key = s.secret("VOICE_ROUTER_KEY");
    let written = std::fs::read_to_string(&overlay).expect("specs/095: the overlay");
    assert!(
        written.contains("AUDIO_TTS_VOICE") && !written.contains(&key) && !out.contains(&key),
        "specs/095: the overlay names the key's variable, never its value"
    );
    dictate("with voice on");
    assert_eq!(
        asked("transcription").pop().map(|t| t["model"].clone()),
        Some(json!(HEARS)),
        "specs/095: the model the router asked"
    );
    read_aloud("Read this aloud, the first time.", "with voice on");
    let (st, mine) = call(
        "GET",
        &format!("{WEBUI}/api/v1/users/permissions"),
        Some(person),
        None,
    );
    assert_eq!(
        (st, &mine["chat"]["call"]),
        (200, &json!(false)),
        "specs/095 FR-013: a person may start a call with voice on: {mine}"
    );

    s.step(
        "specs/095 FR-016",
        "the doctor's `voice` passes: both aliases answer with the voice key, which reaches no chat, the chat key reaches no audio route, and Open WebUI reports the router and the voice",
    );
    let detail = doctor_passes("with voice on");
    assert!(
        detail.contains("voice-in and voice-out")
            && detail.contains(VOICE)
            && !detail.contains(&key),
        "specs/095: {detail}"
    );

    s.step(
        "specs/095 FR-008, L-OPS-022",
        "the voice key rotates: Open WebUI speaks and hears with the new one, and the old one is refused",
    );
    s.rotate_each(&ENV, &["VOICE_ROUTER_KEY"], |name| {
        dictate(&format!("after rotating {name}"));
        read_aloud(
            "Read this aloud, after the rotation.",
            &format!("after rotating {name}"),
        );
    });
    let rotated = s.secret("VOICE_ROUTER_KEY");
    assert_ne!(rotated, key, "specs/095: the key wasn't changed");
    let speak = |with: &str| {
        call(
            "POST",
            &format!("{ROUTER}/v1/audio/speech"),
            Some(with),
            Some(json!({"model": "voice-out", "input": "sesh", "voice": VOICE})),
        )
        .0
    };
    assert!(
        (400..500).contains(&speak(&key)),
        "specs/095: the old voice key still works"
    );

    s.step(
        "specs/095 FR-003, FR-008",
        "turned off, `sesh up` deletes the voice key and removes the overlay; the router refuses the key and the doctor says voice is off",
    );
    std::fs::write(&config, before).unwrap();
    let out = s.up(&ENV);
    assert!(
        out.contains("voice is off: deleted Open WebUI's voice router key"),
        "specs/095: {out}"
    );
    assert_eq!(s.secret_opt("VOICE_ROUTER_KEY"), None, "specs/095");
    assert!(!overlay.exists(), "specs/095: the overlay is left");
    assert!(
        (400..500).contains(&speak(&rotated)),
        "specs/095: the deleted voice key still works"
    );
    let detail = doctor_passes("with voice off again");
    assert!(detail.contains("voice is off"), "specs/095: {detail}");
}

fn rotations(s: &Stack, password: &str) {
    s.step(
        "L-OPS-022, L-SEC-029",
        "the secret store's and the admin's secrets rotate; the stored login stays reachable throughout",
    );
    s.rotate_each(
        &ENV,
        &[
            "INFISICAL_GATEWAY_CLIENT_SECRET",
            "INFISICAL_AUTH_SECRET",
            "INFISICAL_DB_PASSWORD",
            "REDIS_INFISICAL_PASSWORD",
            "SESH_GATEWAY_ADMIN_TOKEN",
        ],
        |name| {
            let out = logs_in(s);
            assert!(
                out.contains("\"ok\":true") && !out.contains(password),
                "L-SEC-029: the stored login after rotating {name}: {out}"
            );
            let (st, v) = s.admin_call("GET", "/admin/secret-store", None);
            assert_eq!(
                (st, &v["ok"]),
                (200, &json!(true)),
                "L-OPS-022: the gateway signs in to the store after rotating {name}: {v}"
            );
            assert!(
                s.sesh(&["rules", "list", "sam"]).status.success(),
                "L-OPS-022: the admin token after rotating {name}"
            );
        },
    );
}

fn backup_and_restore(
    s: &Stack,
    fact: &str,
    password: &str,
    notify_before: &str,
    printed: &mut Vec<String>,
) {
    s.step(
        "L-SEC-037, L-OPS-021",
        "one archive of everything, written 0600 and never printed",
    );
    let out = s.sesh_ok(&["backup"]);
    printed.push(out.clone());
    let rel = out
        .split_whitespace()
        .find(|w| w.starts_with("backups/sesh-") && w.ends_with(".tar.gz.age"))
        .unwrap_or_else(|| panic!("no archive named: {out}"))
        .to_string();
    let archive = s.dir.join(&rel);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&archive).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "L-SEC-037: the archive's mode");
    }
    assert!(!out.contains(password), "L-SEC-037");
    // specs/073 US2: encrypted, and without the secret store's key, which
    // the operator keeps themselves.
    assert!(
        std::fs::read(&archive)
            .unwrap()
            .starts_with(b"age-encryption.org/v1\n"),
        "the archive is encrypted"
    );
    let store_key = std::fs::read_to_string(s.dir.join("secrets.env"))
        .unwrap()
        .lines()
        .find(|l| l.starts_with("INFISICAL_ENCRYPTION_KEY="))
        .expect("the store key")
        .to_string();
    let schedules_before = s.sesh_ok(&["schedule", "list", "sam"]);
    let runs_before = s.sql("SELECT count(*) FROM run_entries");

    s.step(
        "L-OPS-021",
        "a clean machine: the stack, its volumes and its data folder gone",
    );
    let kept =
        std::env::temp_dir().join(format!("sesh-lifecycle-{}.tar.gz.age", std::process::id()));
    std::fs::copy(&archive, &kept).unwrap();
    // With the on-demand services' profile, so a stopped one goes too.
    s.compose_ok(&[
        "--profile",
        layout::ON_DEMAND_PROFILE,
        "down",
        "-v",
        "--remove-orphans",
    ]);
    let left = Command::new("docker")
        .args([
            "volume",
            "ls",
            "-q",
            "--filter",
            "label=com.docker.compose.project=sesh",
        ])
        .output()
        .unwrap();
    for v in String::from_utf8_lossy(&left.stdout).split_whitespace() {
        let _ = Command::new("docker")
            .args(["volume", "rm", "-f", v])
            .output();
    }
    std::fs::remove_dir_all(&s.dir).unwrap();

    s.step("L-OPS-021", "a damaged archive changes nothing");
    let mut bytes = std::fs::read(&kept).unwrap();
    let mid = bytes.len() / 2;
    bytes[mid] ^= 0xff;
    let damaged = std::env::temp_dir().join(format!(
        "sesh-lifecycle-damaged-{}.tar.gz.age",
        std::process::id()
    ));
    std::fs::write(&damaged, &bytes).unwrap();
    let r = s.sesh(&["restore", damaged.to_str().unwrap()]);
    assert_eq!(
        r.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&r.stderr)
    );
    assert!(
        !s.dir.join("secrets.env").exists(),
        "L-OPS-021: a damaged archive restored something"
    );

    s.step(
        "L-OPS-021, L-SEC-037",
        "restore, then `sesh up`: everything is back",
    );
    let out = s.sesh_ok(&["restore", kept.to_str().unwrap()]);
    printed.push(out.clone());
    assert!(out.contains("run `sesh up`"), "{out}");
    // A clean machine has no store key: the operator adds their own copy.
    assert!(out.contains("holds no INFISICAL_ENCRYPTION_KEY"), "{out}");
    {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(s.dir.join("secrets.env"))
            .unwrap();
        writeln!(f, "{store_key}").unwrap();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(s.dir.join("secrets.env"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(
            mode & 0o777,
            0o600,
            "L-SEC-037: secrets.env after a restore"
        );
    }
    printed.push(s.up(&ENV));
    let again = s.sesh(&["restore", kept.to_str().unwrap()]);
    assert_eq!(
        again.status.code(),
        Some(2),
        "restoring over data needs --replace"
    );
    let _ = std::fs::remove_file(&kept);
    let _ = std::fs::remove_file(&damaged);

    let out = s.call(
        SAM,
        "memory_recall",
        json!({"query": "where is the spare key"}),
    );
    assert!(
        out.contains(fact),
        "L-OPS-021: the memory and its index: {out}"
    );
    assert!(
        s.sesh_ok(&["rules", "list", "sam"])
            .contains("browser.login"),
        "L-OPS-021: the rule"
    );
    assert!(
        s.sesh_ok(&["news", "list", "sam"]).contains("harbour"),
        "L-OPS-021: the feed"
    );
    let mut found = String::new();
    wait_until(120, "L-OPS-021: the document", || {
        found = s.call(SAM, "docs_search", json!({"query": "tide"}));
        found.contains("Tide log")
    });
    assert!(
        logs_in(s).contains("\"ok\":true"),
        "L-OPS-021: the stored login still decrypts"
    );
    assert!(
        s.sesh_ok(&["user", "list"]).contains("sam@sesh.test"),
        "L-OPS-021: the link"
    );
    let session = signin("sam@sesh.test", &password_of("sam"));
    assert!(
        model_ids(&session).contains(&SAM.to_string()),
        "L-OPS-021: the account and its agent"
    );
    assert_eq!(
        s.sesh_ok(&["schedule", "list", "sam"]),
        schedules_before,
        "L-OPS-021: the schedule"
    );
    // Every record is back; a run may have added more since.
    let (now, then): (u64, u64) = (
        s.sql("SELECT count(*) FROM run_entries").parse().unwrap(),
        runs_before.parse().unwrap(),
    );
    assert!(
        then > 0 && now >= then,
        "L-OPS-021: the runs' records: {then} then, {now} now"
    );
    assert_eq!(
        s.sesh_ok(&["schedule", "notifications", "sam"]),
        notify_before,
        "L-OPS-021: the notification settings"
    );
    let (st, v) = s.admin_call("GET", "/admin/version", None);
    assert_eq!(
        (st, v["schema"].as_u64()),
        (200, Some(u64::from(sesh_core::SCHEMA_VERSION))),
        "L-OPS-021: the schema version"
    );
}
