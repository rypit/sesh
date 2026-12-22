//! `sesh setup` (specs/048, ADR 0049): the guided way to an install. It
//! checks prerequisites, asks what is missing, shows the plan, and on
//! the operator's yes does what `sesh init`, `sesh user add` and `sesh
//! agent add` do, by calling what they call; `main` then starts the
//! stack and runs the doctor. It holds no rule about what a valid
//! install is, and [`plan`] writes nothing.
//!
//! Questions and answers are lines (plan D1): it works over SSH and with
//! piped answers.

pub mod banner;
pub mod probe;

use crate::agent;
use crate::config::{self, Config};
use crate::gateway_image::{self, Served};
use crate::host::compose::{Compose, Engine};
use crate::host::http::Http;
use crate::init::{self, InitOptions};
use crate::secrets;
use crate::user;
use anyhow::Result;
use probe::{Listed, Model};
use std::io::{BufRead, Write};
use std::path::Path;

/// The oldest Docker Engine sesh's Compose files work with: 28.0 gave
/// internal networks the `isolated` gateway mode, so a container on one has
/// no address on the host's side to reach (ADR 0052; their health checks'
/// `start_interval` needs 25.0).
pub const MINIMUM_ENGINE: u32 = 28;

/// Parts of a name that mark an embedding model, for the answer
/// offered on Enter (plan D4).
const EMBEDDING_NAMES: [&str; 5] = ["embed", "bge", "e5-", "gte-", "minilm"];

/// A missing prerequisite: exit code 3 (contracts/cli.md).
#[derive(Debug)]
pub struct Prerequisite(pub String);

impl std::fmt::Display for Prerequisite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Prerequisite {}

/// Whether an engine version is older than `MINIMUM_ENGINE`; one that
/// doesn't parse is let through (Docker itself then says what's wrong).
pub fn too_old(version: &str) -> bool {
    version
        .split('.')
        .next()
        .and_then(|m| m.trim().parse::<u32>().ok())
        .is_some_and(|m| m < MINIMUM_ENGINE)
}

/// What must be there before the first question (FR-002): Docker, new
/// enough, and the gateway image, which says what features it serves.
pub fn prerequisites(compose: &dyn Compose) -> std::result::Result<Served, Prerequisite> {
    match compose.engine() {
        Engine::Missing => {
            return Err(Prerequisite(format!(
                "Docker isn't installed (no `docker` command was found). Install Docker Desktop or OrbStack, or Docker Engine {MINIMUM_ENGINE} or later with the Compose plugin, then run `sesh setup` again."
            )));
        }
        Engine::Stopped => {
            return Err(Prerequisite(
                "Docker is installed but isn't answering. Start it (open Docker Desktop or OrbStack, or `sudo systemctl start docker`), then run `sesh setup` again.".into(),
            ));
        }
        Engine::Version(v) => {
            if too_old(&v) {
                return Err(Prerequisite(format!(
                    "Docker Engine {v} is too old: sesh needs {MINIMUM_ENGINE} or later, for networks with no address on the host's side (a current Docker Desktop or OrbStack). Update Docker, then run `sesh setup` again."
                )));
            }
        }
    }
    gateway_image::features(compose).map_err(|e| {
        Prerequisite(format!(
            "sesh's images aren't built yet ({e}). In the sesh checkout run `make images`, then `sesh setup` again."
        ))
    })
}

/// The terminal, as lines in and text out.
pub struct Io<'a> {
    pub input: &'a mut dyn BufRead,
    pub out: &'a mut dyn Write,
}

impl Io<'_> {
    pub fn say(&mut self, line: &str) -> Result<()> {
        writeln!(self.out, "{line}")?;
        Ok(())
    }

    /// One answer: the line typed, or `default` on Enter. Input that
    /// ends where an answer is needed stops setup, with nothing written
    /// (every question comes before the first write).
    fn ask(&mut self, question: &str, default: Option<&str>) -> Result<String> {
        loop {
            match default {
                Some(d) => write!(self.out, "{question} [{d}]: ")?,
                None => write!(self.out, "{question}: ")?,
            }
            self.out.flush()?;
            let mut line = String::new();
            if self.input.read_line(&mut line)? == 0 {
                writeln!(self.out)?;
                return Err(secrets::refuse(format!(
                    "setup stopped: no answer to \"{question}\". Nothing was written; run `sesh setup` again."
                )));
            }
            let answer = line.trim();
            if !answer.is_empty() {
                return Ok(answer.to_string());
            }
            if let Some(d) = default {
                return Ok(d.to_string());
            }
        }
    }

    /// [`Io::ask`] until `check` takes the answer; its `Err` is said.
    fn ask_checked<T>(
        &mut self,
        question: &str,
        default: Option<&str>,
        check: impl Fn(&str) -> std::result::Result<T, String>,
    ) -> Result<T> {
        loop {
            match check(&self.ask(question, default)?) {
                Ok(v) => return Ok(v),
                Err(why) => self.say(&format!("  {why}"))?,
            }
        }
    }
}

