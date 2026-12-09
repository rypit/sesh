//! `agent-identity` (specs/024 FR-036): every agent's display name and
//! persona are within their rules. A user's own settings are checked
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
        let named = agents.iter().filter(|a| a.display_name.is_some()).count();
        return Check::pass(
            ID,
            format!(
                "{} agents: {named} with a name of their own, the rest shown as sesh",
                agents.len()
            ),
        );
    }
    Check::fail(
        ID,
        problems.join("; "),
        "set it again with `sesh agent set <id> --display-name … --persona …`, or clear it with `--no-display-name` or `--no-persona`",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(name: &str) -> sesh_core::Agent {
        sesh_core::Agent {
            name: name.into(),
            token_sha256: "0".repeat(64),
            features: vec!["memory".into()],
            owner: "ana".into(),
            runtime: None,
            scripts: false,
            display_name: None,
            persona: None,
        }
    }

    #[test]
    fn a_name_or_persona_past_its_rule_fails_by_the_agents_id() {
        let config = sesh_core::IdentitySettings::default();
        let ok = identity_check(&config, &[agent("ana-main"), agent("ana-two")]);
        assert_eq!(ok.status, Status::Pass);
        assert!(
            ok.detail.contains("2 agents: 0 with a name"),
            "{}",
            ok.detail
        );
        let mut named = agent("ana-main");
        named.display_name = Some("max".into());
        named.persona = Some("Dry humour.".into());
        assert_eq!(
            identity_check(&config, &[named.clone()]).status,
            Status::Pass
        );

        // Edited by hand past the rule: failed by the agent's id, with the
        // fix, and the persona's own text stays out of the report.
        let mut long = agent("ben-main");
        long.display_name = Some("m".repeat(40));
        let mut wordy = agent("cy-main");
        wordy.persona = Some(format!("SECRET-MANNER {}", "p".repeat(600)));
        let bad = identity_check(&config, &[named, long, wordy]);
        assert_eq!(bad.status, Status::Fail);
        assert!(
            bad.detail.contains("ben-main's display name")
                && bad.detail.contains("cy-main's persona"),
            "{}",
            bad.detail
        );
        assert!(!bad.detail.contains("ana-main"));
        assert!(!bad.detail.contains("SECRET-MANNER"), "{}", bad.detail);
        assert!(bad.fix.unwrap().contains("sesh agent set"));
    }
}
