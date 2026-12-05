//! `minimum-versions` (specs/037 ADR 0043 d28): every security-relevant
//! component runs at or above its pinned minimum
//! (`minimum_versions::MINIMUM_VERSIONS`). A version that can't be read
//! fails too; below a minimum, `sesh doctor` runs nothing else.

use super::*;
use crate::minimum_versions::{Below, FIX, MINIMUM_VERSIONS, Minimum, Read};

pub(super) const ID: &str = "minimum-versions";

/// The check, and whether a component runs below its minimum (then the
/// doctor refuses to run the rest).
pub(super) fn minimum_versions_check(compose: &dyn Compose) -> (Check, bool) {
    let states = match compose.ps() {
        Ok(s) => s,
        Err(e) => {
            return (
                Check::fail(
                    ID,
                    format!("can't read any component's version: can't list the stack: {e}"),
                    "start Docker, then run `sesh up`",
                ),
                false,
            );
        }
    };
    let mut ok = vec![];
    let mut below = vec![];
    let mut unread = vec![];
    for row in MINIMUM_VERSIONS {
        for (service, read) in running_versions(row, &states, compose) {
            match read {
                Err(why) => unread.push(format!("{} ({service}): {why}", row.component)),
                Ok(v) => match crate::minimum_versions::below(row, &v) {
                    Some(false) => ok.push(format!("{} {v}", row.component)),
                    Some(true) => below.push(format!("{} in {service}", Below { row, running: v })),
                    None => unread.push(format!(
                        "{} ({service}): {v} isn't a version",
                        row.component
                    )),
                },
            }
        }
    }
    if !below.is_empty() {
        let mut detail = below.join("; ");
        if !unread.is_empty() {
            detail.push_str(&format!("; can't read {}", unread.join("; ")));
        }
        return (
            Check::fail(
                ID,
                format!("{detail}; sesh doctor runs no other check below a minimum"),
                FIX,
            ),
            true,
        );
    }
    if !unread.is_empty() {
        return (
            Check::fail(
                ID,
                format!("can't read the version of {}", unread.join("; ")),
                "run `sesh up` so every service runs; a component whose version can't be read isn't counted as safe",
            ),
            false,
        );
    }
    (
        Check::pass(ID, format!("at or above the minimums: {}", ok.join(", "))),
        false,
    )
}

