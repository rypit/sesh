//! `network-layout` (specs/008): each service is on exactly its networks.

use super::*;

/// The query for Postgres's active login rules, in file order.
pub const HBA_RULES_SQL: &str = "SELECT type, coalesce(user_name[1], ''), coalesce(address, ''), coalesce(netmask, ''), auth_method FROM pg_hba_file_rules ORDER BY line_number";

/// The prefix length of a netmask (`255.255.0.0` → 16; IPv6 too).
pub(super) fn prefix_len(netmask: &str) -> Option<u32> {
    match netmask.parse::<std::net::IpAddr>().ok()? {
        std::net::IpAddr::V4(m) => Some(u32::from(m).count_ones()),
        std::net::IpAddr::V6(m) => Some(u128::from(m).count_ones()),
    }
}

/// specs/008 contracts/cli.md: each running service is on exactly its
/// networks, and Postgres's active login
/// rules bind each login to its own network's current ranges.
#[cfg(test)]
pub(super) fn network_check(config: &Config, compose: &dyn Compose) -> Check {
    network_check_with(config, compose, &[], &[])
}

pub(super) fn network_check_with(
    config: &Config,
    compose: &dyn Compose,
    runtimes: &[String],
    browsers: &[String],
) -> Check {
    let stub = crate::init::is_stub(config);
    let runtimes: Vec<&str> = runtimes.iter().map(String::as_str).collect();
    let browsers: Vec<&str> = browsers.iter().map(String::as_str).collect();
    let install = crate::layout::Install {
        runtimes: &runtimes,
        browsers: &browsers,
        // The test-only inference stack, when this stub stack asked for it.
        inference_stack: crate::inference_stack::selected(config).is_ok_and(|t| !t.is_empty()),
        // A household's router reaches its inference server through its
        // forwarder (specs/073).
        router_out: crate::ways_out::household_router_out(config)
            .ok()
            .flatten()
            .map(|r| r.port),
    };
    let mut problems = vec![];
    match compose.service_networks() {
        Ok(running) => {
            for (svc, nets) in running {
                if svc.starts_with("executor-") || svc == "kiwix" {
                    continue;
                }
                let want = crate::layout::networks_of_with(&svc, stub, &install);
                if want.is_empty() {
                    if svc.starts_with("runtime-") {
                        problems.push(format!("{svc} runs but its agent has no runtime"));
                    }
                    if svc.starts_with("browser-") {
                        problems.push(format!("{svc} runs but its agent has no browser"));
                    }
                    continue;
                }
                for n in &nets {
                    let exec = svc == "gateway" && n.starts_with("exec-");
                    if !exec && !want.contains(n) {
                        problems.push(format!("{svc} is on {n} (expected {})", want.join(", ")));
                    }
                }
                for w in &want {
                    if !nets.iter().any(|n| n == w) {
                        problems.push(format!("{svc} isn't on {w}"));
                    }
                }
            }
        }
        Err(e) => problems.push(format!("can't read the containers' networks: {e}")),
    }
    match compose.exec_sql("sesh", HBA_RULES_SQL) {
        Ok(out) => {
            let rows: Vec<Vec<&str>> = out
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(|l| l.split('|').collect())
                .collect();
            let mut allowed = std::collections::BTreeSet::new();
            for r in &rows {
                if r.len() == 5 && r[0] == "host" && r[4] != "reject" {
                    match prefix_len(r[3]) {
                        Some(p) => {
                            allowed.insert((r[1].to_string(), format!("{}/{p}", r[2])));
                        }
                        None => {
                            problems.push(format!("a login rule for {} has no address range", r[1]))
                        }
                    }
                }
            }
            let mut want = std::collections::BTreeSet::new();
            for (role, _, net) in crate::layout::DB_LOGINS {
                for s in compose.network_subnets(net).unwrap_or_default() {
                    want.insert((role.to_string(), s));
                }
            }
            for (role, range) in allowed.difference(&want) {
                problems.push(format!("a database login rule lets {role} in from {range}"));
            }
            for (role, range) in want.difference(&allowed) {
                problems.push(format!("no database login rule for {role} on {range}"));
            }
            if !rows.last().is_some_and(|r| {
                r.len() == 5 && r[0] == "host" && r[1] == "all" && r[4] == "reject"
            }) {
                problems
                    .push("the database login rules don't end by rejecting everything else".into());
            }
        }
        Err(e) => problems.push(format!("can't read the database login rules: {e}")),
    }
    if problems.is_empty() {
        Check::pass(
            "network-layout",
            "each service is on only its own networks; each database login only from its own",
        )
    } else {
        Check::fail("network-layout", problems.join("; "), "run `sesh up`")
    }
}