#[derive(Debug, Default)]
pub struct Options {
    /// Use the stub model server (development and CI).
    pub stub: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub name: String,
    pub email: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstAgent {
    /// What its owner calls it.
    pub name: String,
    pub owner: String,
    pub features: Vec<String>,
}

/// What setup will write. `None`, and `init` without answers, is "kept".
#[derive(Debug, Default)]
pub struct Plan {
    /// What `init::run` is given: the answers, or nothing to change.
    pub init: InitOptions,
    /// Whether `init` holds answers.
    pub configures: bool,
    pub person: Option<Person>,
    pub agent: Option<FirstAgent>,
    /// What is there already and stays, in words.
    pub kept: Vec<String>,
}

impl Plan {
    /// Whether there is anything to write, and so a yes to ask for.
    pub fn writes(&self) -> bool {
        self.configures || self.person.is_some() || self.agent.is_some()
    }

    /// The plan, for the operator to read before the yes (FR-004). It
    /// names a key's variable, never a value.
    pub fn lines(&self, dir: &Path) -> Vec<String> {
        let mut out = vec![
            String::new(),
            format!("This is what will be set up, in {}:", dir.display()),
        ];
        let o = &self.init;
        if o.stub {
            out.push("  models: the stub model server (no real model)".into());
        } else if self.configures {
            let s = |v: &Option<String>| v.clone().unwrap_or_default();
            let n = |v: Option<u32>| v.map(|n| n.to_string()).unwrap_or_default();
            out.push(format!("  inference server: {}", s(&o.inference_url)));
            if let Some(k) = &o.api_key_env {
                out.push(format!(
                    "    its key: read from ${k} when the stack starts (never written)"
                ));
            }
            out.push(format!(
                "  chat model: {} ({} tokens)",
                s(&o.model),
                n(o.context)
            ));
            out.push(format!(
                "  embedding model: {} ({} tokens, vectors of {})",
                s(&o.embed_model),
                n(o.embed_context),
                n(o.embed_dimensions)
            ));
            out.push(format!(
                "  reranking model: {} ({} tokens)",
                s(&o.rerank_model),
                n(o.rerank_context)
            ));
        }
        if let Some(p) = &self.person {
            out.push(format!("  person: {} <{}>", p.name, p.email));
        }
        if let Some(a) = &self.agent {
            out.push(format!(
                "  agent: {} for {}, using {}",
                a.name,
                a.owner,
                a.features.join(", ")
            ));
        }
        for k in &self.kept {
            out.push(format!("  kept: {k}"));
        }
        out
    }
}

fn tokens(answer: &str) -> std::result::Result<u32, String> {
    let n: u64 = answer
        .replace([',', '_'], "")
        .parse()
        .map_err(|_| "a number of tokens, such as 32768".to_string())?;
    if !probe::CONTEXT_RANGE.contains(&n) {
        return Err("between 256 and 4,000,000 tokens".into());
    }
    Ok(n as u32)
}

fn env_name(answer: &str) -> std::result::Result<String, String> {
    if answer
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        Ok(answer.to_string())
    } else {
        Err("the variable's name, such as INFERENCE_API_KEY, not the key itself".into())
    }
}

/// The one listed model whose id `is` picks, as the answer on Enter.
fn only(models: &[Model], is: impl Fn(&str) -> bool) -> Option<String> {
    let mut hits = models.iter().filter(|m| is(&m.id.to_lowercase()));
    match (hits.next(), hits.next()) {
        (Some(m), None) => Some(m.id.clone()),
        _ => None,
    }
}

fn choose(io: &mut Io, what: &str, models: &[Model], default: Option<String>) -> Result<String> {
    if models.is_empty() {
        return io.ask_checked(&format!("The {what}'s name on the server"), None, |a| {
            Ok(a.to_string())
        });
    }
    io.ask_checked(
        &format!("The {what} (a number or a name)"),
        default.as_deref(),
        |a| {
            if let Ok(n) = a.parse::<usize>()
                && (1..=models.len()).contains(&n)
            {
                return Ok(models[n - 1].id.clone());
            }
            models
                .iter()
                .find(|m| m.id == a)
                .map(|m| m.id.clone())
                .ok_or_else(|| format!("{a:?} isn't one of the server's models"))
        },
    )
}

fn context(io: &mut Io, model: &str, models: &[Model]) -> Result<u32> {
    let hint = models
        .iter()
        .find(|m| m.id == model)
        .and_then(|m| m.context)
        .map(|n| n.to_string());
    let question = match &hint {
        Some(_) => format!(
            "How many tokens {model} takes in one call (the server's own figure is offered)"
        ),
        None => format!(
            "How many tokens {model} takes in one call (its context limit, from its model card or the server's settings)"
        ),
    };
    io.ask_checked(&question, hint.as_deref(), tokens)
}

