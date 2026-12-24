//! `own-addresses` (specs/082 FR-006; threat model F25): the home's own
//! address on the internet (its router's WAN address) is refused only
//! when the operator names it in `[gateway] own_addresses` (specs/072
//! FR-006). An agent that reaches public addresses it was given needs it
//! named: the browser (its egress port) and news (a feed's address)
//! each refuse it then. web reaches only SearXNG, so it doesn't count,
//! and no other feature is handed an address (ADR 0112).

use super::*;

/// The features that refuse the home's own addresses where an agent names
/// a public one.
const PUBLIC: [&str; 2] = ["browser", "news"];

pub(super) fn own_addresses_check(
    gateway: &sesh_core::GatewaySettings,
    agents: &[sesh_core::Agent],
) -> Check {
    let n = gateway.own_addresses.len();
    if n > 0 {
        return Check::pass(
            ID,
            format!(
                "{n} address{} named as the home's own, refused like the home network",
                if n == 1 { "" } else { "es" }
            ),
        );
    }
    let reaching: Vec<&str> = PUBLIC
        .into_iter()
        .filter(|f| agents.iter().any(|a| a.features.iter().any(|x| x == f)))
        .collect();
    if reaching.is_empty() {
        return Check::pass(
            ID,
            "no agent has the browser or news: the home's own address isn't needed",
        );
    }
    Check::warn(
        ID,
        format!(
            "[gateway] own_addresses is empty, and agents have {}: a page or a feed could reach the router's outside face",
            reaching.join(", ")
        ),
        "set gateway.own_addresses in sesh.toml to the router's public (WAN) address, e.g. own_addresses = [\"203.0.113.7\"], then `sesh up`",
    )
}

const ID: &str = "own-addresses";

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(features: &[&str]) -> sesh_core::Agent {
        sesh_core::Agent {
            id: "0b7c2a4e-5f61-4d3a-9e8b-1c2d3e4f5a6b".into(),
            name: "sesh".into(),
            token_sha256: "0".repeat(64),
            features: features.iter().map(|f| f.to_string()).collect(),
            owner: "ana".into(),
            runtime: None,
            scripts: false,
            persona: None,
        }
    }

    #[test]
    fn warns_when_empty_and_an_agent_reaches_public_sites() {
        let unset = sesh_core::GatewaySettings::default();
        for f in PUBLIC {
            let c = own_addresses_check(&unset, &[agent(&["memory"]), agent(&[f])]);
            assert_eq!(c.status, Status::Warn, "{f}");
            assert_eq!(c.id, "own-addresses");
            assert!(c.detail.contains(f), "{}", c.detail);
            assert!(
                c.fix.as_deref().unwrap().contains("own_addresses"),
                "{:?}",
                c.fix
            );
        }
    }

    #[test]
    fn passes_when_set_or_when_no_agent_reaches_public_sites() {
        let unset = sesh_core::GatewaySettings::default();
        // schedule is handed no address: it starts on a time (ADR 0112).
        let c = own_addresses_check(&unset, &[agent(&["memory", "web", "schedule"])]);
        assert_eq!(c.status, Status::Pass);
        let set = sesh_core::GatewaySettings {
            own_addresses: vec!["192.0.2.7".parse().unwrap()],
            ..Default::default()
        };
        let c = own_addresses_check(&set, &[agent(&["browser"])]);
        assert_eq!(c.status, Status::Pass);
        assert!(c.detail.contains("1 address"), "{}", c.detail);
    }
}
