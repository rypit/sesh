//! The pinned minimum versions of the security-relevant components
//! (constitution, Additional Constraints; specs/037 ADR 0043 d28).
//! `sesh doctor`'s `minimum-versions` check reads what each component
//! runs and refuses to run below the table; `sesh up` refuses Compose
//! files whose pinned images are below it, before anything starts.
//!
//! Each minimum is the version the repository pins today, typed once
//! here; the pins stay in their own files (the Compose file, the npm
//! lockfiles), and the tests read them from there, so a pin lowered
//! below its minimum fails the build.

use anyhow::{Result, bail};
use std::cmp::Ordering;

/// Where the running version is read from.
pub enum Read {
    /// The running service's image tag (`Minimum::image`): the service
    /// reports no version of its own to the CLI, and the tag is pinned
    /// with its digest, so it names what runs.
    Tag,
    /// Postgres's own `server_version`.
    Postgres,
    /// A command run in each running service whose name starts with one
    /// of `prefixes` (one per agent). None running is not a failure:
    /// no agent uses the component. `dated`: the command prints a
    /// release date (`YYYY-MM-DD`), read as npm's `1.YYYYMMDD`.
    Command {
        prefixes: &'static [&'static str],
        args: &'static [&'static str],
        dated: bool,
    },
}

pub struct Minimum {
    pub component: &'static str,
    /// The lowest version sesh accepts.
    pub minimum: &'static str,
    /// Why the component is security-relevant, after "it".
    pub why: &'static str,
    /// The Compose service whose image pins the component, and the text
    /// in its tag after which the version starts ("" for the whole tag).
    pub image: Option<(&'static str, &'static str)>,
    pub read: Read,
}

/// What the doctor asks Postgres, as the database owner.
pub const SERVER_VERSION_SQL: &str = "SHOW server_version;";

/// The security-relevant components and the lowest version of each.
pub const MINIMUM_VERSIONS: &[Minimum] = &[
    Minimum {
        component: "Postgres",
        minimum: "16",
        why: "holds every service's data and the audit log, each service in its own role",
        image: Some(("postgres", "pg")),
        read: Read::Postgres,
    },
    Minimum {
        component: "Infisical",
        minimum: "0.167.15",
        why: "is the secret store, holding every credential sesh keeps",
        image: Some(("infisical", "")),
        read: Read::Tag,
    },
    Minimum {
        component: "Open WebUI",
        minimum: "0.13.5",
        why: "is the chat people sign in to, its ways out pinned off",
        image: Some(("open-webui", "")),
        read: Read::Tag,
    },
    Minimum {
        component: "LiteLLM",
        minimum: "1.111.0",
        why: "routes every model call, holding the inference keys and limiting each key to its aliases",
        image: Some(("litellm", "")),
        read: Read::Tag,
    },
    Minimum {
        component: "ntfy",
        minimum: "2.38.2",
        why: "carries approval notices to phones, each person's topic read only by them",
        image: Some(("ntfy", "")),
        read: Read::Tag,
    },
    Minimum {
        // Debian's current Chromium (bookworm-security), which the
        // browser image installs; deploy/browser.Dockerfile pins no
        // version of its own.
        component: "Chromium",
        minimum: "156",
        why: "renders untrusted web pages in each agent's browser",
        image: None,
        read: Read::Command {
            prefixes: &["browser-"],
            args: &["chromium", "--version"],
            dated: false,
        },
    },
    Minimum {
        // The npm lockfiles' workerd (executor/, runtime/), whose
        // binary reports its release date.
        component: "workerd",
        minimum: "1.20261125",
        why: "is the sandbox of the executor and the agent runtimes, which run untrusted code",
        image: None,
        read: Read::Command {
            prefixes: &["executor-", "runtime-"],
            args: &["workerd", "--version"],
            dated: true,
        },
    },
];

/// A version's numbers: a leading `v` is dropped, and so is anything
/// from the first `-`, `+` or space (`v1.2.3-rc1` is 1.2.3).
pub fn parse(text: &str) -> Option<Vec<u64>> {
    let t = text.trim();
    let t = t.strip_prefix(['v', 'V']).unwrap_or(t);
    let core = t.split(['-', '+', ' ']).next()?;
    if core.is_empty() {
        return None;
    }
    core.split('.').map(|p| p.parse().ok()).collect()
}

/// Compares two versions numerically, a missing part counting as 0;
/// `None` if either isn't a version.
pub fn compare(a: &str, b: &str) -> Option<Ordering> {
    let (a, b) = (parse(a)?, parse(b)?);
    let n = a.len().max(b.len());
    let at = |v: &[u64], i: usize| v.get(i).copied().unwrap_or(0);
    Some(
        (0..n)
            .map(|i| at(&a, i).cmp(&at(&b, i)))
            .find(|o| o.is_ne())
            .unwrap_or(Ordering::Equal),
    )
}

