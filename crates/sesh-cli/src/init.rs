//! `sesh init`: create the data directory, `sesh.toml`, `secrets.env` and
//! the rendered router config (contracts/cli.md). Idempotent.

use crate::config::{Config, REQUIRED_ALIAS};
use crate::render;
use crate::secrets::{self, Secrets};
use anyhow::{Result, bail};
use std::path::{Path, PathBuf};

/// The inference setting used by `--stub`: the stub service on the stack's
/// own network.
pub const STUB_URL: &str = "http://stub-llm:8000/v1";
pub const STUB_MODEL: &str = "stub-model";
pub const DEFAULT_ADMIN_EMAIL: &str = "admin@sesh.local";
/// The admin account's name when no name is given and its email has none
/// to offer (specs/052 FR-006).
pub const FALLBACK_ADMIN_NAME: &str = "sesh";

/// Whether `name` can be the name Open WebUI shows for the admin account
/// (specs/052 FR-005): 1 to 64 letters, digits, spaces and `.`, `-`, `_`
/// or `'`, starting with a letter or digit and ending without a space. A
/// person's name ("Ryan Pittman", "Zoë O'Brien"), and nothing that
/// `secrets.env` or Compose would read as more than a word (`$`, `#`,
/// quotes, a new line).
pub fn valid_admin_name(name: &str) -> bool {
    let n = name.chars().count();
    (1..=64).contains(&n)
        && name.chars().next().is_some_and(char::is_alphanumeric)
        && !name.ends_with(' ')
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '.' | '-' | '_' | '\''))
}

/// The admin account's name when none is given (specs/052 FR-006): its
/// email's local part, kept to what [`valid_admin_name`] allows, or
/// [`FALLBACK_ADMIN_NAME`].
pub fn default_admin_name(email: &str) -> String {
    let local = email.split('@').next().unwrap_or("");
    let kept: String = local
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .take(64)
        .collect();
    let kept = kept.trim_start_matches(|c: char| !c.is_alphanumeric());
    if valid_admin_name(kept) {
        kept.to_string()
    } else {
        FALLBACK_ADMIN_NAME.to_string()
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct InitOptions {
    pub inference_url: Option<String>,
    pub model: Option<String>,
    pub stub: bool,
    pub admin_email: Option<String>,
    /// The name Open WebUI shows for its admin account (specs/052).
    pub admin_name: Option<String>,
    /// The rest of the inference configuration (specs/029): the chat
    /// model's context limit, the embedding model with its vector size
    /// and limit, and the reranking model with its limit.
    pub context: Option<u32>,
    pub embed_model: Option<String>,
    pub embed_dimensions: Option<u32>,
    pub embed_context: Option<u32>,
    pub rerank_model: Option<String>,
    pub rerank_context: Option<u32>,
    /// The environment variable that holds the inference server's key
    /// (specs/048 FR-007): its name, never its value.
    pub api_key_env: Option<String>,
}

/// Where sesh keeps its files: `$SESH_DATA_DIR`, else
/// `~/.local/share/sesh`.
pub fn data_dir() -> Result<PathBuf> {
    if let Ok(dir) = std::env::var("SESH_DATA_DIR")
        && !dir.is_empty()
    {
        return Ok(PathBuf::from(dir));
    }
    let Ok(home) = std::env::var("HOME") else {
        bail!("HOME is not set; set SESH_DATA_DIR");
    };
    Ok(PathBuf::from(home).join(".local/share/sesh"))
}

/// The default operator stylesheet (specs/035, ADR 0041): the rule that
/// gives the cards Open WebUI's light or dark setting, and a note on the
/// theme variables.
pub const DEFAULT_THEME: &str = include_str!("../../../deploy/webui/custom.css");

/// Writes [`DEFAULT_THEME`] to the data directory if there is no
/// `custom.css` there yet, and returns its path if it did. Once written it
/// is the operator's file: never overwritten, even emptied (specs/035
/// FR-014). Readable by the containers that mount it.
pub fn ensure_theme(dir: &Path) -> Result<Option<PathBuf>> {
    ensure_file(dir, sesh_core::THEME_FILE, DEFAULT_THEME)
}

/// The list of bad sites as `sesh init` writes it (specs/090): no site,
/// only how to add one.
pub const DEFAULT_BAD_SITES: &str = "\
# Sites a link in your agent's reply never opens straight from, even if
# sesh saw the address: one host (which covers its subdomains) or one
# whole address a line. sesh fetches no list; restart the gateway
# (`sesh up`) after a change.
#
# phishing.example
";

/// Writes [`DEFAULT_BAD_SITES`] as the theme is written: once, then the
/// operator's.
pub fn ensure_bad_sites(dir: &Path) -> Result<Option<PathBuf>> {
    ensure_file(dir, sesh_core::BAD_SITES_FILE, DEFAULT_BAD_SITES)
}

fn ensure_file(dir: &Path, name: &str, default: &str) -> Result<Option<PathBuf>> {
    use std::io::Write;
    let path = dir.join(name);
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        open.mode(0o644);
    }
    let mut file = match open.open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    file.write_all(default.as_bytes())?;
    #[cfg(unix)]
    {
        // Whatever the umask took away.
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(0o644))?;
    }
    Ok(Some(path))
}

