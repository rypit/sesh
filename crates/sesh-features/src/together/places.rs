//! The places the features keep in a person's folder, taken together
//! (specs/119, contracts/folder.md "A place").

use sesh_gateway_core::folders::paths;

/// Every feature's places, with the feature that declares each.
fn places() -> Vec<(&'static str, &'static sesh_gateway_core::declare::Place)> {
    crate::REGISTRY
        .iter()
        .chain(crate::TESTS)
        .flat_map(|f| f.keeps.folder.iter().map(move |p| (f.id, p)))
        .collect()
}

/// A place is a plain path ending in `/`, and no feature's place is
/// another's or inside another's: a file belongs to exactly one feature,
/// which is the only one told when it changes.
#[test]
fn no_two_features_places_overlap() {
    let all = places();
    for (id, p) in &all {
        assert!(p.at.ends_with('/'), "{id}'s place {} is a folder", p.at);
        assert!(
            paths::check_prefix(p.at).is_ok(),
            "{id}'s place {} is a plain path",
            p.at
        );
    }
    for (i, (a_id, a)) in all.iter().enumerate() {
        for (b_id, b) in &all[i + 1..] {
            assert!(
                !a.at.starts_with(b.at) && !b.at.starts_with(a.at),
                "{a_id}'s {} and {b_id}'s {} overlap",
                a.at,
                b.at
            );
        }
    }
}

/// A place the person may edit names the action that edits it, and the
/// feature has that action, for a person on a card.
#[test]
fn every_places_edit_names_an_action_of_its_feature() {
    for f in crate::REGISTRY.iter().chain(crate::TESTS) {
        for p in f.keeps.folder {
            let Some(edit) = p.edit else { continue };
            let found = f.offers.actions.iter().find(|a| a.id == edit);
            assert!(
                found.is_some(),
                "{}'s place {} is edited by {edit}, which it doesn't have",
                f.id,
                p.at
            );
        }
    }
}

/// No agent's tool writes a past chat (specs/122 FR-011): `chats/` is one
/// feature's place, no other's place holds it, it has no edit, and that
/// feature offers no change at all. A feature writes only its own
/// places (`cx.folder()`), so only the turn's after-a-turn hook writes
/// there.
#[test]
fn no_agent_tool_writes_a_past_chat() {
    use sesh_gateway_core::declare::Does;
    let holders: Vec<_> = places()
        .into_iter()
        .filter(|(_, p)| "chats/".starts_with(p.at) || p.at.starts_with("chats/"))
        .collect();
    assert_eq!(
        holders.len(),
        1,
        "{:?}",
        holders.iter().map(|h| h.0).collect::<Vec<_>>()
    );
    let (id, place) = holders[0];
    assert_eq!(place.at, "chats/");
    assert!(place.edit.is_none(), "{id}'s chats/ is edited");
    let keeper = crate::REGISTRY.iter().find(|f| f.id == id).unwrap();
    assert!(keeper.keeps.chats, "{id} keeps chats/ but not the chats");
    for a in keeper.offers.actions {
        assert!(
            !matches!(a.does, Does::Change(_)),
            "{id} offers a change: {}",
            a.id
        );
    }
}
