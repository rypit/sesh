//! The stack tier's harness: one `Stack` a test, the calls every group
//! makes (the CLI, Compose, Postgres, a container's network namespace,
//! Open WebUI, the router, the gateway's ports), and `step`, which names
//! the ledger line a stretch of the test checks.

use super::*;

/// An agent a stack test adds, by the name it gives it. `sesh agent add`
/// makes its id, a UUID (ADR 0073), and [`Stack::agent`] records it; the
/// agent is then passed, shown and compared as that id.
pub(crate) struct AgentName(pub &'static str);

static AGENT_IDS: std::sync::Mutex<std::collections::BTreeMap<&str, &'static str>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

impl AgentName {
    /// Its id, once [`Stack::agent`] has added it.
    pub(crate) fn id(&self) -> &'static str {
        AGENT_IDS
            .lock()
            .unwrap()
            .get(self.0)
            .copied()
            .unwrap_or_else(|| panic!("agent {} isn't added yet", self.0))
    }
}

/// `name` with an `<agent name>` in it as the agent's own key name, as
/// `secrets::agent_key` writes it from the agent's id.
pub(crate) fn agent_key_name(name: &str) -> String {
    match (name.find('<'), name.find('>')) {
        (Some(a), Some(b)) if a < b => {
            let label = &name[a + 1..b];
            let id = AGENT_IDS
                .lock()
                .unwrap()
                .iter()
                .find(|(k, _)| **k == label)
                .map(|(_, v)| *v)
                .unwrap_or_else(|| panic!("agent {label} isn't added yet"));
            format!(
                "{}{}{}",
                &name[..a],
                id.to_ascii_uppercase().replace('-', "_"),
                &name[b + 1..]
            )
        }
        _ => name.to_string(),
    }
}

impl std::ops::Deref for AgentName {
    type Target = str;
    fn deref(&self) -> &str {
        self.id()
    }
}

impl std::fmt::Display for AgentName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.id())
    }
}

impl serde::Serialize for AgentName {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.id())
    }
}

pub(crate) const WEBUI: &str = "http://127.0.0.1:3000";
pub(crate) const ROUTER: &str = "http://127.0.0.1:4000";
pub(crate) const GATEWAY: &str = "http://127.0.0.1:7000/mcp";
pub(crate) const APPROVALS: &str = "http://127.0.0.1:7002";
pub(crate) const ADMIN: &str = "http://127.0.0.1:7005";
pub(crate) const NTFY: &str = "http://127.0.0.1:8090";

/// The stub's fake publisher, as Miniflux reaches it through its proxy,
/// `feeds-out`, on `feeds-egress` (specs/073).
pub(crate) const FAKE_NEWS: &str = "http://stub-llm:8000/fake/news";
/// The stub's fake bank (`compose::STUB_SITES`), as the browser reaches it.
pub(crate) const BANK_SITE: &str = "http://fake-bank.test:8000";

pub(crate) struct Stack {
    pub(crate) dir: PathBuf,
    /// The test's name, for its steps' lines.
    name: String,
    started: std::time::Instant,
    /// Left running when the test ends (`SESH_STACK_KEEP=1`).
    keep: bool,
    /// Environment every `sesh` command of this stack gets: a stack's
    /// configuration (`SESH_INFERENCE_STACK`) is read by each command,
    /// and one run without it puts the stack back without it.
    env: Vec<(&'static str, &'static str)>,
}

