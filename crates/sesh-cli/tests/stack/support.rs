use super::*;

pub(crate) const WEBUI: &str = "http://127.0.0.1:3000";
pub(crate) const ROUTER: &str = "http://127.0.0.1:4000";

pub(crate) struct Stack {
    pub(crate) dir: PathBuf,
}

impl Stack {
    /// A stack test's own data directory, named after the test and this
    /// process: `sesh-<name>-<pid>` under the temporary directory.
    pub(crate) fn new(name: &str) -> Stack {
        Stack {
            dir: std::env::temp_dir().join(format!("sesh-{name}-{}", std::process::id())),
        }
    }

    pub(crate) fn sesh(&self, args: &[&str]) -> Output {
        self.sesh_env(&[], args)
    }

    /// `sesh` with extra environment (e.g. `STUB_SCRIPT` for `sesh up`).
    pub(crate) fn sesh_env(&self, env: &[(&str, &str)], args: &[&str]) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_sesh"));
        c.args(args).env("SESH_DATA_DIR", &self.dir);
        for (k, v) in env {
            c.env(k, v);
        }
        c.output().expect("run sesh")
    }

    pub(crate) fn sesh_ok(&self, args: &[&str]) -> String {
        let out = self.sesh(args);
        assert!(
            out.status.success(),
            "sesh {args:?} failed: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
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
        // The testing relaxations, unless the stack is strict (specs/013).
        if c.join("compose.relax.yaml").exists() {
            cmd.arg("-f").arg(c.join("compose.relax.yaml"));
        }
        if c.join("generated.yaml").exists() {
            cmd.arg("-f").arg(c.join("generated.yaml"));
        }
        for f in extra_files {
            cmd.arg("-f").arg(f);
        }
        cmd.env("SESH_DATA_DIR", &self.dir)
            .env("SESH_WEBUI_PORT", "3000")
            .env("SESH_ROUTER_PORT", "4000")
            // What `sesh up` passes for the default approvals address
            // (specs/018); only interpolated here, never recreated.
            .env(
                "SESH_WEBUI_CSP",
                "img-src 'self' data: blob:; media-src 'self' data: blob:; frame-src 'self' http://127.0.0.1:7002; object-src 'none'",
            );
        for (k, v) in env {
            cmd.env(k, v);
        }
        cmd
    }

    pub(crate) fn secret(&self, key: &str) -> String {
        let text = std::fs::read_to_string(self.dir.join("secrets.env")).unwrap();
        text.lines()
            .find_map(|l| l.strip_prefix(&format!("{key}=")))
            .unwrap_or_else(|| panic!("{key} missing from secrets.env"))
            .to_string()
    }

    pub(crate) fn doctor(&self) -> (bool, Value) {
        let out = self.sesh(&["doctor", "--json"]);
        let checks = serde_json::from_slice(&out.stdout).expect("doctor --json output");
        (out.status.success(), checks)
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
        // The stack is gone once this returns, so show its logs on failure.
        if std::thread::panicking() {
            let out = self.compose(&[], &[], &["logs", "--no-color", "--tail", "100"]);
            eprintln!(
                "---- stack logs ----\n{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
        }
        // The eval project (feature 003), if a failure left it behind.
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
        let _ = self.compose(&[], &[], &["down", "-v", "--remove-orphans"]);
    }
}

pub(crate) fn status_of(checks: &Value, id: &str) -> String {
    checks
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .map(|c| c["status"].as_str().unwrap().to_string())
        .unwrap_or_else(|| panic!("no check {id}"))
}

pub(crate) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .http_status_as_error(false)
        .build()
        .into()
}