/// Why `sesh up` can't send prompts to the inference server as set up, if
/// it can't (specs/068): a server on another machine is reached over the
/// network, so it must ask for a key, and a key named in sesh.toml must be
/// set. `env` reads the shell's variables.
pub fn inference_key_problem(
    config: &Config,
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    if is_stub(config) {
        return None;
    }
    let url = &config.inference.base_url;
    match &config.inference.api_key_env {
        None if !crate::setup::probe::on_this_machine(url) => Some(format!(
            "the inference server ({url}) isn't on this Mac, and sesh.toml names no key for it, so anyone who can reach it can use it. Turn on the server's API key, put it in a variable, name the variable in sesh.toml (inference.api_key_env), then run `sesh up` again"
        )),
        Some(name) if env(name).is_none_or(|v| v.trim().is_empty()) => Some(format!(
            "sesh.toml's inference.api_key_env names {name}, but it isn't set in this shell; set it, then run `sesh up` again"
        )),
        _ => None,
    }
}

pub fn is_stub(config: &Config) -> bool {
    config.inference.base_url == STUB_URL
}

/// Runs `sesh init` and returns the lines to print (never secret values).
pub fn run(dir: &Path, opts: &InitOptions) -> Result<Vec<String>> {
    let mut report = Vec::new();
    if let Some(name) = &opts.admin_name
        && !valid_admin_name(name)
    {
        bail!(
            "--admin-name: 1 to 64 letters, digits, spaces and . - _ ', starting with a letter or digit"
        );
    }
    secrets::ensure_private_dir(dir)?;

    let (url, model) = if opts.stub {
        (Some(STUB_URL.to_string()), Some(STUB_MODEL.to_string()))
    } else {
        (opts.inference_url.clone(), opts.model.clone())
    };

    let existing = dir.join(crate::config::FILE_NAME).exists();
    let mut config = if existing {
        Config::load(dir)?
    } else {
        let (Some(u), Some(m)) = (&url, &model) else {
            bail!("no sesh.toml yet: pass --inference-url and --model (or --stub)");
        };
        Config::new(u, m)
    };
    let before = config.clone();
    if let Some(u) = url {
        config.inference.base_url = u;
    }
    if let Some(m) = model {
        config.aliases.insert(REQUIRED_ALIAS.to_string(), m);
    }
    for (alias, model) in [
        ("sesh-embed", &opts.embed_model),
        ("sesh-rerank", &opts.rerank_model),
    ] {
        if let Some(m) = model {
            config.aliases.insert(alias.to_string(), m.clone());
        }
    }
    for (alias, tokens) in [
        (REQUIRED_ALIAS, opts.context),
        ("sesh-embed", opts.embed_context),
        ("sesh-rerank", opts.rerank_context),
    ] {
        if let Some(t) = tokens {
            config.context.insert(alias.to_string(), t);
        }
    }
    if let Some(name) = &opts.api_key_env {
        config.inference.api_key_env = Some(name.clone());
    }
    if let Some(d) = opts.embed_dimensions {
        config.gateway.search.dimensions = Some(d);
    }
    config.validate()?;
    // specs/029 FR-003: a real install is set up whole, or not at all.
    let missing = config.missing_inference();
    if !missing.is_empty() {
        let list: Vec<String> = missing
            .iter()
            .map(|m| format!("  {} ({})", m.what, m.flag))
            .collect();
        bail!(
            "the inference configuration is incomplete; nothing was written. Missing:\n{}\nPass the flags to `sesh init`, or add these lines to sesh.toml:\n\n{}",
            list.join("\n"),
            crate::config::missing_toml(&missing)
        );
    }
    if !existing || config != before {
        config.save(dir)?;
        report.push(format!(
            "wrote {} (inference {}, agent-main = {})",
            dir.join(crate::config::FILE_NAME).display(),
            config.inference.base_url,
            config.aliases[REQUIRED_ALIAS]
        ));
    }

    let mut secrets = Secrets::load(dir)?;
    let before = secrets.clone();
    // A key a set-up stack already uses is never made again (specs/014
    // FR-007); `sesh up` also checks the stack's volumes.
    let has_data = secrets.get(secrets::INFISICAL_ORG_ID).is_some();
    report.extend(secrets::guard(dir, &mut secrets, has_data)?);
    for key in secrets.fill_missing()? {
        report.push(format!("generated {key}"));
        if key == crate::ntfy::OPERATOR_PASSWORD {
            report.push(crate::ntfy::operator_hint(sesh_core::OPERATOR_TOPIC));
        }
    }
    match (&opts.admin_email, secrets.get(secrets::WEBUI_ADMIN_EMAIL)) {
        (Some(email), _) => secrets.set(secrets::WEBUI_ADMIN_EMAIL, email),
        (None, None) => secrets.set(secrets::WEBUI_ADMIN_EMAIL, DEFAULT_ADMIN_EMAIL),
        (None, Some(_)) => {}
    }
    // Open WebUI names its admin account by this when it makes it, on the
    // first start; later it is changed in Open WebUI (specs/052).
    match (&opts.admin_name, secrets.get(secrets::WEBUI_ADMIN_NAME)) {
        (Some(name), _) => secrets.set(secrets::WEBUI_ADMIN_NAME, name),
        (None, None) => {
            let email = secrets.get(secrets::WEBUI_ADMIN_EMAIL).unwrap_or_default();
            secrets.set(secrets::WEBUI_ADMIN_NAME, &default_admin_name(email));
        }
        (None, Some(_)) => {}
    }
    if secrets != before {
        secrets.save(dir)?;
        report.push(format!(
            "wrote {} (mode 0600; values not shown)",
            dir.join(secrets::FILE_NAME).display()
        ));
    }

    if let Some(path) = ensure_theme(dir)? {
        report.push(format!("wrote {}", path.display()));
    }
    if let Some(path) = ensure_bad_sites(dir)? {
        report.push(format!("wrote {}", path.display()));
    }

    // The inference server through the router's forwarder (specs/073).
    let rendered = render::litellm_config(&crate::ways_out::routed(&config)?);
    let path = dir.join(render::FILE_NAME);
    if std::fs::read_to_string(&path).ok().as_deref() != Some(rendered.as_str()) {
        std::fs::write(&path, rendered)?;
        report.push(format!("wrote {}", path.display()));
    }
    if report.is_empty() {
        report.push("nothing to change".into());
    }
    Ok(report)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn a_server_on_another_machine_needs_a_key_that_is_set() {
        // specs/068 FR-001, FR-002.
        let none = |_: &str| None;
        let set = |v: &str| (v == "INFERENCE_API_KEY").then(|| "sk-x".to_string());
        let mut c = Config::new("http://192.168.1.20:11434/v1", "m");
        let why = inference_key_problem(&c, &none).unwrap();
        assert!(
            why.contains("192.168.1.20") && why.contains("api_key_env"),
            "{why}"
        );
        c.inference.api_key_env = Some("INFERENCE_API_KEY".into());
        let why = inference_key_problem(&c, &none).unwrap();
        assert!(why.contains("INFERENCE_API_KEY, but it isn't set"), "{why}");
        assert!(inference_key_problem(&c, &|_| Some(" ".into())).is_some());
        assert_eq!(inference_key_problem(&c, &set), None);
        // On this Mac, a key is the person's choice; named, it must be set.
        let mut c = Config::new("http://host.docker.internal:8000/v1", "m");
        assert_eq!(inference_key_problem(&c, &none), None);
        c.inference.api_key_env = Some("INFERENCE_API_KEY".into());
        assert!(inference_key_problem(&c, &none).is_some());
        assert_eq!(
            inference_key_problem(&Config::new(STUB_URL, "m"), &none),
            None
        );
    }

    fn tempdir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("sesh-init-{name}-{}", std::process::id()))
    }

    #[test]
    fn needs_inference_first_time() {
        assert!(run(&tempdir("needs"), &InitOptions::default()).is_err());
    }

    /// Every flag a real install needs.
    pub(crate) fn real() -> InitOptions {
        InitOptions {
            inference_url: Some("http://192.168.1.20:8080/v1".into()),
            model: Some("qwen3".into()),
            context: Some(32768),
            embed_model: Some("bge-m3".into()),
            embed_dimensions: Some(1024),
            embed_context: Some(8192),
            rerank_model: Some("bge-reranker-v2-m3".into()),
            rerank_context: Some(512),
            ..Default::default()
        }
    }

    #[test]
    fn a_real_install_is_set_up_whole_or_not_at_all() {
        // specs/029 US1: a URL and a chat model alone write nothing.
        let dir = tempdir("whole");
        let _ = std::fs::remove_dir_all(&dir);
        let only_chat = InitOptions {
            inference_url: Some("http://192.168.1.20:8080/v1".into()),
            model: Some("qwen3".into()),
            ..Default::default()
        };
        let e = run(&dir, &only_chat).unwrap_err().to_string();
        for part in [
            "nothing was written",
            "the embedding model (--embed-model)",
            "the reranking model (--rerank-model)",
            "the chat model's context limit (--context)",
            "the embedding model's vector size (--embed-dimensions)",
            "[context]\nagent-main = <tokens",
        ] {
            assert!(e.contains(part), "{part}: {e}");
        }
        assert!(!dir.join(crate::config::FILE_NAME).exists());
        assert!(!dir.join(secrets::FILE_NAME).exists());
        // One flag short still writes nothing.
        let short = InitOptions {
            rerank_context: None,
            ..real()
        };
        let e = run(&dir, &short).unwrap_err().to_string();
        assert!(
            e.contains("--rerank-context") && !e.contains("--embed-model"),
            "{e}"
        );
        assert!(!dir.join(crate::config::FILE_NAME).exists());
        // All of them: written, and a second run changes nothing.
        let out = run(&dir, &real()).unwrap();
        assert!(
            out.iter().any(|l| l.contains("agent-main = qwen3")),
            "{out:?}"
        );
        let c = Config::load(&dir).unwrap();
        assert_eq!(c.aliases["sesh-embed"], "bge-m3");
        assert_eq!(c.aliases["sesh-rerank"], "bge-reranker-v2-m3");
        assert_eq!(c.gateway.search.dimensions, Some(1024));
        assert_eq!(
            (
                c.context["agent-main"],
                c.context["sesh-embed"],
                c.context["sesh-rerank"]
            ),
            (32768, 8192, 512)
        );
        assert!(c.missing_inference().is_empty());
        assert_eq!(run(&dir, &real()).unwrap(), vec!["nothing to change"]);
        // A later run may change one setting alone.
        let one = InitOptions {
            embed_context: Some(512),
            ..Default::default()
        };
        run(&dir, &one).unwrap();
        assert_eq!(Config::load(&dir).unwrap().context["sesh-embed"], 512);
        // The stub needs none of them.
        let stub = tempdir("whole-stub");
        let _ = std::fs::remove_dir_all(&stub);
        let o = InitOptions {
            stub: true,
            ..Default::default()
        };
        run(&stub, &o).unwrap();
        assert!(Config::load(&stub).unwrap().context.is_empty());
    }

    #[test]
    fn the_admin_account_is_named_by_the_flag_or_its_email() {
        // specs/052 FR-004 to FR-006.
        let dir = tempdir("admin-name");
        let _ = std::fs::remove_dir_all(&dir);
        let named = InitOptions {
            admin_email: Some("rj@example.net".into()),
            admin_name: Some("Zoë O'Brien".into()),
            ..real()
        };
        run(&dir, &named).unwrap();
        let name = |d: &Path| {
            Secrets::load(d)
                .unwrap()
                .get("WEBUI_ADMIN_NAME")
                .map(String::from)
        };
        assert_eq!(name(&dir).as_deref(), Some("Zoë O'Brien"));
        // Kept by a run that names none; changed by one that does.
        run(&dir, &InitOptions::default()).unwrap();
        assert_eq!(name(&dir).as_deref(), Some("Zoë O'Brien"));
        for bad in [
            "",
            " RJ",
            "RJ ",
            "$HOME",
            "R#J",
            "\"RJ\"",
            "R\nJ",
            &"x".repeat(65),
        ] {
            let o = InitOptions {
                admin_name: Some(bad.into()),
                ..Default::default()
            };
            assert!(run(&dir, &o).is_err(), "{bad:?}");
        }
        assert_eq!(
            name(&dir).as_deref(),
            Some("Zoë O'Brien"),
            "a refusal writes nothing"
        );
        // None given: the email's local part, as far as it is a name.
        let fresh = tempdir("admin-name-email");
        let _ = std::fs::remove_dir_all(&fresh);
        run(
            &fresh,
            &InitOptions {
                admin_email: Some("ryan.pittman+sesh@example.net".into()),
                ..real()
            },
        )
        .unwrap();
        assert_eq!(name(&fresh).as_deref(), Some("ryan.pittmansesh"));
        assert_eq!(default_admin_name("+++@example.net"), FALLBACK_ADMIN_NAME);
        assert_eq!(default_admin_name("_ana@example.net"), "ana");
        assert!(valid_admin_name("Ryan Pittman") && valid_admin_name("rj"));
    }

    #[test]
    fn a_servers_key_is_named_by_its_variable() {
        // specs/048 FR-007: the name is written, and must be a name.
        let dir = tempdir("key-env");
        let _ = std::fs::remove_dir_all(&dir);
        let named = InitOptions {
            api_key_env: Some("INFERENCE_API_KEY".into()),
            ..real()
        };
        run(&dir, &named).unwrap();
        assert_eq!(
            Config::load(&dir).unwrap().inference.api_key_env.as_deref(),
            Some("INFERENCE_API_KEY")
        );
        let value = InitOptions {
            api_key_env: Some("sk-not a name".into()),
            ..Default::default()
        };
        assert!(run(&dir, &value).is_err());
    }

    #[test]
    fn creates_everything_then_is_idempotent() {
        let dir = tempdir("idem");
        let opts = InitOptions {
            stub: true,
            ..Default::default()
        };
        let first = run(&dir, &opts).unwrap();
        assert!(first.iter().any(|l| l.contains("sesh.toml")));
        assert!(dir.join("secrets.env").exists() && dir.join("litellm.yaml").exists());
        let secrets = Secrets::load(&dir).unwrap();
        assert_eq!(secrets.get("WEBUI_ADMIN_EMAIL"), Some(DEFAULT_ADMIN_EMAIL));
        // specs/052 FR-006: never Open WebUI's own "Admin".
        assert_eq!(secrets.get("WEBUI_ADMIN_NAME"), Some("admin"));
        // No secret value ever reaches the report.
        for key in crate::secrets::generated() {
            let value = secrets.get(key).unwrap();
            assert!(first.iter().all(|l| !l.contains(value)));
        }
        assert_eq!(
            run(&dir, &opts).unwrap(),
            vec!["nothing to change".to_string()]
        );
        assert_eq!(Secrets::load(&dir).unwrap(), secrets);
    }

    #[test]
    fn the_theme_is_written_once_and_never_overwritten() {
        // specs/035 FR-011, FR-014: the default once, then the operator's.
        let dir = tempdir("theme");
        let _ = std::fs::remove_dir_all(&dir);
        let opts = InitOptions {
            stub: true,
            ..Default::default()
        };
        let first = run(&dir, &opts).unwrap();
        let path = dir.join(sesh_core::THEME_FILE);
        assert!(
            first
                .iter()
                .any(|l| l == &format!("wrote {}", path.display())),
            "{first:?}"
        );
        let css = std::fs::read_to_string(&path).unwrap();
        assert_eq!(css, DEFAULT_THEME);
        assert!(crate::webui::holds_colour_scheme_rule(&css));
        assert!(css.contains(crate::webui::COLOUR_SCHEME_RULE));
        // Readable by the containers that mount it.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o644);
        }
        // The operator's edit stays, through init and `sesh up`'s files.
        std::fs::write(&path, ":root{--app-bg:#102030}").unwrap();
        assert_eq!(run(&dir, &opts).unwrap(), vec!["nothing to change"]);
        assert_eq!(ensure_theme(&dir).unwrap(), None);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            ":root{--app-bg:#102030}"
        );
        // An emptied file is the operator's too.
        std::fs::write(&path, "").unwrap();
        assert_eq!(ensure_theme(&dir).unwrap(), None);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "");
    }

    #[test]
    fn switching_inference_changes_only_config_and_router() {
        let dir = tempdir("switch");
        run(
            &dir,
            &InitOptions {
                stub: true,
                ..Default::default()
            },
        )
        .unwrap();
        let secrets = Secrets::load(&dir).unwrap();
        let report = run(
            &dir,
            &InitOptions {
                inference_url: Some("http://srv:8080/v1".into()),
                ..real()
            },
        )
        .unwrap();
        assert_eq!(report.len(), 2, "{report:?}");
        assert_eq!(Secrets::load(&dir).unwrap(), secrets);
        let y = std::fs::read_to_string(dir.join("litellm.yaml")).unwrap();
        assert!(y.contains("openai/qwen3"));
    }
}