/// The inference questions (FR-005 to FR-007).
fn inference(
    io: &mut Io,
    http: &dyn Http,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<InitOptions> {
    io.say("")?;
    io.say("Models. sesh needs a chat model, an embedding model and a reranking model on a server that speaks the OpenAI-compatible API (Ollama, llama.cpp, vLLM, oMLX and others).")?;
    let (url, key_env, key, models) = 'server: loop {
        let url = io.ask_checked(
            "Its address, such as http://localhost:11434/v1",
            None,
            |a| {
                let a = a.trim_end_matches('/');
                if a.starts_with("http://") || a.starts_with("https://") {
                    Ok(a.to_string())
                } else {
                    Err("an address that starts with http:// or https://".into())
                }
            },
        )?;
        let asked = probe::for_host(&url);
        let (mut key_env, mut key): (Option<String>, Option<String>) = (None, None);
        loop {
            match probe::models(http, &asked, key.as_deref()) {
                Listed::Models(m) => break 'server (url, key_env, key, m),
                Listed::Failed(why) => {
                    io.say(&format!("  {why}"))?;
                    continue 'server;
                }
                Listed::WantsKey => {
                    io.say(match &key_env {
                        None => "  The server wants a key. sesh never stores it: put it in an environment variable and name the variable here.",
                        Some(_) => "  The server refused that key.",
                    })?;
                    let name = io.ask_checked(
                        "The variable that holds the key",
                        None,
                        |a| {
                            let name = env_name(a)?;
                            match env(&name) {
                                Some(v) if !v.is_empty() => Ok(name),
                                _ => Err(format!(
                                    "${name} isn't set in this terminal; stop here (Ctrl-C), `export {name}=…`, and run `sesh setup` again, or name another"
                                )),
                            }
                        },
                    )?;
                    key = env(&name);
                    key_env = Some(name);
                }
            }
        }
    };
    if models.is_empty() {
        io.say("  The server lists no models, so type each one's name.")?;
    } else {
        io.say("  The server has:")?;
        for (i, m) in models.iter().enumerate() {
            io.say(&format!("    {}. {}", i + 1, m.id))?;
        }
    }
    // Only for the answer offered on Enter: a guess from the name, which
    // the operator sees and can replace.
    let is_rerank = |id: &str| id.contains("rerank");
    let is_embed =
        |id: &str| !is_rerank(id) && EMBEDDING_NAMES.iter().any(|part| id.contains(part));
    let chat = choose(
        io,
        "chat model",
        &models,
        only(&models, |id| !is_embed(id) && !is_rerank(id)),
    )?;
    let embed = choose(io, "embedding model", &models, only(&models, is_embed))?;
    let rerank = choose(io, "reranking model", &models, only(&models, is_rerank))?;

    let asked = probe::for_host(&url);
    let dimensions = match probe::vector_size(http, &asked, key.as_deref(), &embed) {
        Ok(n) => {
            io.say(&format!(
                "  {embed} makes vectors of {n} numbers (measured)."
            ))?;
            n
        }
        Err(why) => {
            io.say(&format!("  The vector size couldn't be measured: {why}."))?;
            io.ask_checked(
                &format!("{embed}'s vector size (from its model card)"),
                None,
                |a| match a.parse::<usize>() {
                    Ok(n) if probe::DIMENSIONS_RANGE.contains(&n) => Ok(n as u32),
                    _ => Err("a number, such as 1024".into()),
                },
            )?
        }
    };
    let chat_context = context(io, &chat, &models)?;
    let embed_context = context(io, &embed, &models)?;
    let rerank_context = context(io, &rerank, &models)?;

    let written = probe::for_stack(&url);
    if written != url {
        io.say(&format!(
            "  The stack runs in containers, where this machine is {}: writing {written}.",
            probe::HOST_FROM_STACK
        ))?;
    }
    Ok(InitOptions {
        inference_url: Some(written),
        model: Some(chat),
        context: Some(chat_context),
        embed_model: Some(embed),
        embed_dimensions: Some(dimensions),
        embed_context: Some(embed_context),
        rerank_model: Some(rerank),
        rerank_context: Some(rerank_context),
        api_key_env: key_env,
        ..Default::default()
    })
}

/// The features offered on Enter (FR-008): those the gateway serves
/// that need no account of the person's connected first.
pub fn default_features(served: &Served) -> Vec<String> {
    served
        .features
        .iter()
        .filter(|f| !served.grants.contains(f))
        .cloned()
        .collect()
}

fn features(io: &mut Io, served: &Served) -> Result<Vec<String>> {
    let offered = default_features(served);
    io.say(&format!("  It can use: {}.", served.features.join(", ")))?;
    if !served.grants.is_empty() {
        io.say(&format!(
            "  ({} each need the person to connect an account, so they aren't in the answer offered.)",
            served.grants.join(", ")
        ))?;
    }
    // specs/107: the install profiles, each with what it adds.
    let mut before: Vec<String> = vec![];
    for (i, (name, fs)) in served.profiles.iter().enumerate() {
        let adds: Vec<&str> = fs
            .iter()
            .filter(|f| !before.contains(f))
            .map(String::as_str)
            .collect();
        let verb = if i == 0 { "" } else { " adds" };
        io.say(&format!("  {name}{verb}: {}", adds.join(", ")))?;
        before = fs.clone();
    }
    io.ask_checked(
        "What it may use (a profile, names with commas, or `all`)",
        Some(&offered.join(",")),
        |a| {
            if a == "all" {
                return Ok(served.features.clone());
            }
            if let Some(fs) = served.profile(a) {
                return Ok(fs.to_vec());
            }
            let mut out: Vec<String> = vec![];
            for f in a.split(',').map(str::trim).filter(|f| !f.is_empty()) {
                if !served.features.iter().any(|s| s == f) {
                    return Err(format!("the gateway serves no feature {f:?}"));
                }
                if !out.iter().any(|o| o == f) {
                    out.push(f.to_string());
                }
            }
            if out.is_empty() {
                return Err("at least one feature".into());
            }
            Ok(out)
        },
    )
}

