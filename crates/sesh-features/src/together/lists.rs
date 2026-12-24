//! The list card drawn for a real feature's changes (moved from the
//! core's `cards/list.rs`, specs/116).

use sesh_feature_google_contacts::GOOGLE_CONTACTS;
use sesh_gateway_core::cards::Texts;
use sesh_gateway_core::cards::model::render;
use sesh_gateway_core::testing::kept::sample_list;

fn contacts(action: &str) -> &'static sesh_gateway_core::declare::Action {
    GOOGLE_CONTACTS
        .offers
        .actions
        .iter()
        .find(|a| a.id == action)
        .unwrap()
}

#[test]
fn the_card_is_the_sketch_tracker_kinds_rows_and_a_counted_yes() {
    // specs/100 FR-005
    let card = sample_list(&GOOGLE_CONTACTS, contacts("change"), &Texts::Plain).unwrap();
    let html = render::card(&card);
    assert!(html.contains("Make these 6 changes?"), "{html}");
    // The job by name; its steps stay on the job's own card.
    assert!(html.contains("For your job: "));
    assert!(!html.contains("class=track"), "{html}");
    assert!(html.contains("What changes"));
    assert!(html.contains("look at these first"));
    // The mail row, a kind fewer rows make, comes first.
    let mail = html.find("mia@oldwork.example").unwrap();
    let address = html.find("Elvegata 11").unwrap();
    assert!(mail < address);
    assert!(
        html.contains("Elvegata 11, 5003 Skarvik</bdi> → <bdi dir=auto>Fjordveien 40"),
        "{html}"
    );
    assert!(html.contains("name=rows value=1 checked"), "{html}");
    // One unread row starts unticked, and says so on its row only.
    assert!(html.contains("starts unticked"));
    assert!(!html.contains("class=warn"));
    assert!(html.contains("<span data-ticked=rows>5</span>"), "{html}");
    assert!(html.contains("Not now"));
    assert!(!html.contains("Always allow"));
}

#[test]
fn a_rows_outside_text_is_escaped_and_never_a_label() {
    // specs/100 FR-005: a hostile title, value and argument.
    let h = "<script>alert(1)</script>";
    // The core's test feature's rows: the core's own test of this name.
    let card = sample_list(&GOOGLE_CONTACTS, contacts("add"), &Texts::Hostile(h)).unwrap();
    let html = render::card(&card);
    assert!(!html.contains(h));
    assert!(html.contains("&lt;script&gt;"));
}

#[test]
fn new_things_are_counted_as_new() {
    let card = sample_list(&GOOGLE_CONTACTS, contacts("add"), &Texts::Plain).unwrap();
    let html = render::card(&card);
    assert!(html.contains("New contact"), "{html}");
    assert!(html.contains("Lia Holm"));
}
