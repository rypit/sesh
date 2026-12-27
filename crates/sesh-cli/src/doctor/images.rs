//! The images the stack runs (specs/073 US3, US6): each service runs the
//! image the Compose files name (`images`), and sesh's own images, built
//! on this machine, are fresh enough to carry their distributions'
//! security fixes (`image-age`).

use super::Check;
use crate::host::compose::{Compose, ServiceState};

/// Days after which a browser image is old: Chromium's fixes come only
/// with a rebuild, and it renders untrusted pages.
pub const BROWSER_DAYS: u64 = 14;
/// Days after which sesh's other own images are old.
pub const OWN_DAYS: u64 = 30;

/// Whether a service runs one of sesh's own images, built here (not an
/// adopted service's, pinned by digest and kept current by Dependabot).
fn own(service: &str) -> bool {
    // The gateway's image runs the forwarders and the proxies too.
    service == "gateway"
        || service.ends_with("-port")
        || service.ends_with("-out")
        || ["executor-", "runtime-", "browser-"]
            .iter()
            .any(|p| service.starts_with(p))
}

/// Fails when a running service's image isn't the one the Compose files
/// name: a container left from a stack started with another image.
pub fn images_check(states: &[ServiceState], compose: &dyn Compose) -> Check {
    const ID: &str = "images";
    let named = match compose.configured_images() {
        Ok(n) => n,
        Err(e) => {
            return Check::warn(
                ID,
                format!("can't read the images the Compose files name: {e}"),
                "run `sesh up`",
            );
        }
    };
    let other: Vec<String> = states
        .iter()
        .filter_map(|s| {
            let (_, want) = named.iter().find(|(n, _)| *n == s.service)?;
            (s.image != *want).then(|| format!("{} runs {}, not {want}", s.service, s.image))
        })
        .collect();
    if other.is_empty() {
        Check::pass(ID, "each service runs the image sesh names")
    } else {
        Check::fail(
            ID,
            other.join("; "),
            "run `sesh up`, which recreates each service from the image sesh names",
        )
    }
}

/// Warns when one of sesh's own images is older than its limit.
pub fn image_age_check(states: &[ServiceState], compose: &dyn Compose) -> Check {
    const ID: &str = "image-age";
    let now = crate::secrets::now_secs();
    let mut images: Vec<(&str, u64)> = vec![];
    for s in states.iter().filter(|s| own(&s.service)) {
        let limit = if s.service.starts_with("browser-") {
            BROWSER_DAYS
        } else {
            OWN_DAYS
        };
        match images.iter_mut().find(|(i, _)| *i == s.image) {
            Some((_, l)) => *l = (*l).min(limit),
            None => images.push((&s.image, limit)),
        }
    }
    let mut old = vec![];
    let mut unread = vec![];
    for (image, limit) in images {
        match compose
            .image_created(image)
            .ok()
            .flatten()
            .and_then(|c| days_old(&c, now))
        {
            Some(d) if d > limit => old.push(format!("{image} is {d} days old (over {limit})")),
            Some(_) => {}
            None => unread.push(image.to_string()),
        }
    }
    if !old.is_empty() {
        Check::warn(
            ID,
            old.join("; "),
            "rebuild sesh's images (`make images`, which builds the browser from fresh layers), then run `sesh up`",
        )
    } else if !unread.is_empty() {
        Check::warn(
            ID,
            format!("can't read when these were built: {}", unread.join(", ")),
            "rebuild sesh's images (`make images`), then run `sesh up`",
        )
    } else {
        Check::pass(
            ID,
            format!(
                "sesh's images are fresh (the browser's within {BROWSER_DAYS} days, the rest within {OWN_DAYS})"
            ),
        )
    }
}

/// Fails when a running service of sesh's own runs an image from another
/// build than this command (specs/125, contracts/build-check.md).
pub fn build_check(states: &[ServiceState], compose: &dyn Compose) -> Check {
    const ID: &str = "build";
    let command = crate::build::this_command();
    let mut other = vec![];
    for s in states
        .iter()
        .filter(|s| own(&s.service) || ["converter", "stub-llm"].contains(&s.service.as_str()))
    {
        match compose.image_label(&s.image, crate::build::LABEL) {
            Ok(l) if crate::build::same(l.as_deref().unwrap_or("none"), command) => {}
            Ok(l) => other.push(format!(
                "{} runs {}, built from {}",
                s.service,
                s.image,
                crate::build::short(l.as_deref())
            )),
            Err(e) => other.push(format!("{}: can't read its image's build ({e})", s.service)),
        }
    }
    if other.is_empty() {
        Check::pass(
            ID,
            format!(
                "sesh's images and this command come from the same build, {}",
                crate::build::short(Some(command))
            ),
        )
    } else {
        other.push(format!(
            "this command was built from {}",
            crate::build::short(Some(command))
        ));
        Check::fail(
            ID,
            other.join("; "),
            "run `make setup` in the sesh checkout",
        )
    }
}