impl Stack {
    /// A stack test's own data directory: `sesh-<name>-<pid>` under the
    /// temporary directory, or `SESH_STACK_DIR` to work on a stack a
    /// previous run kept (`SESH_STACK_KEEP=1`), for a developer's loop.
    /// Each group's setup is idempotent, so a kept stack is reused as it
    /// is; a group's later steps may not be repeatable.
    pub(crate) fn new(name: &str) -> Stack {
        let dir = std::env::var_os("SESH_STACK_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                std::env::temp_dir().join(format!("sesh-{name}-{}", std::process::id()))
            });
        Stack {
            dir,
            name: name.to_string(),
            started: std::time::Instant::now(),
            keep: std::env::var("SESH_STACK_KEEP").as_deref() == Ok("1"),
            env: vec![],
        }
    }

    /// This stack with `env` given to every `sesh` command it runs.
    pub(crate) fn with_env(mut self, env: &[(&'static str, &'static str)]) -> Stack {
        self.env = env.to_vec();
        self
    }

    /// Says which ledger line the next stretch checks, and how long the
    /// test has run: the log then names the guarantee a failure broke,
    /// and how long each part takes.
    pub(crate) fn step(&self, lines: &str, what: &str) {
        note(&format!(
            "== [{} +{}s] {lines}: {what}",
            self.name,
            self.started.elapsed().as_secs()
        ));
    }

    pub(crate) fn sesh(&self, args: &[&str]) -> Output {
        self.sesh_env(&[], args)
    }

    /// `sesh` with extra environment (e.g. `STUB_SCRIPT` for `sesh up`).
    pub(crate) fn sesh_env(&self, env: &[(&str, &str)], args: &[&str]) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_sesh"));
        c.args(args).env("SESH_DATA_DIR", &self.dir);
        for (k, v) in self.env.iter().chain(env) {
            c.env(k, v);
        }
        c.output().expect("run sesh")
    }

    pub(crate) fn sesh_ok(&self, args: &[&str]) -> String {
        self.sesh_env_ok(&[], args)
    }

    pub(crate) fn sesh_env_ok(&self, env: &[(&str, &str)], args: &[&str]) -> String {
        let out = self.sesh_env(env, args);
        assert!(
            out.status.success(),
            "sesh {args:?} failed: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// `sesh up` with `env`, which must succeed; its output.
    pub(crate) fn up(&self, env: &[(&str, &str)]) -> String {
        let started = std::time::Instant::now();
        let out = self.sesh_env_ok(env, &["up"]);
        note(&format!(
            "   sesh up took {} s",
            started.elapsed().as_secs()
        ));
        out
    }

    /// `sesh init` once (a kept stack has its config already).
    pub(crate) fn init(&self, args: &[&str]) -> String {
        if self.dir.join("sesh.toml").exists() {
            return String::new();
        }
        let mut all = vec!["init"];
        all.extend_from_slice(args);
        self.sesh_ok(&all)
    }

    /// `sesh user add` once.
    pub(crate) fn user(&self, name: &str) {
        if !self.sesh_ok(&["user", "list"]).contains(name) {
            self.sesh_ok(&["user", "add", name]);
        }
    }

    /// `sesh agent add --name <name> --owner <owner> --features …` (with
    /// a runtime if `runtime`), once; `a` is then its id.
    pub(crate) fn agent(&self, a: &AgentName, owner: &str, features: &str, runtime: bool) {
        self.agent_env(&[], a, owner, features, runtime);
    }

    pub(crate) fn agent_env(
        &self,
        env: &[(&str, &str)],
        a: &AgentName,
        owner: &str,
        features: &str,
        runtime: bool,
    ) {
        let reference = format!("{owner}/{}", a.0);
        if self.listed_id(&reference).is_none() {
            let mut args = vec![
                "agent",
                "add",
                "--name",
                a.0,
                "--owner",
                owner,
                "--features",
                features,
            ];
            if runtime {
                args.extend(["--runtime", "agents-sdk"]);
            }
            self.sesh_env_ok(env, &args);
        }
        let id = self
            .listed_id(&reference)
            .unwrap_or_else(|| panic!("`sesh agent list` shows no {reference}"));
        AGENT_IDS
            .lock()
            .unwrap()
            .insert(a.0, Box::leak(id.into_boxed_str()));
    }

    /// The id `sesh agent list` shows for `<owner>/<name>`.
    fn listed_id(&self, reference: &str) -> Option<String> {
        self.sesh_ok(&["agent", "list"]).lines().find_map(|l| {
            let mut w = l.split("  ");
            (w.next() == Some(reference)).then(|| w.next().unwrap_or_default().to_string())
        })
    }

    /// `docker compose` with the same project, env file and files `sesh` uses.
    pub(crate) fn compose(
        &self,
        extra_files: &[&Path],
        env: &[(&str, &str)],
        args: &[&str],
    ) -> Output {
        self.compose_command(extra_files, env)
            .args(args)
            .output()
            .expect("run docker compose")
    }

    pub(crate) fn compose_command(&self, extra_files: &[&Path], env: &[(&str, &str)]) -> Command {
        let c = self.dir.join("compose");
        let mut cmd = Command::new("docker");
        cmd.args(["compose", "-p", "sesh", "--env-file"])
            .arg(self.dir.join("secrets.env"))
            .arg("-f")
            .arg(c.join("compose.yaml"))
            .arg("-f")
            .arg(c.join("compose.stub.yaml"));
        // The overlays `sesh up` wrote, as it uses them.
        for f in [
            "compose.relax.yaml",
            "compose.inference.yaml",
            "generated.yaml",
            "ways-out.yaml",
        ] {
            if c.join(f).exists() {
                cmd.arg("-f").arg(c.join(f));
            }
        }
        for f in extra_files {
            cmd.arg("-f").arg(f);
        }
        cmd.env("SESH_DATA_DIR", &self.dir)
            .env("SESH_WEBUI_PORT", "3000")
            .env("SESH_ROUTER_PORT", "4000")
            // What `sesh up` passes for the default approvals address;
            // only interpolated here, never recreated.
            // `sesh` runs the gateway image by its id (specs/073 US6);
            // so does this, or Compose would recreate what uses it.
            .env("SESH_GATEWAY_IMAGE", gateway_image_id())
            .env(
                "SESH_WEBUI_CSP",
                "img-src 'self' data: blob:; media-src 'self' data: blob:; frame-src http://127.0.0.1:7002 blob:; connect-src 'self' data: blob:; form-action 'self'; object-src 'none'; style-src 'self' 'unsafe-inline'; font-src 'self' data:; base-uri 'self'; frame-ancestors 'self'",
            );
        for (k, v) in env {
            cmd.env(k, v);
        }
        cmd
    }

    /// `docker compose <args>`, which must succeed.
    pub(crate) fn compose_ok(&self, args: &[&str]) {
        let out = self.compose(&[], &[], args);
        assert!(
            out.status.success(),
            "docker compose {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    pub(crate) fn secret(&self, key: &str) -> String {
        self.secret_opt(key)
            .unwrap_or_else(|| panic!("{key} missing from secrets.env"))
    }

    pub(crate) fn secret_opt(&self, key: &str) -> Option<String> {
        std::fs::read_to_string(self.dir.join("secrets.env"))
            .ok()?
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{key}=")))
            .map(str::to_string)
    }

    /// Every value in `secrets.env` long enough to be a secret, by name.
    pub(crate) fn secret_values(&self) -> Vec<(String, String)> {
        std::fs::read_to_string(self.dir.join("secrets.env"))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.split_once('='))
            .filter(|(_, v)| v.len() >= 12)
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    /// `sesh doctor --json`: whether it passed, and its checks.
    pub(crate) fn doctor(&self) -> (bool, Value) {
        let out = self.sesh(&["doctor", "--json"]);
        let checks = serde_json::from_slice(&out.stdout).unwrap_or_else(|_| {
            panic!(
                "doctor --json output: {}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            )
        });
        (out.status.success(), checks)
    }

    /// The doctor's check `id`: (status, detail).
    pub(crate) fn check(&self, id: &str) -> (String, String) {
        let (_, checks) = self.doctor();
        check_of(&checks, id)
    }

    /// A service's container id ("" when it isn't running).
    pub(crate) fn container(&self, service: &str) -> String {
        let out = self.compose(&[], &[], &["ps", "-q", service]);
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// `docker inspect -f <format>` on a service's container.
    pub(crate) fn inspect(&self, service: &str, format: &str) -> String {
        let id = self.container(service);
        assert!(!id.is_empty(), "{service} isn't running");
        let out = Command::new("docker")
            .args(["inspect", "-f", format, &id])
            .output()
            .expect("docker inspect");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// A container's networks, by name, with its address on each.
    pub(crate) fn networks_of(&self, service: &str) -> Value {
        serde_json::from_str(&self.inspect(service, "{{json .NetworkSettings.Networks}}"))
            .expect("networks json")
    }

    /// The names of a service's networks, sorted.
    pub(crate) fn network_names(&self, service: &str) -> Vec<String> {
        let mut got: Vec<String> = self
            .networks_of(service)
            .as_object()
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default();
        got.sort();
        got
    }

    /// Every address a service has, on any of its networks.
    pub(crate) fn addresses_of(&self, service: &str) -> Vec<String> {
        self.networks_of(service)
            .as_object()
            .map(|m| {
                m.values()
                    .filter_map(|v| v["IPAddress"].as_str())
                    .filter(|a| !a.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The names of a container's environment variables.
    pub(crate) fn env_names(&self, service: &str) -> Vec<String> {
        self.inspect(service, "{{range .Config.Env}}{{println .}}{{end}}")
            .lines()
            .filter_map(|l| l.split_once('=').map(|(k, _)| k.to_string()))
            .collect()
    }

    /// Whether `docker network inspect sesh_<name>` finds the network.
    pub(crate) fn network_exists(&self, name: &str) -> bool {
        Command::new("docker")
            .args(["network", "inspect", &format!("sesh_{name}")])
            .output()
            .unwrap()
            .status
            .success()
    }

    /// Probes every `(host, port)` from `service`'s network namespace at
    /// once (one container, probes in parallel), with bash from the
    /// gateway image, so no adopted image's tools matter. Which connected.
    pub(crate) fn probe_many(&self, service: &str, targets: &[(String, u16)]) -> Vec<bool> {
        let id = self.container(service);
        assert!(!id.is_empty(), "{service} isn't running");
        let mut script = String::new();
        for (i, (host, port)) in targets.iter().enumerate() {
            script.push_str(&format!(
                "(timeout 3 bash -c 'exec 3<>/dev/tcp/{host}/{port}' 2>/dev/null && echo ok {i} || echo no {i}) &\n"
            ));
        }
        script.push_str("wait\n");
        let out = Command::new("docker")
            .args([
                "run",
                "--rm",
                "--network",
                &format!("container:{id}"),
                "--entrypoint",
                "bash",
                "sesh-gateway:dev",
                "-c",
                &script,
            ])
            .output()
            .expect("docker run");
        let text = String::from_utf8_lossy(&out.stdout);
        let mut ok = vec![false; targets.len()];
        for i in text
            .lines()
            .filter_map(|l| l.strip_prefix("ok "))
            .filter_map(|i| i.trim().parse::<usize>().ok())
        {
            ok[i] = true;
        }
        ok
    }

    /// Whether `name` resolves from `service`'s network namespace, through
    /// its own resolver (Docker's, with the container's resolv.conf),
    /// with getent from the gateway image. `None` when the lookup can't
    /// even resolve `localhost`: no answer from a broken tool passes.
    pub(crate) fn resolves_from(&self, service: &str, name: &str) -> Option<bool> {
        let id = self.container(service);
        assert!(!id.is_empty(), "{service} isn't running");
        let script = format!(
            "getent hosts localhost >/dev/null || {{ echo notool; exit 0; }}\n\
             if timeout 5 getent hosts {name} >/dev/null; then echo resolved; else echo unresolved; fi\n"
        );
        let out = Command::new("docker")
            .args([
                "run",
                "--rm",
                "--network",
                &format!("container:{id}"),
                "--entrypoint",
                "bash",
                "sesh-gateway:dev",
                "-c",
                &script,
            ])
            .output()
            .expect("docker run");
        match String::from_utf8_lossy(&out.stdout).trim() {
            "resolved" => Some(true),
            "unresolved" => Some(false),
            _ => None,
        }
    }

    /// Whether `service` can open a TCP connection to `host:port`.
    pub(crate) fn probe_from(&self, service: &str, target: &str) -> bool {
        let (host, port) = target.rsplit_once(':').unwrap();
        self.probe_many(service, &[(host.to_string(), port.parse().unwrap())])[0]
    }

    /// Runs bash in a service container: whether it succeeded, and its output.
    pub(crate) fn bash_in(&self, service: &str, script: &str) -> (bool, String) {
        let out = self.compose(&[], &[], &["exec", "-T", service, "bash", "-c", script]);
        (
            out.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
        )
    }

    /// psql as `role` over the Postgres container's local socket.
    pub(crate) fn psql_as(&self, role: &str, db: &str, sql: &str) -> (bool, String) {
        let out = self.compose(
            &[],
            &[],
            &[
                "exec",
                "-T",
                "postgres",
                "psql",
                "-U",
                role,
                "-d",
                db,
                "-v",
                "ON_ERROR_STOP=1",
                "-Atc",
                sql,
            ],
        );
        (
            out.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout).trim(),
                String::from_utf8_lossy(&out.stderr).trim()
            ),
        )
    }

    /// SQL as the superuser in `db`; panics on failure.
    pub(crate) fn sql_in(&self, db: &str, sql: &str) -> String {
        let (ok, out) = self.psql_as("sesh", db, sql);
        assert!(ok, "{db}: {sql}: {out}");
        out
    }

    /// SQL as the superuser in the gateway's database.
    pub(crate) fn sql(&self, sql: &str) -> String {
        self.sql_in("gateway", sql)
    }

    pub(crate) fn audit_count(&self, filter: &str) -> u64 {
        self.sql(&format!("SELECT count(*) FROM audit WHERE {filter}"))
            .parse()
            .unwrap()
    }

    /// `psql` from `service`'s network namespace to Postgres over the
    /// network as `role`: (connected, stderr).
    pub(crate) fn psql_from(
        &self,
        service: &str,
        role: &str,
        db: &str,
        password: &str,
    ) -> (bool, String) {
        let id = self.container(service);
        let image = self.inspect("postgres", "{{.Config.Image}}");
        let out = Command::new("docker")
            .args(["run", "--rm", "--network", &format!("container:{id}"), "-e"])
            .arg(format!("PGPASSWORD={password}"))
            .args([
                &image, "psql", "-h", "postgres", "-U", role, "-d", db, "-Atc", "SELECT 1",
            ])
            .output()
            .expect("docker run psql");
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }

    pub(crate) fn token(&self, agent: &str) -> String {
        std::fs::read_to_string(self.dir.join("agents").join(format!("{agent}.token")))
            .unwrap()
            .trim()
            .to_string()
    }

    /// An agent's MCP session on the gateway's agent port.
    pub(crate) fn mcp(&self, agent: &str) -> Mcp {
        Mcp::connect(&self.token(agent)).unwrap_or_else(|s| panic!("{agent} connects: {s}"))
    }

    /// Runs `f` with the agent's MCP session inside a chat's run, as the
    /// eval's harness does: every call an agent makes belongs to a run
    /// (ADR 0043 d7), and a test stack's gateway starts and ends one on
    /// its admin port (`/admin/test/chat`, d32), which a household's
    /// gateway doesn't serve.
    pub(crate) fn in_run<T>(&self, agent: &str, f: impl FnOnce(&mut Mcp) -> T) -> T {
        // A person's answer on a card starts a background run that tells
        // the agent; a chat can't start during it (409), so the test
        // waits for it to end, as a person's next message would.
        let start = || {
            self.admin_call(
                "POST",
                "/admin/test/chat",
                Some(json!({"agent": agent, "message": "a stack test's chat"})),
            )
        };
        let mut started = start();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while started.0 == 409 && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(250));
            started = start();
        }
        let (st, v) = started;
        assert_eq!(st, 200, "starting a test chat's run for {agent}: {v}");
        let run = v["run"].as_i64().expect("the run's id");
        let mut m = self.mcp(agent);
        let out = f(&mut m);
        let (st, v) = self.admin_call(
            "POST",
            "/admin/test/chat/end",
            Some(json!({"agent": agent, "run": run})),
        );
        assert_eq!(st, 200, "ending the test chat's run: {v}");
        out
    }

    /// One tool call of `agent`'s in a run of its own (specs/038): the
    /// reply's text.
    pub(crate) fn call(&self, agent: &str, tool: &str, args: Value) -> String {
        self.in_run(agent, |m| m.tool(tool, args))
    }

    /// One `execute` script of `agent`'s in a run of its own, for an agent
    /// granted scripts.
    pub(crate) fn execute(&self, agent: &str, code: &str) -> String {
        self.in_run(agent, |m| m.execute(code))
    }

    /// `sesh agent set <id> --scripts on`, before the `sesh up` that
    /// starts its executor (ADR 0044).
    pub(crate) fn grant_scripts(&self, agent: &str) {
        self.sesh_ok(&["agent", "set", agent, "--scripts", "on"]);
    }

    /// `agent` makes a one-page file, takes its reference and uploads it
    /// to Paperless: the last call's reply.
    pub(crate) fn upload_document(
        &self,
        agent: &str,
        filename: &str,
        title: &str,
        text: &str,
        doc_title: &str,
    ) -> String {
        self.in_run(agent, |m| {
            let made = result_json(&m.tool(
                "files_make",
                json!({"filename": filename, "title": title, "content": [{"text": text}]}),
            ));
            let r = result_json(&m.tool("files_ref", json!({"id": made["id"]})));
            m.tool("docs_upload", json!({"ref": r["ref"], "title": doc_title}))
        })
    }

    /// The stub's record of the chat requests it got, read from inside the
    /// gateway: the stub has no host port.
    pub(crate) fn stub_requests(&self) -> Vec<Value> {
        let (ok, out) = self.bash_in(
            "gateway",
            "exec 3<>/dev/tcp/stub-llm/8000 && printf 'GET /stub/requests HTTP/1.1\\r\\nHost: stub\\r\\nConnection: close\\r\\n\\r\\n' >&3 && cat <&3",
        );
        assert!(ok, "{out}");
        let body = out.split("\r\n\r\n").nth(1).unwrap_or("");
        serde_json::from_str(body).unwrap_or_else(|_| panic!("stub requests: {out}"))
    }

    /// What the stub's fake sites received (`GET /fake/browser/seen`).
    pub(crate) fn sites_seen(&self) -> Vec<Value> {
        let (ok, out) = self.bash_in(
            "gateway",
            "exec 3<>/dev/tcp/stub-llm/8000 && printf 'GET /fake/browser/seen HTTP/1.1\\r\\nHost: stub\\r\\nConnection: close\\r\\n\\r\\n' >&3 && cat <&3",
        );
        assert!(ok, "{out}");
        let body = out.split("\r\n\r\n").nth(1).unwrap_or("[]");
        serde_json::from_str(body).unwrap_or_default()
    }

    /// The admin token's call to the gateway's admin port.
    pub(crate) fn admin_call(&self, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        call(
            method,
            &format!("{ADMIN}{path}"),
            Some(&self.secret("SESH_GATEWAY_ADMIN_TOKEN")),
            body,
        )
    }

    /// Every service with a health check is healthy, and none has
    /// stopped: what `sesh doctor`'s services-healthy reads, without the
    /// doctor's sign-in to Open WebUI (which allows an account 15 in three
    /// minutes, and rotations come quicker than that). A service that runs
    /// only while sesh uses it (`layout::ON_DEMAND`, specs/067) is stopped
    /// in between, which is how it should be.
    pub(crate) fn assert_services_healthy(&self, when: &str) {
        let deadline = std::time::Instant::now() + Duration::from_secs(90);
        loop {
            let out = self.compose(
                &[],
                &[],
                &[
                    "ps",
                    "-a",
                    "--format",
                    "{{.Service}} {{.State}} {{.Health}}",
                ],
            );
            let bad: Vec<String> = String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter(|l| {
                    let mut w = l.split_whitespace();
                    let service = w.next().unwrap_or("");
                    let (state, health) = (w.next().unwrap_or(""), w.next().unwrap_or(""));
                    if sesh_core::layout::ON_DEMAND.contains(&service) {
                        return state == "running" && !(health.is_empty() || health == "healthy");
                    }
                    state != "running" || !(health.is_empty() || health == "healthy")
                })
                .map(str::to_string)
                .collect();
            if bad.is_empty() {
                return;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "timed out after 90 s: every service is healthy {when}; not: {}",
                bad.join("; ")
            );
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    /// Every container's logs, as one text.
    pub(crate) fn all_logs(&self) -> String {
        let out = self.compose(&[], &[], &["logs", "--no-color"]);
        String::from_utf8_lossy(&out.stdout).into_owned()
    }
}

/// A line of the test's progress: on stderr, which shows only when the
/// test fails, and appended to `SESH_STACK_STEPS` if set, which CI puts
/// in the job's summary on every run, so each stage's time can be read
/// from a passing run too.
pub(crate) fn note(line: &str) {
    eprintln!("{line}");
    if let Ok(path) = std::env::var("SESH_STACK_STEPS") {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(f, "{line}");
        }
    }
}

impl Drop for Stack {
    fn drop(&mut self) {
        // Each container's memory at the end of the test, for the household's
        // sizing (CI sets SESH_STACK_STATS to a file it adds to the summary).
        if let Ok(path) = std::env::var("SESH_STACK_STATS")
            && let Ok(out) = Command::new("docker")
                .args([
                    "stats",
                    "--no-stream",
                    "--format",
                    "| {{.Name}} | {{.MemUsage}} | {{.CPUPerc}} |",
                ])
                .output()
        {
            let rows = String::from_utf8_lossy(&out.stdout);
            let mut rows: Vec<&str> = rows.lines().filter(|l| l.contains("sesh")).collect();
            rows.sort();
            let table = format!(
                "| Container | Memory (used / limit) | CPU |\n|---|---|---|\n{}\n",
                rows.join("\n")
            );
            eprintln!("---- container memory ----\n{table}");
            let _ = std::fs::write(path, table);
        }
        note(&format!(
            "== [{}] ended after {} s",
            self.name,
            self.started.elapsed().as_secs()
        ));
        // The stack is gone once this returns, so show its logs on failure.
        if std::thread::panicking() {
            let out = self.compose(&[], &[], &["logs", "--no-color", "--tail", "100"]);
            eprintln!(
                "---- stack logs ----\n{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
        }
        if self.keep {
            eprintln!(
                "kept: SESH_STACK_DIR={} (remove with docker compose -p sesh down -v)",
                self.dir.display()
            );
            return;
        }
        // The eval project, if a failure left it behind.
        let eval = |args: &[&str]| {
            Command::new("docker")
                .args(["compose", "-p", "sesh-eval"])
                .args(args)
                .output()
        };
        if std::thread::panicking()
            && let Ok(out) = eval(&["logs", "--no-color", "--tail", "100"])
        {
            eprintln!(
                "---- eval project logs ----\n{}",
                String::from_utf8_lossy(&out.stdout)
            );
        }
        let _ = eval(&["down", "-v", "--remove-orphans"]);
        let _ = self.compose(&[], &[], &["unpause", "stub-llm"]);
        let _ = self.compose(
            &[],
            &[],
            &[
                "--profile",
                sesh_core::layout::ON_DEMAND_PROFILE,
                "down",
                "-v",
                "--remove-orphans",
            ],
        );
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The doctor check `id` in `checks`: (status, detail).
pub(crate) fn check_of(checks: &Value, id: &str) -> (String, String) {
    let c = checks
        .as_array()
        .and_then(|a| a.iter().find(|c| c["id"] == id))
        .unwrap_or_else(|| panic!("no doctor check {id}: {checks}"));
    (
        c["status"].as_str().unwrap_or_default().to_string(),
        c["detail"].as_str().unwrap_or_default().to_string(),
    )
}

pub(crate) fn status_of(checks: &Value, id: &str) -> String {
    check_of(checks, id).0
}

/// A quarter of a second of silence as a WAV file (16 kHz, mono,
/// 16-bit): what stands for a recording (specs/095).
pub(crate) fn silence() -> Vec<u8> {
    const RATE: u32 = 16_000;
    let data = vec![0u8; (RATE / 4 * 2) as usize];
    let mut out = Vec::with_capacity(44 + data.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

/// A recording posted to `url` as a form's `file`, as the chat's Dictate
/// posts one: the status and the answer.
pub(crate) fn post_recording(url: &str, token: &str, bytes: &[u8]) -> (u16, Value) {
    const BOUNDARY: &str = "sesh-stack-test-form";
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"recording.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    let resp = agent()
        .post(url)
        .header("Authorization", &format!("Bearer {token}"))
        .header(
            "Content-Type",
            &format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .send(&body[..]);
    match resp {
        Ok(mut r) => {
            let status = r.status().as_u16();
            let text = r.body_mut().read_to_string().unwrap_or_default();
            (
                status,
                serde_json::from_str(&text).unwrap_or(Value::String(text)),
            )
        }
        Err(e) => (0, Value::String(e.to_string())),
    }
}

/// A JSON body posted to `url` whose answer is a file: the status, its
/// content type and how many bytes came.
pub(crate) fn post_for_file(url: &str, token: &str, body: Value) -> (u16, String, usize) {
    let resp = agent()
        .post(url)
        .header("Authorization", &format!("Bearer {token}"))
        .send_json(body);
    match resp {
        Ok(mut r) => {
            let status = r.status().as_u16();
            let kind = r
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_string();
            let bytes = r.body_mut().read_to_vec().map(|b| b.len()).unwrap_or(0);
            (status, kind, bytes)
        }
        Err(e) => (0, e.to_string(), 0),
    }
}

pub(crate) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .http_status_as_error(false)
        .build()
        .into()
}

pub(crate) fn call(
    method: &str,
    url: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (u16, Value) {
    let a = agent();
    let auth = token.map(|t| format!("Bearer {t}"));
    let resp = match (method, body) {
        ("GET", _) => {
            let mut r = a.get(url);
            if let Some(h) = &auth {
                r = r.header("Authorization", h);
            }
            r.call()
        }
        ("DELETE", _) => {
            let mut r = a.delete(url);
            if let Some(h) = &auth {
                r = r.header("Authorization", h);
            }
            r.call()
        }
        (_, b) => {
            let mut r = a.post(url);
            if let Some(h) = &auth {
                r = r.header("Authorization", h);
            }
            r.send_json(b.unwrap_or(json!({})))
        }
    };
    match resp {
        Ok(mut r) => {
            let status = r.status().as_u16();
            let text = r.body_mut().read_to_string().unwrap_or_default();
            (
                status,
                serde_json::from_str(&text).unwrap_or(Value::String(text)),
            )
        }
        Err(e) => (0, Value::String(e.to_string())),
    }
}

/// A GET's status, headers by name and body text.
pub(crate) fn fetch(url: &str) -> (u16, Vec<(String, String)>, String) {
    let mut r = agent()
        .get(url)
        .call()
        .unwrap_or_else(|e| panic!("{url}: {e}"));
    let headers = r
        .headers()
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("").to_string()))
        .collect();
    (
        r.status().as_u16(),
        headers,
        r.body_mut().read_to_string().unwrap_or_default(),
    )
}

pub(crate) fn header<'a>(headers: &'a [(String, String)], name: &str) -> &'a str {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
        .unwrap_or("")
}

/// A chat through the router with `key`.
pub(crate) fn chat(model: &str, key: &str) -> (u16, Value) {
    call(
        "POST",
        &format!("{ROUTER}/v1/chat/completions"),
        Some(key),
        Some(chat_body(model)),
    )
}

/// What `chat` asks: a short reply, so the check waits on the router and
/// the key, never on how long a real model chooses to talk.
pub(crate) fn chat_body(model: &str) -> Value {
    json!({"model": model, "max_tokens": 8,
        "messages": [{"role": "user", "content": "hi"}]})
}

pub(crate) fn signin(email: &str, password: &str) -> String {
    // Open WebUI limits sign-ins per account, and `sesh up` signs in too:
    // wait out the limit rather than fail.
    let mut tries = 0;
    let (s, body) = loop {
        let r = call(
            "POST",
            &format!("{WEBUI}/api/v1/auths/signin"),
            None,
            Some(json!({"email": email, "password": password})),
        );
        tries += 1;
        if r.0 != 429 || tries > 4 {
            break r;
        }
        std::thread::sleep(Duration::from_secs(60));
    };
    assert_eq!(s, 200, "sign-in failed: {body}");
    body["token"].as_str().expect("token").to_string()
}

/// A person's Open WebUI password in a stack test.
pub(crate) fn password_of(user: &str) -> String {
    format!("pw-{user}-sesh-stack")
}

impl Stack {
    /// The Open WebUI admin's session.
    pub(crate) fn webui_admin(&self) -> String {
        signin(
            &self.secret("WEBUI_ADMIN_EMAIL"),
            &self.secret("WEBUI_ADMIN_PASSWORD"),
        )
    }

    /// Each user's Open WebUI session: their account is made as the admin
    /// (as the operator does; sesh never makes accounts) and linked, with
    /// one `sesh up` (`env`) for those that weren't linked yet.
    pub(crate) fn people(&self, users: &[&str], env: &[(&str, &str)]) -> Vec<String> {
        let listed = self.sesh_ok(&["user", "list"]);
        let mut new = false;
        for user in users {
            let email = format!("{user}@sesh.test");
            if listed.contains(&email) {
                continue;
            }
            let (s, body) = call(
                "POST",
                &format!("{WEBUI}/api/v1/auths/add"),
                Some(&self.webui_admin()),
                Some(
                    json!({"name": user, "email": email, "password": password_of(user), "role": "user"}),
                ),
            );
            // (A kept stack's account may be there, unlinked.)
            assert!(
                s == 200 || body.to_string().contains("already registered"),
                "making {user}'s Open WebUI account: {body}"
            );
            self.sesh_ok(&["user", "link", user, "--email", &email]);
            new = true;
        }
        if new {
            self.up(env);
        }
        users
            .iter()
            .map(|u| signin(&format!("{u}@sesh.test"), &password_of(u)))
            .collect()
    }

    /// The Open WebUI account id `sesh up` found for `user`.
    pub(crate) fn webui_id(&self, user: &str) -> String {
        sesh_core::UsersFile::load(&self.dir.join("gateway"))
            .unwrap()
            .get(user)
            .and_then(|u| u.webui_id.clone())
            .unwrap_or_else(|| panic!("{user} isn't linked"))
    }

    /// Every notification on `user`'s topic so far, read as them.
    pub(crate) fn notifications(&self, user: &str) -> Vec<Value> {
        use base64::Engine;
        let key = format!("NTFY_PASSWORD_{}", user.to_ascii_uppercase());
        let basic = base64::engine::general_purpose::STANDARD
            .encode(format!("u-{user}:{}", self.secret(&key)));
        let mut r = agent()
            .get(&format!(
                "{NTFY}/{}/json?poll=1&since=all",
                self.user_topic(user)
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

    /// The newest ask, once its notification reached `user`'s topic: its
    /// card as their chat shows it (`<approvals>/c/core/ask/<grant>` and
    /// its secret), from the test stack's admin port. The notification
    /// opens the chat and carries nothing that could answer the ask
    /// (threat model F6).
    pub(crate) fn newest_ask(&self, user: &str, before: usize) -> Ask {
        let mut new = vec![];
        wait_until(30, "an ask reaches the person's topic", || {
            let all = self.notifications(user);
            new = all.get(before..).map(<[Value]>::to_vec).unwrap_or_default();
            !new.is_empty()
        });
        for m in &new {
            let url = m["actions"][0]["url"].as_str().unwrap_or("");
            assert!(
                !url.contains('#') && !url.contains("/c/core/"),
                "F6: an alert links the chat, never a card: {m}"
            );
        }
        let (st, v) = self.admin_call("POST", "/admin/test/asks", Some(json!({"owner": user})));
        assert_eq!(st, 200, "the person's pending asks: {v}");
        let card = v["cards"]
            .as_array()
            .and_then(|c| c.last())
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("no pending ask: {v}"));
        self.in_chat(user, card)
    }

    /// A card in `user`'s chat whose press counts only once their
    /// signed-in chat sends it: an ask's, or a service's confirmation's
    /// (ADR 0077 d1).
    pub(crate) fn in_chat(&self, user: &str, link: &str) -> Ask {
        Ask {
            card: Card::from_link(link),
            owner: user.to_string(),
            admin: self.secret("SESH_GATEWAY_ADMIN_TOKEN"),
        }
    }
}

/// An ask's (or a confirmation's) card in a person's chat. A press on it
/// decides nothing: it
/// gives the words to send in the person's signed-in chat, which the
/// test stack's admin port takes as Open WebUI's relay would (threat
/// model F6).
pub(crate) struct Ask {
    pub(crate) card: Card,
    owner: String,
    admin: String,
}

impl Ask {
    /// Presses `action` with `more` (the choices), then sends the words
    /// the card gave in the owner's chat: what the person sees, as the
    /// card's own answer did (`message`, and `replace.address` when the
    /// call now waits on another card).
    pub(crate) fn act(&self, action: &str, more: Value) -> (u16, Value) {
        let (st, v) = self.card.act(action, more);
        let Some(words) = v["chat"].as_str().filter(|_| st == 200) else {
            return (st, v);
        };
        let (st, a) = call(
            "POST",
            &format!("{ADMIN}/admin/test/answer"),
            Some(&self.admin),
            Some(json!({"owner": self.owner, "text": words})),
        );
        if st != 200 {
            return (st, a);
        }
        let mut out = json!({"message": a["said"]});
        if let Some(c) = a["card"].as_str() {
            out["replace"] = json!({"address": c});
        }
        (st, out)
    }
}

/// A card the gateway put up: its page and its secret (the fragment).
pub(crate) struct Card {
    pub(crate) page: String,
    pub(crate) secret: String,
}

impl Card {
    /// From a link `<page>#<secret>`; a relative one is on the approvals port.
    pub(crate) fn from_link(link: &str) -> Card {
        let (page, secret) = link.split_once('#').unwrap_or((link, ""));
        let page = match page.find("/c/") {
            Some(i) if !page.starts_with("http") => format!("{APPROVALS}{}", &page[i..]),
            _ => page.to_string(),
        };
        Card {
            page,
            secret: secret.to_string(),
        }
    }

    /// `POST <card>/act` with `action` and `more` (the choices).
    pub(crate) fn act(&self, action: &str, more: Value) -> (u16, Value) {
        let mut body = json!({"secret": self.secret, "action": action});
        if let (Some(b), Some(m)) = (body.as_object_mut(), more.as_object()) {
            b.extend(m.clone());
        }
        call("POST", &format!("{}/act", self.page), None, Some(body))
    }
}

/// A person's consent on the connect page at `link` (specs/039): the
/// `client` (its id and its secret) saved, Connect pressed, the window's
/// first address followed to the authority's, and the gateway's own way
/// back opened with the state, the fake authority's code and the
/// window's cookie (threat model F31). The authority's
/// page itself is skipped: it is inside the stack's network, and all it
/// does is send the browser back.
///
/// With no `client` the person typed theirs before, on another
/// feature's card (specs/042): typing one now is refused, and Connect
/// alone is pressed.
pub(crate) fn consent(link: &str, client: Option<(&str, &str)>) {
    let (page, secret) = link.split_once('#').expect("the page's secret");
    let origin = &page[..page.find("/p/").expect("a person's page")];
    let card = Card {
        page: page.to_string(),
        secret: secret.to_string(),
    };
    let (id, value) = client.unwrap_or(("another-client", "another-client-value"));
    let (st, v) = card.act("save", json!({"client_id": id, "client_secret": value}));
    match client {
        Some(_) => assert_eq!(st, 200, "saving the client: {v}"),
        None => assert_eq!(st, 409, "a client was asked for twice: {v}"),
    }
    let (st, v) = card.act("connect", json!({}));
    assert_eq!(st, 200, "pressing Connect: {v}");
    let go = v["leave"]["address"]
        .as_str()
        .unwrap_or_else(|| panic!("Connect opened no window: {v}"));
    let once: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .max_redirects(0)
        .build()
        .into();
    let r = once.get(&format!("{origin}{go}")).call().unwrap();
    let to = r
        .headers()
        .get("location")
        .and_then(|l| l.to_str().ok())
        .expect("the consent window goes to the authority");
    let cookie = grant_cookie(r.headers().get("set-cookie").and_then(|c| c.to_str().ok()));
    assert!(
        cookie.starts_with("sesh_grant="),
        "the window's cookie: {cookie}"
    );
    let state = to
        .split(['?', '&'])
        .find_map(|p| p.strip_prefix("state="))
        .expect("the consent's address carries a state");
    let mut r = once
        .get(&format!("{origin}/grant/back?state={state}&code=stub-code"))
        .header("cookie", &cookie)
        .call()
        .unwrap();
    let said = r.body_mut().read_to_string().unwrap_or_default();
    assert!(
        said.contains("is connected"),
        "the consent's way back: {said}"
    );
}

/// The consent's cookie, as the window's first address set it: sent back
/// with the authority's answer, as the browser would.
fn grant_cookie(set: Option<&str>) -> String {
    set.and_then(|c| c.split(';').next())
        .unwrap_or_default()
        .to_string()
}

/// The model ids Open WebUI lists for `token`'s user, sorted.
pub(crate) fn model_ids(token: &str) -> Vec<String> {
    let (s, body) = call("GET", &format!("{WEBUI}/api/models"), Some(token), None);
    assert_eq!(s, 200, "model list failed: {body}");
    let mut ids: Vec<String> = body["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap().to_string())
        .collect();
    ids.sort();
    ids
}

/// The name Open WebUI shows `token`'s user for the model with this id.
pub(crate) fn model_name(token: &str, id: &str) -> String {
    let (s, body) = call("GET", &format!("{WEBUI}/api/models"), Some(token), None);
    assert_eq!(s, 200, "model list failed: {body}");
    body["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == id)
        .and_then(|m| m["name"].as_str())
        .unwrap_or_else(|| panic!("no model {id}: {body}"))
        .to_string()
}

/// The ids of the models Open WebUI would offer `token`'s user to pick:
/// its list less the entries marked hidden (specs/052), as its model
/// selector and its choice of a default read it.
pub(crate) fn shown_model_ids(token: &str) -> Vec<String> {
    let (s, body) = call("GET", &format!("{WEBUI}/api/models"), Some(token), None);
    assert_eq!(s, 200, "model list failed: {body}");
    let mut ids: Vec<String> = body["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["info"]["meta"]["hidden"] != serde_json::json!(true))
        .map(|m| m["id"].as_str().unwrap().to_string())
        .collect();
    ids.sort();
    ids
}

/// One chat turn through Open WebUI; the assistant's text.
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

/// A streamed chat turn through Open WebUI; the raw event stream.
pub(crate) fn webui_stream(token: &str, model: &str, text: &str) -> String {
    let mut r = agent()
        .post(&format!("{WEBUI}/api/chat/completions"))
        .header("Authorization", &format!("Bearer {token}"))
        .send_json(json!({"model": model, "stream": true,
            "messages": [{"role": "user", "content": text}]}))
        .unwrap();
    r.body_mut().read_to_string().unwrap()
}

/// The text of a streamed reply, joined from its pieces.
pub(crate) fn streamed_text(stream: &str) -> String {
    stream
        .lines()
        .filter_map(|l| l.strip_prefix("data:"))
        .filter_map(|d| serde_json::from_str::<Value>(d.trim()).ok())
        .filter_map(|v| {
            v.pointer("/choices/0/delta/content")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .collect()
}

/// A JWT as Open WebUI signs its user header (HS256), for `sub`.
pub(crate) fn webui_jwt(secret: &str, sub: &str) -> String {
    use base64::Engine;
    use hmac::{Hmac, KeyInit, Mac};
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let h = b64.encode(json!({"alg": "HS256", "typ": "JWT"}).to_string());
    let p = b64.encode(json!({"sub": sub, "iat": now, "exp": now + 300}).to_string());
    let mut mac = <Hmac<sha2::Sha256> as KeyInit>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(format!("{h}.{p}").as_bytes());
    format!("{h}.{p}.{}", b64.encode(mac.finalize().into_bytes()))
}

impl Stack {
    /// A chat straight to the gateway's chat listener, from inside Open
    /// WebUI's container, as Open WebUI sends it: the agent's key and a
    /// signed user header for `sub`. (status, body or event stream).
    pub(crate) fn relay(&self, agent: &str, sub: &str, req: Value) -> (u16, String) {
        let key = self.secret(&format!(
            "AGENT_{}_API_KEY",
            agent.to_ascii_uppercase().replace('-', "_")
        ));
        let jwt = webui_jwt(&self.secret("WEBUI_JWT_SECRET"), sub);
        let req = req.to_string().replace('\'', "'\\''");
        let (_, out) = self.bash_in(
            "open-webui",
            &format!(
                "curl -sS -N --max-time 120 -w '\\n%{{http_code}}' -H 'Authorization: Bearer {key}' -H 'X-OpenWebUI-User-Jwt: {jwt}' -H 'Content-Type: application/json' -d '{req}' http://gateway-chat:7003/agent/{agent}/v1/chat/completions"
            ),
        );
        let (body, code) = out.trim_end().rsplit_once('\n').unwrap_or(("", out.trim()));
        (code.trim().parse().unwrap_or(0), body.to_string())
    }
}

/// Uploads a file to Open WebUI as `token`'s user, the way its interface
/// does (`POST /api/v1/files/`, multipart); the file's id.
pub(crate) fn upload(token: &str, name: &str, kind: &str, bytes: &[u8]) -> String {
    let boundary = "----sesh-stack";
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: {kind}\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let mut r = agent()
        .post(&format!("{WEBUI}/api/v1/files/"))
        .header("Authorization", &format!("Bearer {token}"))
        .header(
            "Content-Type",
            &format!("multipart/form-data; boundary={boundary}"),
        )
        .send(&body[..])
        .unwrap_or_else(|e| panic!("uploading {name}: {e}"));
    let text = r.body_mut().read_to_string().unwrap_or_default();
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    v["id"]
        .as_str()
        .unwrap_or_else(|| panic!("no id for {name}: {text}"))
        .to_string()
}

/// A message id Open WebUI's interface would make.
pub(crate) fn uuid(n: u32) -> String {
    format!("00000000-0000-4000-8000-{:012x}", n + std::process::id())
}

/// A new stored chat with `model`, opened by a message with `files`
/// attached (id, name, kind), as the interface sends it: the reply body.
pub(crate) fn chat_with_files(
    token: &str,
    model: &str,
    n: u32,
    text: &str,
    files: &[(&str, &str, &str)],
) -> Value {
    let items: Vec<Value> = files
        .iter()
        .map(|(id, name, kind)| {
            json!({"type": "file", "id": id, "url": id, "name": name,
                "content_type": kind, "status": "uploaded"})
        })
        .collect();
    let (s, body) = call(
        "POST",
        &format!("{WEBUI}/api/chat/completions"),
        Some(token),
        Some(
            json!({"model": model, "stream": false, "parent_id": null, "id": uuid(n * 2),
            "messages": [{"role": "user", "content": text}],
            "user_message": {"id": uuid(n * 2 + 1), "role": "user", "content": text, "files": items},
            "files": items}),
        ),
    );
    assert_eq!(s, 200, "chat with files via Open WebUI failed: {body}");
    body
}

/// A streamed turn in a new stored chat, sent to Open WebUI as its
/// interface sends one; the chat's id.
pub(crate) fn stored_stream(token: &str, model: &str, n: u32, text: &str) -> String {
    let body = json!({"model": model, "stream": true, "parent_id": null, "id": uuid(n * 2),
        "messages": [{"role": "user", "content": text}],
        "user_message": {"id": uuid(n * 2 + 1), "role": "user", "content": text}});
    let mut r = agent()
        .post(&format!("{WEBUI}/api/chat/completions"))
        .header("Authorization", &format!("Bearer {token}"))
        .send_json(&body)
        .unwrap_or_else(|e| panic!("a streamed chat via Open WebUI: {e}"));
    let out = r.body_mut().read_to_string().unwrap_or_default();
    // The chat whose history holds this turn's message (chats made in
    // the same second list in either order).
    let (_, chats) = call("GET", &format!("{WEBUI}/api/v1/chats/"), Some(token), None);
    let mine = uuid(n * 2 + 1);
    chats
        .as_array()
        .into_iter()
        .flatten()
        .take(10)
        .filter_map(|c| c["id"].as_str())
        .find(|id| {
            let (_, chat) = call(
                "GET",
                &format!("{WEBUI}/api/v1/chats/{id}"),
                Some(token),
                None,
            );
            !chat["chat"]["history"]["messages"][&mine].is_null()
        })
        .unwrap_or_else(|| panic!("no chat was stored: {chats} after {out}"))
        .to_string()
}

/// A message's text and the cards embedded under it.
pub(crate) type Message = (String, Vec<String>);

/// The id and messages, oldest first, of `token`'s chat with this title
/// (pinned or not).
pub(crate) fn chat_messages(token: &str, title: &str) -> Option<(String, Vec<Message>)> {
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

/// A minimal MCP client over Streamable HTTP, standing in for an agent.
pub(crate) struct Mcp {
    pub(crate) token: String,
    pub(crate) session: Option<String>,
    pub(crate) next_id: u64,
}

impl Mcp {
    /// POSTs one JSON-RPC message: the HTTP status and the reply (the last
    /// `data:` event of an SSE stream, or a JSON body).
    pub(crate) fn post(&mut self, body: Value) -> (u16, Option<Value>) {
        // An MCP client allows for a gated call's wait: a strict stack
        // waits the household's full 60 s.
        let client: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(300)))
            .http_status_as_error(false)
            .build()
            .into();
        let mut r = client
            .post(GATEWAY)
            .header("Authorization", &format!("Bearer {}", self.token))
            .header("Accept", "application/json, text/event-stream");
        if let Some(sid) = &self.session {
            r = r.header("Mcp-Session-Id", sid);
        }
        match r.send_json(body) {
            Ok(mut resp) => {
                let status = resp.status().as_u16();
                if let Some(sid) = resp.headers().get("mcp-session-id") {
                    self.session = Some(sid.to_str().unwrap().to_string());
                }
                let text = resp.body_mut().read_to_string().unwrap_or_default();
                let data: Vec<&str> = text
                    .lines()
                    .filter_map(|l| l.strip_prefix("data:"))
                    .map(str::trim)
                    .filter(|d| !d.is_empty())
                    .collect();
                let msg = data
                    .last()
                    .and_then(|d| serde_json::from_str(d).ok())
                    .or_else(|| serde_json::from_str(&text).ok());
                (status, msg)
            }
            Err(e) => panic!("MCP request failed: {e}"),
        }
    }

    pub(crate) fn connect(token: &str) -> Result<Mcp, u16> {
        let mut m = Mcp {
            token: token.to_string(),
            session: None,
            next_id: 1,
        };
        let (s, _) = m.post(json!({"jsonrpc": "2.0", "id": 0, "method": "initialize",
            "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": {"name": "sesh-stack-test", "version": "1"}}}));
        if s != 200 {
            return Err(s);
        }
        m.post(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        Ok(m)
    }

    /// Calls a tool; its text content.
    pub(crate) fn tool(&mut self, name: &str, args: Value) -> String {
        self.next_id += 1;
        let (s, msg) = self.post(json!({"jsonrpc": "2.0", "id": self.next_id,
            "method": "tools/call", "params": {"name": name, "arguments": args}}));
        assert_eq!(s, 200, "tools/call {name}: {msg:?}");
        let msg = msg.expect("a reply");
        msg["result"]["content"]
            .as_array()
            .unwrap_or_else(|| panic!("no content in {msg}"))
            .iter()
            .filter_map(|c| c["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The tools the gateway lists for this agent, by name.
    pub(crate) fn tools(&mut self) -> Vec<String> {
        let (_, listed) = self.post(json!({"jsonrpc": "2.0", "id": 99, "method": "tools/list"}));
        listed.expect("tools/list")["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect()
    }

    pub(crate) fn execute(&mut self, code: &str) -> String {
        self.tool("execute", json!({"code": code}))
    }
}

/// The first JSON object in a tool's reply, or its `result` when it has
/// one: what the action returned.
pub(crate) fn result_json(out: &str) -> Value {
    out.char_indices()
        .filter(|(_, c)| *c == '{')
        .find_map(|(i, _)| {
            serde_json::Deserializer::from_str(&out[i..])
                .into_iter::<Value>()
                .next()?
                .ok()
        })
        .map(|v| {
            if v["result"].is_object() {
                v["result"].clone()
            } else {
                v
            }
        })
        .unwrap_or(Value::Null)
}

/// Every file under `dir`.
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

/// Polls `f` every half second until it holds, for up to `secs` seconds:
/// for something that happens soon, instead of a fixed sleep. Panics
/// with `what` if it never does.
pub(crate) fn wait_until(secs: u64, what: &str, mut f: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(secs);
    while !f() {
        assert!(
            std::time::Instant::now() < deadline,
            "timed out after {secs} s: {what}"
        );
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// True if `text` holds a run of exactly 43 base64url characters: the
/// shape of a capability (32 random bytes, unpadded base64url).
pub(crate) fn has_capability_shape(text: &str) -> bool {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .any(|w| w.len() == 43)
}

pub(crate) fn non_loopback_ip() -> Option<String> {
    let out = Command::new("hostname").arg("-I").output().ok()?;
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .find(|ip| !ip.starts_with("127.") && ip.contains('.'))
        .map(str::to_string)
}

/// The operator's ntfy account's status polling the alert topic with `pw`.
pub(crate) fn operator_status(pw: &str) -> u16 {
    use base64::Engine;
    let basic = base64::engine::general_purpose::STANDARD.encode(format!("sesh_operator:{pw}"));
    agent()
        .get(&format!("{NTFY}/{}/json?poll=1", sesh_core::OPERATOR_TOPIC))
        .header("Authorization", &format!("Basic {basic}"))
        .call()
        .unwrap()
        .status()
        .as_u16()
}

/// Each running container of the stack, by service: its id changes when
/// the service is recreated.
pub(crate) fn containers() -> std::collections::BTreeMap<String, String> {
    let out = Command::new("docker")
        .args([
            "ps",
            "--filter",
            "label=com.docker.compose.project=sesh",
            "--format",
            "{{.Label \"com.docker.compose.service\"}} {{.ID}}",
        ])
        .output()
        .expect("docker ps");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.split_once(' '))
        .map(|(s, id)| (s.to_string(), id.to_string()))
        .collect()
}

/// Whether the stack tests rotate every secret (`SESH_STACK_ROTATIONS=all`,
/// which CI sets on pushes to main and on manual runs) or, by default
/// and on a pull request, one per way of applying a new value. The one
/// place the variable is read.
pub(crate) fn all_rotations() -> bool {
    std::env::var("SESH_STACK_ROTATIONS").as_deref() == Ok("all")
}

/// The first of `names` for each way of applying a value, in order.
pub(crate) fn short_set<'a>(names: &[&'a str], way: impl Fn(&str) -> String) -> Vec<&'a str> {
    let mut seen = std::collections::BTreeSet::new();
    names
        .iter()
        .copied()
        .filter(|n| seen.insert(way(n)))
        .collect()
}

impl Stack {
    /// L-OPS-022: `sesh secret rotate <name> --yes` with `env` as the
    /// group's own `sesh up` uses. It succeeds in under 2 minutes, the
    /// value changes, no value is printed, and only the secret's readers
    /// are recreated. The caller then checks its service still works.
    pub(crate) fn rotate(&self, env: &[(&str, &str)], name: &str) {
        let listed: Value =
            serde_json::from_str(&self.sesh_ok(&["secret", "list", "--json"])).unwrap();
        let row = listed
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"] == name)
            .unwrap_or_else(|| panic!("no secret {name}: {listed}"));
        let readers: Vec<String> = row["readers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_string())
            .collect();
        let before = containers();
        let old = self.secret_opt(name);
        let started = std::time::Instant::now();
        let out = self.sesh_env(env, &["secret", "rotate", name, "--yes"]);
        let took = started.elapsed();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "L-OPS-022: rotating {name}: {text}");
        assert!(text.contains(&format!("rotated {name}")), "{name}: {text}");
        assert!(
            took < Duration::from_secs(120),
            "L-OPS-022: {name} took {took:?}"
        );
        note(&format!("   rotated {name} in {} s", took.as_secs()));
        let new = self.secret_opt(name);
        assert_ne!(old, new, "L-OPS-022: {name} wasn't changed");
        for v in [&old, &new].into_iter().flatten() {
            assert!(
                !text.contains(v.as_str()),
                "L-SEC-032: {name}'s value was printed"
            );
        }
        let after = containers();
        for (svc, id) in &before {
            if after.get(svc).is_some_and(|now| now != id) {
                assert!(
                    readers.contains(svc),
                    "L-OPS-022: rotating {name} recreated {svc}, which doesn't read it"
                );
            }
        }
    }

    /// Rotates each of `names` in turn, then runs `check(name)`: the
    /// group's own proof that the service still works with the new value.
    /// `names` is the full set, which `every_rotatable_secret_is_rotated_in_the_full_set`
    /// reads; unless `all_rotations()`, only the first of each way of
    /// applying a value (`sesh secret list`'s `apply`) is rotated
    /// (`short_set`), so a way the table gains is never skipped.
    pub(crate) fn rotate_each(&self, env: &[(&str, &str)], names: &[&str], check: impl Fn(&str)) {
        // Settle the stack first: a rotation runs `sesh up`, which would
        // also apply any change the test made before, and L-OPS-022
        // counts only the secret's readers.
        self.up(env);
        // An agent's keys are named by its id, made by `sesh agent add`:
        // `AGENT_<sam-agent>_API_KEY` names the agent added as sam-agent.
        let resolved: Vec<String> = names.iter().map(|n| agent_key_name(n)).collect();
        let names: Vec<&str> = resolved.iter().map(String::as_str).collect();
        let names = names.as_slice();
        let chosen = if all_rotations() {
            names.to_vec()
        } else {
            let listed: Value =
                serde_json::from_str(&self.sesh_ok(&["secret", "list", "--json"])).unwrap();
            let way = |name: &str| {
                listed
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|r| r["name"] == name)
                    .and_then(|r| r["apply"].as_str())
                    .unwrap_or_else(|| panic!("no secret {name}: {listed}"))
                    .to_string()
            };
            short_set(names, way)
        };
        note(&format!(
            "   rotating {} of {} ({})",
            chosen.len(),
            names.len(),
            if all_rotations() {
                "all"
            } else {
                "one per way of applying; SESH_STACK_ROTATIONS=all for every one"
            }
        ));
        for name in chosen {
            self.rotate(env, name);
            check(name);
        }
    }

    /// L-SEC-007: no secret value in any container's logs. Setup-only
    /// values are ids and an email (Infisical logs its own ids).
    pub(crate) fn assert_no_secret_in_logs(&self) {
        let listed: Value =
            serde_json::from_str(&self.sesh_ok(&["secret", "list", "--json"])).unwrap();
        let setup_only: Vec<&str> = listed
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["class"] == "setup only")
            .map(|r| r["name"].as_str().unwrap())
            .collect();
        let logs = self.all_logs();
        assert!(logs.len() > 1000, "the logs were read");
        for (k, v) in self.secret_values() {
            if v.len() >= 16 && !setup_only.contains(&k.as_str()) {
                assert!(
                    !logs.contains(&v),
                    "L-SEC-007: {k}'s value is in the services' logs"
                );
            }
        }
    }

    /// L-SEC-008: no secret value in any file under the data directory
    /// but `secrets.env`, its backups and the files that hand an agent's
    /// runtime its own credentials (`agents/<agent>.env`, as `sesh up`
    /// writes them, ADR 0027), which must be the operator's alone (0600).
    pub(crate) fn assert_no_secret_in_files(&self) {
        let secrets = self.secret_values();
        let mut read = 0;
        for f in walk(&self.dir) {
            let rel = f
                .strip_prefix(&self.dir)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            if rel == "secrets.env" || rel.starts_with("backups/") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&f) else {
                continue;
            };
            read += 1;
            let carrier = rel.starts_with("agents/") && rel.ends_with(".env");
            if carrier {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let mode = std::fs::metadata(&f).unwrap().permissions().mode();
                    assert_eq!(mode & 0o077, 0, "L-SEC-008: {rel} is readable by others");
                }
                continue;
            }
            for (k, v) in &secrets {
                assert!(!text.contains(v), "L-SEC-008: {k}'s value is in {rel}");
            }
        }
        assert!(read > 5, "the data directory's files were read");
    }
}

/// L-SEC-032: none of `outputs` (what sesh printed) holds a secret value.
pub(crate) fn assert_printed_no_secret(stack: &Stack, outputs: &[String]) {
    assert_printed_no_secret_but(stack, outputs, &[]);
}

/// L-SEC-032, for output that names `shown` on purpose: keys of
/// `secrets.env` whose values are an address, not a secret. Every other
/// value is refused as before.
pub(crate) fn assert_printed_no_secret_but(stack: &Stack, outputs: &[String], shown: &[&str]) {
    for (k, v) in stack.secret_values() {
        if shown.contains(&k.as_str()) {
            continue;
        }
        for o in outputs {
            assert!(!o.contains(&v), "L-SEC-032: sesh printed {k}'s value");
        }
    }
}

/// The id of `sesh-gateway:dev`, as `sesh` resolves it (specs/073 US6).
pub(crate) fn gateway_image_id() -> String {
    let out = Command::new("docker")
        .args([
            "image",
            "inspect",
            "--format",
            "{{.Id}}",
            "sesh-gateway:dev",
        ])
        .output()
        .expect("run docker image inspect");
    let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
    assert!(id.starts_with("sha256:"), "no sesh-gateway:dev image: {id}");
    id
}
