//! `agent-identity` (specs/024 FR-036, specs/074): every agent's name
//! and persona are within their rules. A user's own settings are checked
//! when `users.toml` is loaded, which fails the doctor before this.
//! A persona's text is never printed.

use super::*;

pub(super) fn identity_check(
    limits: &sesh_core::IdentitySettings,
    agents: &[sesh_core::Agent],
) -> Check {
    const ID: &str = "agent-identity";
    let problems: Vec<String> = agents
        .iter()
        .filter_map(|a| a.validate_identity(limits).err().map(|e| e.to_string()))
        .collect();
    if problems.is_empty() {
        let named = agents
            .iter()
            .filter(|a| a.name != sesh_core::DEFAULT_AGENT_NAME)
            .count();
        return Check::pass(
            ID,
            format!(
                "{} agents: {named} called something other than sesh",
                agents.len()
            ),
        );
    }
    Check::fail(
        ID,
        problems.join("; "),
        "set it again with `sesh agent set <owner>/<name> --name … --persona …`, or clear the persona with `--no-persona`",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(id: &str, name: &str) -> sesh_core::Agent {
        sesh_core::Agent {
            id: id.into(),
            name: name.into(),
            token_sha256: "0".repeat(64),
            features: vec!["memory".into()],
            owner: "ana".into(),
            runtime: None,
            scripts: false,
            persona: None,
        }
    }

    const ANA: &str = "0b7c2a4e-5f61-4d3a-9e8b-1c2d3e4f5a6b";
    const BEN: &str = "6f1e9d20-3a4b-4c5d-8e6f-7a8b9c0d1e2f";
    const CY: &str = "9a8b7c6d-5e4f-4a3b-8c2d-1e0f9a8b7c6d";

    #[test]
    fn a_name_or_persona_past_its_rule_fails_by_the_agents_id() {
        let config = sesh_core::IdentitySettings::default();
        let ok = identity_check(&config, &[agent(ANA, "sesh"), agent(BEN, "sesh")]);
        assert_eq!(ok.status, Status::Pass);
        assert!(
            ok.detail
                .contains("2 agents: 0 called something other than sesh"),
            "{}",
            ok.detail
        );
        let mut named = agent(ANA, "max");
        named.persona = Some("Dry humour.".into());
        assert_eq!(
            identity_check(&config, &[named.clone()]).status,
            Status::Pass
        );

        // Edited by hand past the rule: failed by the agent's id, with the
        // fix, and the persona's own text stays out of the report.
        let long = agent(BEN, &"m".repeat(40));
        let mut wordy = agent(CY, "sesh");
        wordy.persona = Some(format!("SECRET-MANNER {}", "p".repeat(600)));
        let bad = identity_check(&config, &[named, long, wordy]);
        assert_eq!(bad.status, Status::Fail);
        assert!(
            bad.detail.contains(&format!("{BEN}'s name"))
                && bad.detail.contains(&format!("{CY}'s persona")),
            "{}",
            bad.detail
        );
        assert!(!bad.detail.contains(ANA));
        assert!(!bad.detail.contains("SECRET-MANNER"), "{}", bad.detail);
        assert!(bad.fix.unwrap().contains("sesh agent set"));
    }
}