/// Days since 1970-01-01 of a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (i64::from(m) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Whole days between an RFC 3339 time (Docker's `Created`) and `now`,
/// or `None` for a time that isn't one.
pub fn days_old(created: &str, now: u64) -> Option<u64> {
    let date = created.get(..10)?;
    let mut parts = date.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let d: u32 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || created.as_bytes().get(10) != Some(&b'T')
    {
        return None;
    }
    let built = days_from_civil(y, m, d);
    let today = i64::try_from(now / 86_400).ok()?;
    Some(u64::try_from(today - built).unwrap_or(0))
}

/// `secs` since the epoch as an RFC 3339 time, to the second (UTC).
#[cfg(test)]
pub fn rfc3339(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // The inverse of `days_from_civil`.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doctor::Status;
    use crate::host::fake::FakeCompose;

    fn stack() -> FakeCompose {
        let c =
            FakeCompose::healthy(&[("litellm", None), ("gateway", None), ("browser-sam", None)]);
        for s in c.services.borrow_mut().iter_mut() {
            match s.service.as_str() {
                "gateway" => s.image = "sha256:aa".into(),
                "browser-sam" => s.image = "sesh-browser:dev".into(),
                _ => {}
            }
        }
        c
    }

    #[test]
    fn dates_are_read_as_docker_gives_them() {
        // 2026-12-13 is day 20_800 since 1970-01-01.
        let now = 20_800 * 86_400 + 3_600;
        assert_eq!(days_old("2026-12-13T01:02:03.123456789Z", now), Some(0));
        assert_eq!(days_old("2026-11-29T23:59:59Z", now), Some(14));
        assert_eq!(days_old("2025-12-13T00:00:00+01:00", now), Some(365));
        assert_eq!(days_old("not a date", now), None);
        assert_eq!(days_old("2026-13-01T00:00:00Z", now), None);
        assert_eq!(rfc3339(now), "2026-12-13T01:00:00Z");
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(days_old(&rfc3339(now), now), Some(0));
    }

    #[test]
    fn a_service_running_another_image_than_sesh_names_fails() {
        let c = stack();
        let states = c.ps().unwrap();
        assert_eq!(images_check(&states, &c).status, Status::Pass);
        // A gateway left from a stack started with an image override.
        *c.configured.borrow_mut() = Some(vec![
            ("gateway".into(), "sha256:bb".into()),
            ("browser-sam".into(), "sesh-browser:dev".into()),
        ]);
        let check = images_check(&states, &c);
        assert_eq!(check.status, Status::Fail);
        assert_eq!(check.detail, "gateway runs sha256:aa, not sha256:bb");
    }

    #[test]
    fn an_old_browser_image_is_warned_of_sooner_than_the_others() {
        let c = stack();
        let states = c.ps().unwrap();
        assert_eq!(image_age_check(&states, &c).status, Status::Pass);
        let now = crate::secrets::now_secs();
        let ago = |d: u64| rfc3339(now - d * 86_400);
        *c.created.borrow_mut() = vec![
            ("sesh-browser:dev".into(), ago(20)),
            ("sha256:aa".into(), ago(20)),
        ];
        let check = image_age_check(&states, &c);
        assert_eq!(check.status, Status::Warn);
        assert_eq!(check.detail, "sesh-browser:dev is 20 days old (over 14)");
        *c.created.borrow_mut() = vec![("sha256:aa".into(), ago(40))];
        assert_eq!(
            image_age_check(&states, &c).detail,
            "sha256:aa is 40 days old (over 30)"
        );
        // An adopted service's age is Dependabot's, not this check's.
        *c.created.borrow_mut() = vec![(states[0].image.clone(), ago(400))];
        assert_eq!(image_age_check(&states, &c).status, Status::Pass);
    }

    #[test]
    fn a_service_of_seshs_own_from_another_build_fails() {
        // specs/125 US2, contracts/build-check.md (sesh doctor).
        let c = stack();
        let states = c.ps().unwrap();
        let check = build_check(&states, &c);
        if crate::build::this_command() != "none" {
            assert_eq!(check.status, Status::Pass, "{}", check.detail);
            assert!(
                check
                    .detail
                    .starts_with("sesh's images and this command come from the same build, ")
            );
        }
        c.labels
            .borrow_mut()
            .push(("sesh-browser:dev".into(), Some("another".into())));
        // An adopted service's image carries no stamp and isn't asked.
        c.labels.borrow_mut().push((states[0].image.clone(), None));
        let check = build_check(&states, &c);
        assert_eq!(check.status, Status::Fail);
        assert!(
            check.detail.starts_with("browser-sam runs sesh-browser:dev, built from another; this command was built from "),
            "{}",
            check.detail
        );
        assert_eq!(
            check.fix.as_deref(),
            Some("run `make setup` in the sesh checkout")
        );
    }
}
