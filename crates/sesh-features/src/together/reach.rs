//! What the features reach, taken together (specs/118, ADR 0112).

/// Five features reach nothing outside sesh, and no model: `job`,
/// `library`, `memory`, `past_chats` and `schedule` declare no outside
/// service, no credential (so no grant), no purpose on the model channel
/// and no session. Every other feature declares what it reaches
/// (specs/118 SC-002). `past_chats` asks the core which chats the chat app
/// still holds (`cx.chats()`, specs/122), and the core asks.
#[test]
fn five_features_reach_nothing_outside_sesh() {
    let mut none: Vec<&str> = crate::REGISTRY
        .iter()
        .filter(|f| {
            let r = &f.reaches;
            r.outside.is_empty()
                && r.credentials.is_empty()
                && r.purposes.is_empty()
                && r.session.is_none()
        })
        .map(|f| f.id)
        .collect();
    none.sort_unstable();
    assert_eq!(none, ["job", "library", "memory", "past_chats", "schedule"]);
}
