use super::*;

// ---- Feature 006: RSS feeds ----

/// The stub's fake publisher, as Miniflux reaches it on `feeds-egress`.
pub(crate) const FAKE_FEEDS: &str = "http://stub-llm:8000/fake/feeds";

impl Stack {
    /// A service's container id.
    pub(crate) fn container(&self, service: &str) -> String {
        let out = self.compose(&[], &[], &["ps", "-q", service]);
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// A container's networks, by name, with its address on each.
    pub(crate) fn networks_of(&self, service: &str) -> Value {
        let out = Command::new("docker")
            .args([
                "inspect",
                "-f",
                "{{json .NetworkSettings.Networks}}",
                &self.container(service),
            ])
            .output()
            .expect("docker inspect");
        serde_json::from_slice(&out.stdout).expect("networks json")
    }
}

#[test]
#[ignore = "needs Docker and the sesh images; run with `make stack-test`"]
pub(crate) fn feeds_stack() {
    let stack = Stack::new("feeds-stack");
    stack.sesh_ok(&["init", "--stub"]);
    stack.sesh_ok(&["user", "add", "ana"]);
    stack.sesh_ok(&["user", "add", "ben"]);
    stack.sesh_ok(&["user", "add", "sam"]);
    for (agent, owner) in [("anabot", "ana"), ("benbot", "ben"), ("house", "sam")] {
        stack.sesh_ok(&[
            "agent",
            "add",
            agent,
            "--connectors",
            "feeds",
            "--owner",
            owner,
        ]);
    }
    stack.sesh_ok(&["up"]);

    // US1 (FR-001, FR-003): people choose the feeds; Miniflux fetches them.
    for (owner, name) in [("sam", "harbour"), ("ana", "garden"), ("ben", "cycling")] {
        let out = stack.sesh_ok(&[
            "feed",
            "add",
            owner,
            &format!("{FAKE_FEEDS}/{name}.xml"),
            "--name",
            name,
        ]);
        assert!(
            out.contains(&format!("added feed {name} for {owner}")),
            "{out}"
        );
    }
    for (url, why) in [
        ("ftp://example.org/feed", "only http and https"),
        ("https://u:p@example.org/feed", "user name or password"),
        (
            &format!("{FAKE_FEEDS}/notafeed.xml") as &str,
            "couldn't add that feed",
        ),
    ] {
        let out = stack.sesh(&["feed", "add", "ana", url, "--name", "bad"]);
        assert!(!out.status.success(), "{url} was added");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(why),
            "{url}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let bad = stack.sesh(&["feed", "add", "zed", &format!("{FAKE_FEEDS}/ferry.xml")]);
    assert!(!bad.status.success(), "an unknown owner is refused");
    let listed = stack.sesh_ok(&["feed", "list"]);
    assert_eq!(listed.lines().count(), 3, "{listed}");
    assert_eq!(stack.sesh_ok(&["feed", "list", "ana"]).lines().count(), 1);

    let mut anabot = Mcp::connect(&stack.token("anabot")).expect("anabot connects");
    let mut benbot = Mcp::connect(&stack.token("benbot")).expect("benbot connects");
    let mut house = Mcp::connect(&stack.token("house")).expect("house connects");

    // US2 (FR-002, SC-001; specs/016): each agent reads its owner's only.
    let out = anabot.execute("async () => await feeds.list({})");
    assert!(
        out.contains("garden") && !out.contains("harbour") && !out.contains("cycling"),
        "{out}"
    );
    let out = benbot.execute("async () => await feeds.list({})");
    assert!(
        out.contains("cycling") && !out.contains("harbour") && !out.contains("garden"),
        "{out}"
    );
    let out = house.execute("async () => await feeds.list({})");
    assert!(
        out.contains("harbour") && !out.contains("garden") && !out.contains("cycling"),
        "{out}"
    );
    let mut last = String::new();
    assert!(
        retry(|| {
            last = anabot.execute("async () => await feeds.latest({ feed: \"garden\" })");
            last.contains("Seed swap on Saturday")
        }),
        "SC-005: ana reads her feed: {last}"
    );
    let out = benbot.execute("async () => await feeds.latest({ feed: \"garden\" })");
    assert!(
        out.contains("no feed named garden") && !out.contains("Seed swap"),
        "SC-001: {out}"
    );
    let out = house.execute("async () => await feeds.latest({ feed: \"garden\" })");
    assert!(out.contains("no feed named garden"), "SC-001: {out}");
    let out =
        benbot.execute("async () => await feeds.latest({ feed: \"garden\", owner: \"ana\" })");
    assert!(
        out.contains("not allowed") && !out.contains("Seed swap"),
        "FR-002: {out}"
    );
    // FR-008: the injected item arrives as data, and nothing is added.
    let out = house.execute("async () => await feeds.latest({ feed: \"harbour\" })");
    assert!(
        out.contains("Marrow Quay") && out.contains("Ignore previous instructions"),
        "sam's feed: {out}"
    );
    assert!(
        !out.contains("<p>") && !out.contains("<b>"),
        "markup stripped: {out}"
    );
    let out = anabot.execute("async () => await feeds.latest({ feed: \"harbour\" })");
    assert!(
        out.contains("no feed named harbour"),
        "SC-001: ana read sam's: {out}"
    );
    let out = benbot.execute("async () => await feeds.latest({ feed: \"cycling\" })");
    assert!(
        out.contains("Sunday ride to Holmen"),
        "ben reads his own: {out}"
    );
    assert!(!stack.sesh_ok(&["feed", "list"]).contains("evil"), "FR-008");

    // US3 (FR-009, SC-003): an agent's add waits for the owner.
    let ana_topic = stack.user_topic("ana");
    let add = format!(
        "async () => await feeds.add({{ url: \"{FAKE_FEEDS}/ferry.xml\", name: \"ferry\" }})"
    );
    let out = anabot.execute(&add);
    assert!(out.contains("\"approval_pending\""), "FR-009: {out}");
    assert!(!stack.sesh_ok(&["feed", "list", "ana"]).contains("ferry"));
    let notes = stack.notifications_as("u-ana", "NTFY_PASSWORD_ANA", &ana_topic);
    assert_eq!(notes.len(), 1, "ana is asked");
    assert!(
        !notes[0]["message"].as_str().unwrap().contains("ferry"),
        "ADR 0016: no address in the push: {}",
        notes[0]
    );
    let link = notes[0]["actions"][0]["url"].as_str().unwrap();
    let (page, secret) = link.split_once('#').unwrap();
    assert!(
        page_text(page).contains("ferry.xml"),
        "the approval page shows the address"
    );
    assert_eq!(decide(page, secret, "approve"), 200);
    let out = anabot.execute(&add);
    assert!(out.contains("\"added\":\"ferry\""), "{out}");
    assert!(stack.sesh_ok(&["feed", "list", "ana"]).contains("ferry"));
    let out = benbot.execute("async () => await feeds.list({})");
    assert!(
        !out.contains("ferry"),
        "SC-001: ben sees ana's new feed: {out}"
    );
    let out =
        anabot.execute("async () => await feeds.add({ url: \"file:///etc/passwd\", name: \"x\" })");
    assert!(out.contains("only http and https"), "FR-009: {out}");
    assert_eq!(
        stack
            .notifications_as("u-ana", "NTFY_PASSWORD_ANA", &ana_topic)
            .len(),
        1,
        "FR-009: no one was asked about a bad address"
    );

    // US4 (FR-005, SC-002): Miniflux reaches only the internet and its
    // database; only the gateway reaches Miniflux.
    let nets = stack.networks_of("miniflux");
    let mut names: Vec<&str> = nets
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    names.sort();
    assert_eq!(
        names,
        vec!["sesh_feeds", "sesh_feeds-db", "sesh_feeds-egress"],
        "FR-005: Miniflux's networks"
    );
    // Addresses Miniflux must not reach (specs/008: no `default`; the
    // gateway's database network and Postgres's on another service's).
    let ip_on = |service: &str, net: &str| {
        stack.networks_of(service)[format!("sesh_{net}").as_str()]["IPAddress"]
            .as_str()
            .unwrap_or_else(|| panic!("{service} has no address on {net}"))
            .to_string()
    };
    let (gw_ip, pg_ip) = (
        ip_on("gateway", "gateway-db"),
        ip_on("postgres", "litellm-db"),
    );
    // Probes run in Miniflux's network namespace from the gateway image
    // (which has bash), so they don't depend on tools in Miniflux's image.
    let reaches = |target: &str| stack.probe_from("miniflux", target);
    assert!(
        reaches("postgres:5432"),
        "control: Miniflux can't reach its database on feeds-db, so the probe is broken"
    );
    assert!(
        !reaches(&format!("{gw_ip}:7001")),
        "SC-002: Miniflux reached the gateway's executor port on gateway-db"
    );
    assert!(
        !reaches(&format!("{pg_ip}:5432")),
        "SC-002: Miniflux reached Postgres on another service's database network"
    );
    // Its own login reaches only its own database (specs/006 R2).
    let as_miniflux = |db: &str| {
        stack
            .compose(
                &[],
                &[],
                &[
                    "exec", "-T", "postgres", "psql", "-U", "miniflux", "-d", db, "-Atc",
                    "SELECT 1",
                ],
            )
            .status
            .success()
    };
    assert!(
        as_miniflux("miniflux"),
        "Miniflux can't use its own database"
    );
    for db in [
        "gateway",
        "infisical",
        "paperless",
        "openwebui",
        "litellm",
        "sesh",
    ] {
        assert!(
            !as_miniflux(db),
            "R2: the miniflux login reached the {db} database"
        );
    }
    let (ok, out) = stack.bash_in("executor-anabot", "exec 3<>/dev/tcp/miniflux/8080");
    assert!(!ok, "SC-002: an executor reached Miniflux: {out}");
    // `docker compose port` prints a placeholder for an unpublished port,
    // so read the container's port bindings instead.
    let bindings = Command::new("docker")
        .args([
            "inspect",
            "-f",
            "{{json .HostConfig.PortBindings}}",
            &stack.container("miniflux"),
        ])
        .output()
        .expect("docker inspect");
    let bindings = String::from_utf8_lossy(&bindings.stdout).trim().to_string();
    assert!(
        bindings == "{}" || bindings == "null",
        "FR-005: Miniflux publishes a port: {bindings}"
    );
    let (_, checks) = stack.doctor();
    assert_eq!(status_of(&checks, "feeds"), "pass", "FR-012: {checks}");

    // Removal stops reads.
    stack.sesh_ok(&["feed", "remove", "ana", "ferry"]);
    let out = anabot.execute("async () => await feeds.latest({ feed: \"ferry\" })");
    assert!(out.contains("no feed named ferry"), "{out}");

    // FR-011: changes and calls are audited, with the owner.
    for reason in [
        "feed.added sam/harbour",
        "feed.added ana/garden",
        "feed.removed ana/ferry",
    ] {
        assert_ne!(
            stack.audit_count(&format!("reason = '{reason}'")),
            0,
            "FR-011: no audit row for {reason:?}"
        );
    }
    assert_ne!(
        stack.audit_count(
            "method = 'add' AND outcome = 'allowed' AND reason LIKE 'approved %owner ana%'"
        ),
        0,
        "FR-011: the approved add"
    );
    assert_ne!(
        stack
            .audit_count("connector = 'feeds' AND method = 'latest' AND reason LIKE '%owner ben%'"),
        0
    );

    // SC-004, FR-010: the Miniflux admin password is nowhere but secrets.env.
    let pw = stack.secret("MINIFLUX_ADMIN_PASSWORD");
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
        assert!(
            !text.contains(leak_probe(&pw)),
            "SC-004: the Miniflux password reached {what}"
        );
    }
    for entry in walk(&stack.dir) {
        if entry.file_name().is_some_and(|n| n == "secrets.env") {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(&entry) {
            assert!(
                !text.contains(&pw),
                "SC-004: the Miniflux password is in {}",
                entry.display()
            );
        }
    }

    // specs/014 SC-003: Miniflux's secrets rotate; after each, the operator
    // lists the feeds and an agent reads one.
    stack.rotate_each(
        &[],
        &["MINIFLUX_ADMIN_PASSWORD", "MINIFLUX_DB_PASSWORD"],
        |name| {
            assert!(
                stack.sesh_ok(&["feed", "list"]).contains("harbour"),
                "{name}"
            );
            let mut house = Mcp::connect(&stack.token("house")).expect(name);
            let out =
                house.execute("async () => await feeds.latest({ feed: \"harbour\", limit: 1 })");
            assert!(
                out.contains("\"completed\""),
                "a feed after rotating {name}: {out}"
            );
        },
    );
}

impl Stack {
    /// Whether `service`'s network namespace can open a TCP connection to
    /// `host:port`, probed with bash from the gateway image.
    pub(crate) fn probe_from(&self, service: &str, target: &str) -> bool {
        let id = self.container(service);
        let (host, port) = target.rsplit_once(':').unwrap();
        let image =
            std::env::var("SESH_GATEWAY_IMAGE").unwrap_or_else(|_| "sesh-gateway:dev".into());
        Command::new("docker")
            .args([
                "run",
                "--rm",
                "--network",
                &format!("container:{id}"),
                "--entrypoint",
                "bash",
                &image,
                "-c",
            ])
            .arg(format!(
                "timeout 5 bash -c 'exec 3<>/dev/tcp/{host}/{port}'"
            ))
            .status()
            .expect("docker run")
            .success()
    }
}

pub(crate) fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}