/// Asks what is missing and returns what to write. Writes nothing.
/// `env` reads an environment variable (the inference server's key).
pub fn plan(
    dir: &Path,
    io: &mut Io,
    http: &dyn Http,
    served: &Served,
    opts: &Options,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<Plan> {
    let mut plan = Plan::default();
    let has_config = dir.join(config::FILE_NAME).exists();
    let complete = has_config && Config::load(dir)?.missing_inference().is_empty();

    if complete {
        plan.kept
            .push("the inference configuration in sesh.toml (`sesh init` changes it)".into());
    } else if opts.stub {
        plan.configures = true;
        plan.init.stub = true;
    } else {
        plan.configures = true;
        plan.init = inference(io, http, env)?;
    }

    let users = user::load(dir)?;
    if users.users.is_empty() {
        io.say("")?;
        io.say("The first person. Each person signs in to the chat with their own account and has their own agents.")?;
        let suggested = env("USER")
            .map(|u| u.to_lowercase())
            .filter(|u| sesh_core::valid_user_name(u));
        let name = io.ask_checked(
            "A short name for them (a-z, 0-9 and -)",
            suggested.as_deref(),
            |a| {
                if sesh_core::valid_user_name(a) {
                    Ok(a.to_string())
                } else {
                    Err(format!(
                        "a-z, 0-9 and -, starting with a letter, up to 32 characters, and not {}",
                        sesh_core::RESERVED_USER_NAMES.join(" or ")
                    ))
                }
            },
        )?;
        let email = io.ask_checked(
            "Their email, which is their sign-in to the chat",
            None,
            |a| sesh_core::normalize_email(a).ok_or_else(|| "an email address".to_string()),
        )?;
        plan.person = Some(Person { name, email });
    } else {
        let names: Vec<&str> = users.users.iter().map(|u| u.name.as_str()).collect();
        plan.kept.push(format!("the people ({})", names.join(", ")));
    }

    let agents = agent::load(dir)?;
    if agents.agents.is_empty() {
        io.say("")?;
        io.say("Their agent.")?;
        let owner = match (&plan.person, users.users.as_slice()) {
            (Some(p), _) => p.name.clone(),
            (None, [one]) => one.name.clone(),
            (None, many) => io.ask_checked("Whose agent it is", Some(&many[0].name), |a| {
                many.iter()
                    .find(|u| u.name == a)
                    .map(|u| u.name.clone())
                    .ok_or_else(|| format!("{a:?} isn't one of the people"))
            })?,
        };
        let max = sesh_core::IdentitySettings::default().name_max_chars;
        let name = io.ask_checked(
            "What they call it (any name on one line)",
            Some(sesh_core::DEFAULT_AGENT_NAME),
            |a| {
                if sesh_core::valid_agent_name(a, max) {
                    Ok(a.to_string())
                } else {
                    Err(format!("1 to {max} characters on one line"))
                }
            },
        )?;
        let features = features(io, served)?;
        plan.agent = Some(FirstAgent {
            name,
            owner,
            features,
        });
    } else {
        let names: Vec<String> = agents.agents.iter().map(agent::reference).collect();
        plan.kept.push(format!("the agents ({})", names.join(", ")));
    }
    Ok(plan)
}

/// The yes before anything is written (FR-004).
pub fn confirm(io: &mut Io) -> Result<()> {
    let yes = io.ask_checked("Set this up now? (yes or no)", Some("yes"), |a| {
        match a.to_lowercase().as_str() {
            "y" | "yes" => Ok(true),
            "n" | "no" => Ok(false),
            _ => Err("yes or no".into()),
        }
    })?;
    if yes {
        Ok(())
    } else {
        Err(secrets::refuse(
            "setup stopped at your no. Nothing was written.",
        ))
    }
}

/// Writes the plan, through what `sesh init`, `sesh user add` and `sesh
/// agent add` use (FR-003). Returns lines to print (never a secret).
pub fn apply(dir: &Path, plan: &Plan, served: &Served) -> Result<Vec<String>> {
    let mut out = vec![];
    // Always: it also makes any key the install lacks, and is idempotent.
    let report = init::run(dir, &plan.init)?;
    if report != ["nothing to change"] {
        out.push(format!(
            "wrote the configuration and the install's own keys in {} (values not shown)",
            dir.display()
        ));
    }
    if let Some(p) = &plan.person {
        user::add(dir, &p.name, Some(&p.email))?;
        out.push(format!("added {}", p.name));
    }
    if let Some(a) = &plan.agent {
        agent::add_with(
            dir,
            &a.name,
            &a.features,
            served,
            &a.owner,
            Some(crate::runtime::NAME),
            &agent::Identity::default(),
        )?;
        out.push(format!("added {}'s agent {}", a.owner, a.name));
    }
    Ok(out)
}

/// The last lines (FR-010): where the chat is, who signs in, where the
/// password is kept (never the password), and what comes next.
pub fn closing(dir: &Path) -> Result<Vec<String>> {
    let config = Config::load(dir)?;
    let secrets = secrets::Secrets::load(dir)?;
    let agents = agent::load(dir)?;
    let mut out = vec![
        String::new(),
        "sesh is set up.".to_string(),
        format!("  Chat: {}", crate::webui::base_url(config.ports.webui)),
    ];
    if let Some(email) = secrets.get(secrets::WEBUI_ADMIN_EMAIL) {
        out.push(format!(
            "  Sign in as {email}; the password is WEBUI_ADMIN_PASSWORD in {} (not shown here)",
            dir.join(secrets::FILE_NAME).display()
        ));
        // ADR 0067: the admin account is no one's, so each person chats
        // from an account of their own.
        let users = user::load(dir)?;
        let missing: Vec<&str> = users
            .users
            .iter()
            .filter(|u| u.webui_id.is_none())
            .filter_map(|u| u.email.as_deref())
            .collect();
        if !missing.is_empty() {
            out.push(format!(
                "  That account runs the chat and is no one's: there, add an account for {} (Admin Panel > Users), then run `sesh up`",
                missing.join(", ")
            ));
        }
    }
    let names: Vec<&str> = agents
        .agents
        .iter()
        .filter(|a| a.runtime.is_some())
        .map(|a| a.name.as_str())
        .collect();
    if !names.is_empty() {
        out.push(format!(
            "  Pick your agent in the chat's model list: {}",
            names.join(", ")
        ));
    }
    out.push("Next, when you want them (the README says how):".into());
    out.push("  approvals on your phone (Tailscale and the ntfy app)".into());
    out.push("  a Google account for an agent (`sesh card <feature> connect <person>`)".into());
    out.push("  `sesh eval`: how well your chat model uses sesh's tools".into());
    out.push("  more people and agents: `sesh user add`, `sesh agent add`, then `sesh up`".into());
    out.push("`sesh setup` can be run again at any time: it keeps what is there.".into());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::{FAKE_FEATURES, FakeCompose, FakeHttp};
    use serde_json::{Value, json};
    use std::path::PathBuf;

    fn tempdir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sesh-setup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn served() -> Served {
        Served::parse(FAKE_FEATURES).unwrap()
    }

    /// A server with a chat, an embedding and a reranking model; only
    /// the chat model's entry carries a context limit.
    fn server() -> FakeHttp {
        FakeHttp::new(|method, url, _| match (method, url) {
            ("GET", "http://192.168.1.20:8080/v1/models") => (
                200,
                json!({"data": [
                    {"id": "qwen3", "max_model_len": 32768},
                    {"id": "bge-m3"},
                    {"id": "bge-reranker-v2-m3"},
                ]}),
            ),
            ("POST", "http://192.168.1.20:8080/v1/embeddings") => {
                (200, json!({"data": [{"embedding": vec![0.0; 1024]}]}))
            }
            _ => (404, Value::Null),
        })
    }

    fn no_env(_: &str) -> Option<String> {
        None
    }

    /// Runs [`plan`] on `answers`; the plan (or its refusal) and what
    /// was printed.
    fn run_plan(
        dir: &Path,
        http: &dyn Http,
        opts: &Options,
        env: &dyn Fn(&str) -> Option<String>,
        answers: &str,
    ) -> (Result<Plan>, String) {
        let mut input = answers.as_bytes();
        let mut out = Vec::new();
        let mut io = Io {
            input: &mut input,
            out: &mut out,
        };
        let plan = plan(dir, &mut io, http, &served(), opts, env);
        (plan, String::from_utf8(out).unwrap())
    }

    /// specs/107 T010 (FR-008): the features question shows the three
    /// profiles, each with what it adds, and takes a profile's name; a
    /// list and `all` are taken as before, and Enter keeps today's answer.
    #[test]
    fn the_features_question_offers_the_profiles() {
        let ask = |answer: &str| {
            let mut input = answer.as_bytes();
            let mut out = Vec::new();
            let mut io = Io {
                input: &mut input,
                out: &mut out,
            };
            let got = features(&mut io, &served());
            (got, String::from_utf8(out).unwrap())
        };
        let (got, shown) = ask("personal\n");
        assert_eq!(got.unwrap(), served().profile("personal").unwrap());
        for part in [
            "essential: memory, library, weather, places, directions, schedule",
            "personal adds: web, files, browser, job, google_calendar, google_mail, google_contacts",
            "complete adds: news, google_docs, google_sheets, google_slides",
            "(a profile, names with commas, or `all`)",
        ] {
            assert!(shown.contains(part), "{part}: {shown}");
        }
        assert_eq!(
            ask("essential\n").0.unwrap(),
            served().profile("essential").unwrap()
        );
        assert_eq!(ask("web,news\n").0.unwrap(), ["web", "news"]);
        assert_eq!(ask("all\n").0.unwrap(), served().features);
        assert_eq!(ask("\n").0.unwrap(), default_features(&served()));
    }

    /// The whole of a first run's answers: Enter wherever one is offered.
    const FIRST: &str =
        "http://192.168.1.20:8080/v1\n\n\n\n\n8192\n512\nana\nAna@Example.net\n\n\n";

    fn files(dir: &Path) -> Vec<String> {
        let mut out = vec![];
        fn walk(dir: &Path, out: &mut Vec<String>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                if e.path().is_dir() {
                    walk(&e.path(), out);
                } else {
                    out.push(format!(
                        "{} {}",
                        e.path().display(),
                        String::from_utf8_lossy(&std::fs::read(e.path()).unwrap())
                    ));
                }
            }
        }
        walk(dir, &mut out);
        out.sort();
        out
    }

    #[test]
    fn a_first_run_asks_then_writes_what_the_five_commands_write() {
        // specs/048 US1, SC-003.
        let dir = tempdir("first");
        let (plan, printed) = run_plan(&dir, &server(), &Options::default(), &no_env, FIRST);
        let plan = plan.unwrap();
        // The server's models are listed, with the answers offered.
        for part in [
            "1. qwen3",
            "2. bge-m3",
            "3. bge-reranker-v2-m3",
            "The chat model (a number or a name) [qwen3]",
            "The embedding model (a number or a name) [bge-m3]",
            "The reranking model (a number or a name) [bge-reranker-v2-m3]",
            "bge-m3 makes vectors of 1024 numbers (measured)",
            "[32768]",
            "[memory,library,web,weather,places,directions,news,files,browser,schedule,job]",
        ] {
            assert!(printed.contains(part), "{part}: {printed}");
        }
        assert_eq!(
            plan.init,
            // ADR 0067: the admin account is no one's, so the person's
            // email isn't its.
            InitOptions {
                ..crate::init::tests::real()
            }
        );
        assert_eq!(
            plan.person,
            Some(Person {
                name: "ana".into(),
                email: "ana@example.net".into()
            })
        );
        let agent = plan.agent.clone().unwrap();
        assert_eq!((agent.name.as_str(), agent.owner.as_str()), ("sesh", "ana"));
        assert_eq!(agent.features, default_features(&served()));
        assert!(agent.features.iter().all(|f| !f.starts_with("google_")));
        // FR-004: nothing is written before the yes.
        assert!(!dir.exists(), "plan wrote something");
        let shown = plan.lines(&dir).join("\n");
        for part in [
            "qwen3 (32768 tokens)",
            "vectors of 1024",
            "ana <ana@example.net>",
        ] {
            assert!(shown.contains(part), "{part}: {shown}");
        }
        assert!(!shown.contains("admin"), "{shown}");

        let lines = apply(&dir, &plan, &served()).unwrap();
        assert_eq!(lines.len(), 3, "{lines:?}");
        // The same sesh.toml as `sesh init` with every flag.
        let by_hand = tempdir("first-by-hand");
        init::run(&by_hand, &crate::init::tests::real()).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join(config::FILE_NAME)).unwrap(),
            std::fs::read_to_string(by_hand.join(config::FILE_NAME)).unwrap()
        );
        // The same person and agent as `sesh user add --email` and
        // `sesh agent add --runtime agents-sdk`.
        let users = user::load(&dir).unwrap();
        assert_eq!(users.users.len(), 1);
        assert_eq!(users.users[0].name, "ana");
        assert_eq!(users.users[0].email.as_deref(), Some("ana@example.net"));
        let agents = agent::load(&dir).unwrap();
        assert_eq!(agents.agents.len(), 1);
        let a = &agents.agents[0];
        assert_eq!(a.owner, "ana");
        assert_eq!(a.runtime.as_deref(), Some(crate::runtime::NAME));
        // Scripts, as `sesh agent add` gives (ADR 0097 d2).
        assert!(a.scripts);
        let s = secrets::Secrets::load(&dir).unwrap();
        assert_eq!(
            s.get(secrets::WEBUI_ADMIN_EMAIL),
            Some(init::DEFAULT_ADMIN_EMAIL)
        );
        // No secret's value in anything said.
        let said = format!(
            "{printed}{shown}{}{}",
            lines.join("\n"),
            closing(&dir).unwrap().join("\n")
        );
        for key in crate::secrets::generated() {
            assert!(!said.contains(s.get(key).unwrap()), "{key} was shown");
        }
        let end = closing(&dir).unwrap().join("\n");
        for part in [
            "http://127.0.0.1:3000",
            "Sign in as admin@sesh.local",
            "WEBUI_ADMIN_PASSWORD",
            "add an account for ana@example.net (Admin Panel > Users), then run `sesh up`",
            "Pick your agent in the chat's model list: sesh",
        ] {
            assert!(end.contains(part), "{part}: {end}");
        }
    }

    #[test]
    fn a_second_run_asks_nothing_and_changes_nothing() {
        // US3: what exists is kept (FR-009).
        let dir = tempdir("again");
        let (plan, _) = run_plan(&dir, &server(), &Options::default(), &no_env, FIRST);
        apply(&dir, &plan.unwrap(), &served()).unwrap();
        let before = files(&dir);
        let (plan, printed) = run_plan(&dir, &server(), &Options::default(), &no_env, "");
        let plan = plan.unwrap();
        assert!(!plan.writes());
        assert_eq!(printed, "", "a question was asked");
        assert_eq!(plan.kept.len(), 3, "{:?}", plan.kept);
        assert_eq!(apply(&dir, &plan, &served()).unwrap(), Vec::<String>::new());
        assert_eq!(files(&dir), before);
    }

    #[test]
    fn only_what_is_missing_is_asked() {
        let dir = tempdir("missing");
        // A person and no agent: only the agent, and it is theirs.
        init::run(&dir, &crate::init::tests::real()).unwrap();
        user::add(&dir, "ben", None).unwrap();
        let (plan, printed) = run_plan(
            &dir,
            &server(),
            &Options::default(),
            &no_env,
            "max\nweb, weather\n",
        );
        let plan = plan.unwrap();
        assert!(!plan.configures && plan.person.is_none());
        assert_eq!(
            plan.agent,
            Some(FirstAgent {
                name: "max".into(),
                owner: "ben".into(),
                features: vec!["web".into(), "weather".into()]
            })
        );
        assert!(!printed.contains("address"), "{printed}");
        // An existing install keeps its admin account (plan D5).
        assert_eq!(plan.init, InitOptions::default());
        // Two people: whose agent is asked.
        user::add(&dir, "cy", None).unwrap();
        let (plan, _) = run_plan(
            &dir,
            &server(),
            &Options::default(),
            &no_env,
            "dee\ncy\n\nall\n",
        );
        let agent = plan.unwrap().agent.unwrap();
        assert_eq!(agent.owner, "cy");
        assert_eq!(agent.features, served().features);

        // A sesh.toml that lacks part of the configuration is asked about.
        let part = tempdir("missing-part");
        std::fs::create_dir_all(&part).unwrap();
        Config::new("http://192.168.1.20:8080/v1", "qwen3")
            .save(&part)
            .unwrap();
        let (plan, _) = run_plan(&part, &server(), &Options::default(), &no_env, FIRST);
        assert!(plan.unwrap().configures);
    }

    #[test]
    fn a_wrong_answer_is_asked_again() {
        let dir = tempdir("wrong");
        let answers = [
            "srv:8080",                     // not an address
            "http://192.168.1.99/v1",       // nothing there (404)
            "http://192.168.1.20:8080/v1/", // the server
            "7",                            // no such number
            "gpt",                          // no such model
            "1",                            // qwen3, by number
            "bge-m3",                       // by name
            "",                             // the reranker offered
            "lots",                         // not a number
            "12",                           // too few
            "32,768",                       // the chat model's
            "8192",
            "512",
            "Ana",     // not a name
            "gateway", // reserved
            "ana",
            "ana", // not an email
            "ana@example.net",
            "a name of more than thirty-two characters", // too long
            "max",
            "web,telepathy", // not a feature
            "",
        ]
        .join("\n")
            + "\n";
        let (plan, printed) = run_plan(&dir, &server(), &Options::default(), &no_env, &answers);
        let plan = plan.unwrap();
        assert_eq!(
            plan.init.inference_url.as_deref(),
            Some("http://192.168.1.20:8080/v1")
        );
        assert_eq!(plan.init.context, Some(32768));
        assert_eq!(plan.person.unwrap().name, "ana");
        assert_eq!(plan.agent.unwrap().name, "max");
        for part in [
            "starts with http://",
            "answered 404",
            "\"gpt\" isn't one of the server's models",
            "a number of tokens",
            "between 256 and 4,000,000",
            "starting with a letter",
            "an email address",
            "1 to 32 characters on one line",
            "no feature \"telepathy\"",
        ] {
            assert!(printed.contains(part), "{part}: {printed}");
        }
    }

    #[test]
    fn answers_that_end_early_or_a_no_write_nothing() {
        // US1 scenario 4.
        let dir = tempdir("early");
        let (plan, _) = run_plan(
            &dir,
            &server(),
            &Options::default(),
            &no_env,
            "http://192.168.1.20:8080/v1\n\n",
        );
        let e = plan.unwrap_err();
        assert!(e.downcast_ref::<secrets::Refusal>().is_some());
        assert!(e.to_string().contains("Nothing was written"), "{e}");
        assert!(!dir.exists());
        for (answer, ok) in [
            ("no\n", false),
            ("\n", true),
            ("maybe\nY\n", true),
            ("", false),
        ] {
            let mut input = answer.as_bytes();
            let mut out = Vec::new();
            let mut io = Io {
                input: &mut input,
                out: &mut out,
            };
            assert_eq!(confirm(&mut io).is_ok(), ok, "{answer:?}");
        }
    }

    #[test]
    fn the_stub_asks_no_inference_question() {
        // US1 scenario 5.
        let dir = tempdir("stub");
        let none = FakeHttp::new(|_, url, _| panic!("asked {url}"));
        let opts = Options { stub: true };
        let (plan, printed) = run_plan(
            &dir,
            &none,
            &opts,
            &|n| (n == "USER").then(|| "Sam".to_string()),
            "\nsam@example.net\n\n\n\n",
        );
        let plan = plan.unwrap();
        assert!(plan.init.stub && plan.configures);
        // $USER, lowercased, is the name offered.
        assert!(printed.contains("[sam]"), "{printed}");
        assert!(!printed.contains("as the chat shows it"), "{printed}");
        assert_eq!(plan.init.admin_email, None);
        assert_eq!(plan.person.as_ref().unwrap().name, "sam");
        apply(&dir, &plan, &served()).unwrap();
        assert_eq!(
            Config::load(&dir).unwrap().inference.base_url,
            crate::init::STUB_URL
        );
    }

    #[test]
    fn a_servers_key_is_named_never_written() {
        // FR-007, ADR 0049 d6.
        let dir = tempdir("key");
        let http = FakeHttp::new(|method, url, _| match (method, url) {
            // This machine's server is asked at localhost (ADR 0049 d7).
            ("GET", "http://localhost:11434/v1/models") => (
                200,
                json!({"data": [{"id": "chat"}, {"id": "embed"}, {"id": "rerank"}]}),
            ),
            ("POST", "http://localhost:11434/v1/embeddings") => (500, Value::Null),
            _ => (404, Value::Null),
        });
        // FakeHttp doesn't see the key, so the first answer is a 401.
        let first = std::cell::Cell::new(true);
        let wants = FakeHttp::new(move |method, url, body| {
            if method == "GET" && first.replace(false) {
                return (401, Value::Null);
            }
            (http.respond)(method, url, body)
        });
        let env = |n: &str| (n == "MY_KEY").then(|| "sk-VALUE".to_string());
        let answers = "http://host.docker.internal:11434/v1\nsk-VALUE!\nOTHER_KEY\nMY_KEY\n\n\n\n384\n4096\n512\n512\nana\nana@example.net\n\n\n\n";
        let (plan, printed) = run_plan(&dir, &wants, &Options::default(), &env, answers);
        let plan = plan.unwrap();
        assert_eq!(plan.init.api_key_env.as_deref(), Some("MY_KEY"));
        assert_eq!(
            plan.init.embed_dimensions,
            Some(384),
            "typed when it can't be measured"
        );
        assert_eq!(
            plan.init.inference_url.as_deref(),
            Some("http://host.docker.internal:11434/v1")
        );
        for part in [
            "not the key itself",
            "$OTHER_KEY isn't set",
            "couldn't be measured",
        ] {
            assert!(printed.contains(part), "{part}: {printed}");
        }
        apply(&dir, &plan, &served()).unwrap();
        let shown = plan.lines(&dir).join("\n");
        assert!(shown.contains("$MY_KEY"), "{shown}");
        for f in files(&dir) {
            assert!(!f.contains("sk-VALUE"), "the key was written");
        }
        assert!(!format!("{printed}{shown}").contains("sk-VALUE"));
        assert_eq!(
            Config::load(&dir).unwrap().inference.api_key_env.as_deref(),
            Some("MY_KEY")
        );
    }

    #[test]
    fn this_machines_server_is_written_as_the_stack_reaches_it() {
        let dir = tempdir("local");
        let http = FakeHttp::new(|method, url, _| match (method, url) {
            ("GET", "http://localhost:11434/v1/models") => (200, json!({"data": []})),
            ("POST", "http://localhost:11434/v1/embeddings") => {
                (200, json!({"data": [{"embedding": [0.1, 0.2, 0.3]}]}))
            }
            _ => (404, Value::Null),
        });
        // No models listed: each name is typed.
        let answers = "http://localhost:11434/v1\nchat\nembed\nrerank\n4096\n512\n512\nana\nana@example.net\n\n\n\n";
        let (plan, printed) = run_plan(&dir, &http, &Options::default(), &no_env, answers);
        let plan = plan.unwrap();
        assert_eq!(
            plan.init.inference_url.as_deref(),
            Some("http://host.docker.internal:11434/v1")
        );
        assert_eq!(plan.init.embed_dimensions, Some(3));
        assert!(printed.contains("lists no models"), "{printed}");
        assert!(
            printed.contains("writing http://host.docker.internal:11434/v1"),
            "{printed}"
        );
    }

    #[test]
    fn what_is_wrong_is_said_before_anything_is_asked() {
        // US2, FR-002.
        let with = |engine: Engine| {
            let c = FakeCompose::default();
            *c.engine.borrow_mut() = Some(engine);
            prerequisites(&c).map(|_| ()).map_err(|e| e.to_string())
        };
        let e = with(Engine::Missing).unwrap_err();
        assert!(
            e.contains("isn't installed") && e.contains("Install"),
            "{e}"
        );
        let e = with(Engine::Stopped).unwrap_err();
        assert!(
            e.contains("isn't answering") && e.contains("Start it"),
            "{e}"
        );
        let e = with(Engine::Version("24.0.7".into())).unwrap_err();
        assert!(e.contains("24.0.7") && e.contains("28 or later"), "{e}");
        // specs/054: an internal network's `isolated` gateway mode is 28's.
        let e = with(Engine::Version("27.5.1".into())).unwrap_err();
        assert!(e.contains("27.5.1") && e.contains("28 or later"), "{e}");
        assert_eq!(with(Engine::Version("28.0.0".into())), Ok(()));
        assert_eq!(with(Engine::Version("29.9.3".into())), Ok(()));
        // A version that isn't understood isn't refused.
        assert_eq!(with(Engine::Version("dev".into())), Ok(()));
        let c = FakeCompose::default();
        c.no_image.set(true);
        let e = prerequisites(&c).unwrap_err().to_string();
        assert!(e.contains("make images"), "{e}");
        assert_eq!(prerequisites(&FakeCompose::default()).unwrap(), served());
    }
}