/// An approval page's text (HTML, unescaped for `&quot;`), from the link's
/// page part.
pub(crate) fn page_text(page: &str) -> String {
    let mut r = agent().get(page).call().unwrap();
    r.body_mut()
        .read_to_string()
        .unwrap()
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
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

pub(crate) fn chat(model: &str, key: &str) -> (u16, Value) {
    call(
        "POST",
        &format!("{ROUTER}/v1/chat/completions"),
        Some(key),
        Some(json!({"model": model, "messages": [{"role": "user", "content": "hi"}]})),
    )
}

pub(crate) fn signin(email: &str, password: &str) -> String {
    // Open WebUI limits sign-ins per account, and `sesh up` signs in too
    // (specs/016): wait out the limit rather than fail.
    let mut tries = 0;
    let (s, body) = loop {
        let r = call(
            "POST",
            &format!("{WEBUI}/api/v1/auths/signin"),
            None,
            Some(json!({"email": email, "password": password})),
        );
        tries += 1;
        // Every attempt counts in its 3-minute window of 1-minute buckets.
        if r.0 != 429 || tries > 4 {
            break r;
        }
        std::thread::sleep(Duration::from_secs(60));
    };
    assert_eq!(s, 200, "sign-in failed: {body}");
    body["token"].as_str().expect("token").to_string()
}

impl Stack {
    /// The Open WebUI admin's session.
    pub(crate) fn webui_admin(&self) -> String {
        signin(
            &self.secret("WEBUI_ADMIN_EMAIL"),
            &self.secret("WEBUI_ADMIN_PASSWORD"),
        )
    }

    /// Makes `user`'s Open WebUI account as the admin (as the operator
    /// does in Open WebUI; sesh never makes accounts), links the user to
    /// it, and runs `sesh up` with `env` so the link is found (specs/016).
    /// Returns the user's session.
    pub(crate) fn chat_user(&self, user: &str, env: &[(&str, &str)]) -> String {
        self.chat_users(&[user], env).remove(0)
    }

    /// [`Stack::chat_user`] for several users, with one `sesh up`.
    pub(crate) fn chat_users(&self, users: &[&str], env: &[(&str, &str)]) -> Vec<String> {
        let admin = self.webui_admin();
        let mut logins = vec![];
        for user in users {
            let email = format!("{user}@sesh.test");
            let password = format!("pw-{user}-{}", std::process::id());
            let (s, body) = call(
                "POST",
                &format!("{WEBUI}/api/v1/auths/add"),
                Some(&admin),
                Some(json!({"name": user, "email": email, "password": password, "role": "user"})),
            );
            assert_eq!(s, 200, "making {user}'s Open WebUI account: {body}");
            self.sesh_ok(&["user", "link", user, "--email", &email]);
            logins.push((email, password));
        }
        let up = self.sesh_env(env, &["up"]);
        assert!(
            up.status.success(),
            "sesh up after linking {users:?}: {}",
            String::from_utf8_lossy(&up.stderr)
        );
        logins.iter().map(|(e, p)| signin(e, p)).collect()
    }

    /// The Open WebUI account id `sesh up` found for `user`.
    pub(crate) fn webui_id(&self, user: &str) -> String {
        sesh_core::UsersFile::load(&self.dir.join("gateway"))
            .unwrap()
            .get(user)
            .and_then(|u| u.webui_id.clone())
            .unwrap_or_else(|| panic!("{user} isn't linked"))
    }
}

pub(crate) fn model_ids(token: &str) -> Vec<String> {
    let (s, body) = call("GET", &format!("{WEBUI}/api/models"), Some(token), None);
    assert_eq!(s, 200, "model list failed: {body}");
    body["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap().to_string())
        .collect()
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

pub(crate) fn non_loopback_ip() -> Option<String> {
    let out = Command::new("hostname").arg("-I").output().ok()?;
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .find(|ip| !ip.starts_with("127.") && ip.contains('.'))
        .map(str::to_string)
}

/// Polls `f` every half second until it holds, for up to `secs` seconds:
/// for a stack test waiting on something that happens soon, instead of a
/// fixed sleep. Panics with `what` if it never does.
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