/// The version in a command's output: the first word that is one
/// (`Chromium 156.0.8078.129 built on Debian`, `16.11 (Debian …)`), or,
/// when `dated`, the first `YYYY-MM-DD`, as `1.YYYYMMDD`.
pub fn version_in(output: &str, dated: bool) -> Option<String> {
    output.split_whitespace().find_map(|w| {
        let w = w.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        if dated {
            let p: Vec<&str> = w.split('-').collect();
            let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
            return (p.len() == 3 && digits(p[0], 4) && digits(p[1], 2) && digits(p[2], 2))
                .then(|| format!("1.{}{}{}", p[0], p[1], p[2]));
        }
        let starts = w.trim_start_matches(['v', 'V']);
        (starts.starts_with(|c: char| c.is_ascii_digit()) && parse(w).is_some())
            .then(|| w.to_string())
    })
}

/// The version an image reference's tag names, the tag read after the
/// last `after` in it (`pgvector/pgvector:0.8.7-pg16@sha256:…` after
/// `pg` is 16).
pub fn tag_version(image: &str, after: &str) -> Option<String> {
    let name = image.split('@').next()?;
    let last = name.rsplit('/').next()?;
    let (_, tag) = last.split_once(':')?;
    let v = if after.is_empty() {
        tag
    } else {
        &tag[tag.rfind(after)? + after.len()..]
    };
    parse(v).map(|_| v.to_string())
}

/// The images a Compose file gives a service (`  <service>:` at the
/// first level under `services:`, then its `image:`).
pub fn compose_images(compose: &str, service: &str) -> Vec<String> {
    let mut out = vec![];
    let mut current: Option<&str> = None;
    for line in compose.lines() {
        let indent = line.len() - line.trim_start().len();
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if indent == 2 && t.ends_with(':') && !t.contains(' ') {
            current = Some(t.trim_end_matches(':'));
        } else if indent < 2 {
            current = None;
        } else if indent == 4
            && current == Some(service)
            && let Some(img) = t.strip_prefix("image:")
        {
            out.push(img.trim().trim_matches('"').to_string());
        }
    }
    out
}

/// A component running below its minimum.
pub struct Below {
    pub row: &'static Minimum,
    pub running: String,
}

impl std::fmt::Display for Below {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} {} is below sesh's minimum {} (it {})",
            self.row.component, self.running, self.row.minimum, self.row.why
        )
    }
}

/// What to do about a component below its minimum.
pub const FIX: &str = "use the images this sesh pins: run `sesh up` (it starts the images in deploy/compose.yaml), and for a browser or agent runtime rebuild its image with `make images`, then run `sesh up`";

/// Whether `running` is below `row`'s minimum; `None` if it isn't a
/// version.
pub fn below(row: &Minimum, running: &str) -> Option<bool> {
    compare(running, row.minimum).map(Ordering::is_lt)
}