/// Each running instance of a component (by service) and its version,
/// or why it can't be read. A per-agent component with no instance has
/// none; every other component always has one.
fn running_versions(
    row: &Minimum,
    states: &[crate::host::compose::ServiceState],
    compose: &dyn Compose,
) -> Vec<(String, Result<String, String>)> {
    let running = |name: &str| {
        states
            .iter()
            .find(|s| s.service == name && s.state == "running")
    };
    match &row.read {
        Read::Tag | Read::Postgres => {
            let (service, after) = row.image.expect("a service's component names its image");
            let read = match running(service) {
                None => Err("isn't running".to_string()),
                Some(s) if matches!(row.read, Read::Tag) => {
                    crate::minimum_versions::tag_version(&s.image, after)
                        .ok_or_else(|| format!("its image {:?} names no version", s.image))
                }
                Some(_) => compose
                    .exec_sql("sesh", crate::minimum_versions::SERVER_VERSION_SQL)
                    .map_err(|e| e.to_string())
                    .and_then(|out| {
                        crate::minimum_versions::version_in(&out, false)
                            .ok_or_else(|| "it reports no version".to_string())
                    }),
            };
            vec![(service.to_string(), read)]
        }
        Read::Command {
            prefixes,
            args,
            dated,
        } => states
            .iter()
            .filter(|s| s.state == "running" && prefixes.iter().any(|p| s.service.starts_with(p)))
            .map(|s| {
                let read = compose
                    .exec(&s.service, args)
                    .map_err(|e| e.to_string())
                    .and_then(|out| {
                        crate::minimum_versions::version_in(&out, *dated)
                            .ok_or_else(|| format!("`{}` names no version", args.join(" ")))
                    });
                (s.service.clone(), read)
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::FakeCompose;

    /// Every pinned service, a browser and an executor, each at its
    /// minimum.
    fn at_minimum() -> FakeCompose {
        let f = FakeCompose::healthy(&[
            ("postgres", None),
            ("infisical", None),
            ("open-webui", None),
            ("litellm", None),
            ("ntfy", None),
            ("browser-house", None),
            ("executor-house", None),
            ("runtime-house", None),
        ]);
        *f.postgres_version.borrow_mut() = Some("16 (Debian)\n".into());
        *f.exec_output.borrow_mut() = vec![
            (
                "chromium --version".into(),
                "Chromium 156 built on Debian\n".into(),
            ),
            ("workerd --version".into(), "workerd 2026-11-25\n".into()),
        ];
        f
    }

    fn set_image(f: &FakeCompose, service: &str, image: &str) {
        f.services
            .borrow_mut()
            .iter_mut()
            .find(|s| s.service == service)
            .unwrap()
            .image = image.into();
    }

    #[test]
    fn a_version_at_the_minimum_passes() {
        let f = at_minimum();
        let (c, below) = minimum_versions_check(&f);
        assert_eq!(c.status, Status::Pass, "{}", c.detail);
        assert!(!below);
        for want in [
            "Postgres 16",
            "Infisical v0.167.15",
            "Open WebUI v0.13.5",
            "LiteLLM v1.111.0",
            "ntfy v2.38.2",
            "Chromium 156",
            "workerd 1.20261125",
        ] {
            assert!(c.detail.contains(want), "{want}: {}", c.detail);
        }
        // Each instance of a per-agent component is asked.
        let calls = f.calls.borrow().join("\n");
        for svc in ["browser-house", "executor-house", "runtime-house"] {
            assert!(calls.contains(&format!("exec {svc} ")), "{svc}: {calls}");
        }
        // With no agent, nothing runs workerd or Chromium: still a pass.
        let core = FakeCompose::healthy(&[
            ("postgres", None),
            ("infisical", None),
            ("open-webui", None),
            ("litellm", None),
            ("ntfy", None),
        ]);
        assert_eq!(minimum_versions_check(&core).0.status, Status::Pass);
    }

    #[test]
    fn a_version_below_fails_naming_the_component() {
        let f = at_minimum();
        set_image(
            &f,
            "open-webui",
            "ghcr.io/open-webui/open-webui:v0.12.9@sha256:00",
        );
        let (c, below) = minimum_versions_check(&f);
        assert_eq!(c.status, Status::Fail);
        assert!(below, "the doctor refuses to run the rest");
        assert!(
            c.detail
                .contains("Open WebUI v0.12.9 is below sesh's minimum 0.13.5 (it is the chat"),
            "{}",
            c.detail
        );
        assert!(c.fix.as_deref().unwrap().contains("sesh up"));
        let f = at_minimum();
        *f.exec_output.borrow_mut() = vec![
            (
                "chromium --version".into(),
                "Chromium 155.0.7000.1 built on Debian\n".into(),
            ),
            ("workerd --version".into(), "workerd 2026-11-24\n".into()),
        ];
        let (c, below) = minimum_versions_check(&f);
        assert!(below);
        for want in [
            "Chromium 155.0.7000.1 is below sesh's minimum 156 (it renders untrusted web pages in each agent's browser) in browser-house",
            "workerd 1.20261124 is below sesh's minimum 1.20261125 (it is the sandbox",
            "untrusted code) in executor-house",
            "untrusted code) in runtime-house",
        ] {
            assert!(c.detail.contains(want), "{want}: {}", c.detail);
        }
        let f = at_minimum();
        *f.postgres_version.borrow_mut() = Some("15.8 (Debian)\n".into());
        let (c, _) = minimum_versions_check(&f);
        assert!(c.detail.contains("Postgres 15.8 is below"), "{}", c.detail);
    }

    #[test]
    fn a_version_that_cant_be_read_fails() {
        let f = at_minimum();
        set_image(&f, "ntfy", "binwiederhier/ntfy:latest");
        f.services.borrow_mut().retain(|s| s.service != "infisical");
        *f.postgres_version.borrow_mut() = Some(String::new());
        *f.exec_output.borrow_mut() = vec![("chromium --version".into(), "Chromium\n".into())];
        let (c, below) = minimum_versions_check(&f);
        assert_eq!(c.status, Status::Fail);
        assert!(!below, "unknown isn't below: the other checks still run");
        for want in [
            "ntfy (ntfy): its image \"binwiederhier/ntfy:latest\" names no version",
            "Infisical (infisical): isn't running",
            "Postgres (postgres): it reports no version",
            "Chromium (browser-house): `chromium --version` names no version",
            "workerd (executor-house)",
        ] {
            assert!(c.detail.contains(want), "{want}: {}", c.detail);
        }
        // And a stack with nothing running.
        let (c, _) = minimum_versions_check(&FakeCompose::default());
        assert_eq!(c.status, Status::Fail, "an empty stack proves nothing");
    }
}