/// `sesh up`'s refusal: every pinned image of a component in the table,
/// in every Compose file given, at or above its minimum; a component
/// with no readable pin is refused too.
pub fn require_pins(files: &[&str]) -> Result<()> {
    let mut problems = vec![];
    for row in MINIMUM_VERSIONS {
        let Some((service, after)) = row.image else {
            continue;
        };
        let images: Vec<String> = files
            .iter()
            .flat_map(|f| compose_images(f, service))
            .collect();
        if images.is_empty() {
            problems.push(format!(
                "{}: the Compose files give {service} no image",
                row.component
            ));
        }
        for image in images {
            match tag_version(&image, after) {
                None => problems.push(format!(
                    "{}: the image {image} names no version",
                    row.component
                )),
                Some(v) if below(row, &v) == Some(true) => {
                    problems.push(Below { row, running: v }.to_string())
                }
                Some(_) => {}
            }
        }
    }
    if problems.is_empty() {
        return Ok(());
    }
    bail!("{}; nothing was started. Fix: {FIX}", problems.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_numerically() {
        let cmp = |a, b| compare(a, b).unwrap();
        assert_eq!(cmp("1.10", "1.9"), Ordering::Greater);
        assert_eq!(cmp("v0.13.5", "0.13.5"), Ordering::Equal);
        assert_eq!(cmp("2.38.2-alpine", "2.38.2"), Ordering::Equal);
        assert_eq!(cmp("2.38.1", "2.38.2"), Ordering::Less);
        assert_eq!(cmp("16", "16.0.0"), Ordering::Equal);
        assert_eq!(cmp("16.11", "16"), Ordering::Greater);
        assert_eq!(cmp("1.20261125", "1.20261125.1"), Ordering::Less);
        for bad in ["", "main", "latest", "v", "1..2", "x1.2"] {
            assert!(parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn versions_are_found_in_what_a_component_prints() {
        assert_eq!(
            version_in(
                "Chromium 156.0.8078.129 built on Debian GNU/Linux 12 (bookworm)\n",
                false
            )
            .as_deref(),
            Some("156.0.8078.129")
        );
        assert_eq!(
            version_in("16.11 (Debian 16.11-1.pgdg120+1)", false).as_deref(),
            Some("16.11")
        );
        assert_eq!(
            version_in("workerd 2026-11-25\n", true).as_deref(),
            Some("1.20261125")
        );
        assert_eq!(version_in("no version here", false), None);
        assert_eq!(version_in("workerd unknown", true), None);
    }

    #[test]
    fn tags_name_their_version() {
        let tv = |i, a| tag_version(i, a);
        assert_eq!(
            tv("pgvector/pgvector:0.8.7-pg16@sha256:abc", "pg").as_deref(),
            Some("16")
        );
        assert_eq!(
            tv("ghcr.io/open-webui/open-webui:v0.13.5@sha256:e0", "").as_deref(),
            Some("v0.13.5")
        );
        assert_eq!(
            tv("registry:5000/ntfy:v2.38.2", "").as_deref(),
            Some("v2.38.2")
        );
        assert_eq!(tv("ghcr.io/open-webui/open-webui:main", ""), None);
        assert_eq!(tv("ghcr.io/open-webui/open-webui@sha256:e0", ""), None);
    }

    /// The pin each row's minimum was taken from, read from its file.
    fn pins(row: &Minimum) -> Vec<String> {
        const LOCKS: [&str; 2] = [
            include_str!("../../../executor/package-lock.json"),
            include_str!("../../../runtime/package-lock.json"),
        ];
        if let Some((service, after)) = row.image {
            return compose_images(crate::up::COMPOSE_YAML, service)
                .iter()
                .map(|i| tag_version(i, after).expect("a pinned version"))
                .collect();
        }
        match row.component {
            "workerd" => LOCKS
                .iter()
                .map(|l| {
                    let v: serde_json::Value = serde_json::from_str(l).unwrap();
                    v["packages"]["node_modules/workerd"]["version"]
                        .as_str()
                        .expect("workerd in the lockfile")
                        .to_string()
                })
                .collect(),
            // Debian's package, which the browser image doesn't pin.
            "Chromium" => vec![],
            other => panic!("{other}: where is it pinned?"),
        }
    }

    #[test]
    fn every_pin_is_at_or_above_its_minimum() {
        for row in MINIMUM_VERSIONS {
            assert!(parse(row.minimum).is_some(), "{}", row.component);
            for pin in pins(row) {
                assert_eq!(
                    below(row, &pin),
                    Some(false),
                    "{} is pinned at {pin}, below its minimum {}",
                    row.component,
                    row.minimum
                );
            }
        }
        // And so `sesh up` starts what this repository ships.
        require_pins(&[crate::up::COMPOSE_YAML]).unwrap();
    }

    #[test]
    fn every_row_names_a_component_the_stack_runs() {
        let services = sesh_core::layout::services(false);
        let per_agent = [
            sesh_core::layout::browser_service(""),
            sesh_core::layout::runtime_service(""),
            "executor-".to_string(),
        ];
        for row in MINIMUM_VERSIONS {
            assert!(!row.why.is_empty(), "{}", row.component);
            match &row.read {
                Read::Tag | Read::Postgres => {
                    let (service, _) = row.image.expect("a tag's service");
                    assert!(services.contains(&service), "{service}");
                    assert!(
                        !compose_images(crate::up::COMPOSE_YAML, service).is_empty(),
                        "{service} has no image in compose.yaml"
                    );
                }
                Read::Command { prefixes, .. } => {
                    for p in *prefixes {
                        assert!(per_agent.iter().any(|a| a == p), "{p}");
                    }
                }
            }
        }
        // The executor's service name, as `sesh up` writes it.
        assert!(include_str!("up/compose.rs").contains("  executor-{n}:"));
    }

    #[test]
    fn up_refuses_a_pin_below_its_minimum_or_with_no_version() {
        let lowered = crate::up::COMPOSE_YAML.replace("open-webui:v0.13.5@", "open-webui:v0.9.10@");
        let e = require_pins(&[&lowered]).unwrap_err().to_string();
        assert!(
            e.contains("Open WebUI v0.9.10 is below sesh's minimum 0.13.5"),
            "{e}"
        );
        assert!(
            e.contains("nothing was started") && e.contains("sesh up"),
            "{e}"
        );
        // An overlay that lowers it is refused too.
        let overlay = "services:\n  ntfy:\n    image: binwiederhier/ntfy:v2.1.0\n";
        let e = require_pins(&[crate::up::COMPOSE_YAML, overlay])
            .unwrap_err()
            .to_string();
        assert!(e.contains("ntfy v2.1.0 is below"), "{e}");
        let floating = crate::up::COMPOSE_YAML.replace("ntfy:v2.38.2@", "ntfy:latest@");
        let e = require_pins(&[&floating]).unwrap_err().to_string();
        assert!(e.contains("names no version"), "{e}");
        let e = require_pins(&[]).unwrap_err().to_string();
        assert!(e.contains("give postgres no image"), "{e}");
    }
}
