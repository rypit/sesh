//! The agenda card (specs/035 US2): a person's next days of their
//! calendar, in a frame in the chat, opened by a page grant bound to
//! that person and this card, lasting an hour. It reads the calendar as
//! its owner through `connectors/google.rs`, the one module reaching
//! Google, and shows every event's title and place as outside text.

use super::card::words::{Line, Outside, Slot, Time, TimeStyle, Words};
use super::card::{Block, Card, CardKind, Row};
use super::*;
use crate::connectors::google::{AGENDA_DAYS, AGENDA_TEXT, Agenda, When};
use crate::schedule::store::Page;

/// How long the card's grant lasts: an hour, like the memory card.
pub const AGENDA_SECS: u64 = 3600;

/// The most events the card shows; it says how many more there are.
pub const AGENDA_ROWS: usize = 50;

/// The card's address for `owner`'s next `days` days: a new grant, its
/// secret in the fragment.
pub async fn agenda_card(gw: &Gateway, owner: &str, days: u8) -> Option<String> {
    let (grant, secret) = gw
        .schedules
        .grant_for(owner, Page::Agenda, AGENDA_SECS, approvals::now())
        .await
        .ok()?;
    gw.card_grants.hold_days(&grant, days);
    Some(card::address(
        &gw.settings.approvals_base_url,
        CardKind::Agenda,
        &grant,
        &secret,
    ))
}

/// The card of `a`: a heading, then each day that has events, today
/// first, with each event's times, title and place; or the gateway's
/// "Nothing on". Every word is the gateway's but the events' text.
pub(crate) fn card_of(a: &Agenda) -> Card {
    let heading = if a.days == 1 {
        Words::new("Today")
    } else {
        Words::fill("The next {} days", vec![Slot::Num(i64::from(a.days))])
    };
    let mut c = Card::new(CardKind::Agenda, "Calendar").with(Block::Heading(Line::from(heading)));
    if a.events.is_empty() {
        return c.with(Block::Note(Line::from(
            "Nothing on your calendar for these days.",
        )));
    }
    let shown = &a.events[..a.events.len().min(AGENDA_ROWS)];
    let more = (a.events.len() - shown.len()) as u32;
    let mut days: Vec<(jiff::civil::Date, Vec<Row>)> = Vec::new();
    for e in shown {
        let title = if e.title.trim().is_empty() {
            Line::from("(No title)")
        } else {
            Line::from(Outside::new(&e.title, AGENDA_TEXT))
        };
        let when = match (e.start, e.end) {
            (When::At(s), When::At(t)) if t > s => Words::fill(
                "{} – {}",
                vec![
                    Slot::Time(Time::new(s, TimeStyle::Clock)),
                    Slot::Time(Time::new(t, TimeStyle::Clock)),
                ],
            ),
            (When::At(s), _) => Words::fill("{}", vec![Slot::Time(Time::new(s, TimeStyle::Clock))]),
            (When::Day(_), _) => Words::new("All day"),
        };
        let mut sub = Line::from(when);
        if !e.place.trim().is_empty() {
            sub = sub
                .then(Words::new(" · "))
                .then(Outside::new(&e.place, AGENDA_TEXT));
        }
        let row = Row {
            title,
            sub: Some(sub),
            actions: vec![],
            id: None,
        };
        match days.last_mut() {
            Some((d, rows)) if *d == e.date => rows.push(row),
            _ => days.push((e.date, vec![row])),
        }
    }
    let n = days.len();
    for (i, (date, rows)) in days.into_iter().enumerate() {
        // Noon, so the day's heading is the same day wherever it is read.
        let noon = date
            .at(12, 0, 0, 0)
            .to_zoned_datetime(a.tz.clone())
            .map(|z| z.timestamp().as_second())
            .unwrap_or(0);
        c = c
            .with(Block::Day(Time::new(noon, TimeStyle::Day)))
            .with(Block::List {
                rows,
                more: if i + 1 == n { more } else { 0 },
            });
    }
    c
}

async fn owner_of(gw: &Gateway, grant: &str, b: &Value) -> Result<String, Response> {
    let secret = b["secret"].as_str().unwrap_or("");
    match gw
        .schedules
        .grant_owner_for(grant, secret, Page::Agenda, approvals::now())
        .await
    {
        Ok(Some(owner)) => Ok(owner),
        Ok(None) => Err(msg(
            StatusCode::FORBIDDEN,
            "This card expired. Ask your agent to show your calendar again.",
        )),
        Err(_) => Err(msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Your calendar is unavailable.",
        )),
    }
}

/// `GET /agenda-card/{grant}`: the card's shell.
pub(super) async fn agenda_card_page(Path(_grant): Path<String>) -> Response {
    card::page(CardKind::Agenda, "Calendar")
}

/// `POST /agenda-card/{grant}/state`: the person's next days now, read
/// as the grant's owner. The read is recorded first, with nothing of
/// the calendar in it.
pub(super) async fn agenda_card_state(
    State(gw): State<Arc<Gateway>>,
    Path(grant): Path<String>,
    Json(b): Json<Value>,
) -> Response {
    let owner = match owner_of(&gw, &grant, &b).await {
        Ok(o) => o,
        Err(r) => return r,
    };
    if !audit(
        &gw,
        "person",
        Some("calendar"),
        None,
        "allowed",
        "calendar read on the agenda card, by its owner".into(),
    )
    .await
    {
        return msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Your calendar can't be shown: the record of it couldn't be written.",
        );
    }
    let days = gw.card_grants.days(&grant).unwrap_or(AGENDA_DAYS);
    let now = approvals::now() as i64;
    match crate::connectors::google::agenda(&gw, &owner, days, now).await {
        Ok(a) => Json(json!({"html": card::render::card(&card_of(&a))})).into_response(),
        Err(e) if e.contains("isn't connected") || e.contains("revoked") => msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Google isn't connected. Ask your agent to show your calendar again.",
        ),
        Err(_) => msg(
            StatusCode::SERVICE_UNAVAILABLE,
            "Your calendar is unavailable.",
        ),
    }
}

/// The card's fixtures (contracts/screenshots.md): a week with events,
/// and one with none, from fixed mock data at `fixtures::NOW`.
pub(crate) fn fixtures() -> Vec<card::fixtures::Fixture> {
    use card::fixtures::{Fixture, NOW};
    let at = |s: i64| {
        jiff::Timestamp::from_second(NOW + s)
            .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
            .to_string()
    };
    let h = 3600;
    let week = vec![
        json!({"id": "f1", "summary": "Bins out", "start": {"date": "2026-01-15"}, "end": {"date": "2026-01-16"}}),
        json!({"id": "f2", "summary": "Dentist", "location": "Harbour Clinic, 2nd floor",
            "start": {"dateTime": at(h + 2400)}, "end": {"dateTime": at(2 * h + 600)}}),
        json!({"id": "f3", "summary": "Choir rehearsal", "location": "Fennick Hall",
            "start": {"dateTime": at(33 * h)}, "end": {"dateTime": at(34 * h + 1800)}}),
        json!({"id": "f4", "summary": "Parents' evening",
            "start": {"dateTime": at(56 * h)}, "end": {"dateTime": at(57 * h)}}),
    ];
    let utc = jiff::tz::TimeZone::UTC;
    vec![
        Fixture {
            connector: "calendar",
            card: "agenda",
            state: None,
            kind: CardKind::Agenda,
            content: card_of(&Agenda::of(&week, 7, NOW, utc.clone())),
        },
        Fixture {
            connector: "calendar",
            card: "agenda",
            state: Some("empty"),
            kind: CardKind::Agenda,
            content: card_of(&Agenda::of(&[], 7, NOW, utc)),
        },
    ]
}

/// For the frame check (`pages::tests::every_frame_in_the_chat_is_a_card`):
/// the card's `/state` when every event's title and place is `text`.
#[cfg(test)]
pub(crate) async fn hostile_state(text: &str) -> String {
    use crate::connectors::google::fake;
    let f = fake::start().await;
    let gw = Arc::new(crate::calls::tests::gateway(
        crate::audit::Audit::memory(),
        fake::settings(&f.url),
    ));
    fake::connect(&gw, "ana").await;
    let now = approvals::now() as i64;
    f.set_events("ana", tests::events(now, text));
    let url = tests::serve(gw.clone()).await;
    let (grant, secret) = tests::parts(&agenda_card(&gw, "ana", 7).await.unwrap_or_default());
    let (_, v) = tests::state(&url, &grant, &secret).await;
    v["html"].as_str().unwrap_or_default().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Audit;
    use crate::connectors::google::fake;

    pub(super) async fn serve(gw: Arc<Gateway>) -> String {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let app = router(gw);
        tokio::spawn(async move { axum::serve(l, app).await });
        url
    }

    pub(super) fn parts(address: &str) -> (String, String) {
        let (a, secret) = address.split_once('#').unwrap();
        let grant = a.rsplit('/').next().unwrap();
        (grant.to_string(), secret.to_string())
    }

    pub(super) async fn state(url: &str, grant: &str, secret: &str) -> (u16, Value) {
        let r = reqwest::Client::new()
            .post(format!("{url}/agenda-card/{grant}/state"))
            .json(&json!({"secret": secret}))
            .send()
            .await
            .unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(json!({})))
    }

    pub(super) fn events(now: i64, title: &str) -> Vec<Value> {
        let at = |s: i64| jiff::Timestamp::from_second(now + s).unwrap().to_string();
        vec![
            json!({"id": "e1", "summary": title, "location": title,
                "start": {"dateTime": at(3600)}, "end": {"dateTime": at(5400)}}),
            json!({"id": "e2", "summary": "Bins", "start": {"dateTime": at(86_400)},
                "end": {"dateTime": at(87_000)}}),
        ]
    }

    /// A gateway with ana and ben, each with Google connected.
    async fn two_people(f: &fake::Fake, audit: Audit) -> Arc<Gateway> {
        let mut g = crate::calls::tests::gateway(audit, fake::settings(&f.url));
        let mut users = g.users.all();
        let mut ben = users[0].clone();
        ben.name = "ben".into();
        ben.topic = "ben-topic".into();
        users.push(ben);
        g.users = crate::Users::fixed(sesh_core::UsersFile { users });
        fake::connect(&g, "ana").await;
        fake::connect(&g, "ben").await;
        Arc::new(g)
    }

    #[tokio::test]
    async fn the_card_shows_its_owners_days_read_as_them_and_records_the_read() {
        let f = fake::start().await;
        let gw = two_people(&f, Audit::memory()).await;
        let now = approvals::now() as i64;
        f.set_events("ana", events(now, "Dentist"));
        f.set_events("ben", events(now, "Ben's secret meeting"));
        let url = serve(gw.clone()).await;
        let (grant, secret) = parts(&agenda_card(&gw, "ana", 3).await.unwrap());
        let shell = reqwest::get(format!("{url}/agenda-card/{grant}"))
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(shell.contains(card::CARD_JS) && !shell.contains("Dentist"));
        let (s, v) = state(&url, &grant, &secret).await;
        assert_eq!(s, 200, "{v}");
        let html = v["html"].as_str().unwrap();
        card::render::check(html).unwrap();
        assert!(html.contains("<p class=who><span class=\"ico ico-calendar_month\" aria-hidden=true></span>Calendar</p><h1>The next 3 days</h1>"));
        assert!(html.contains("<bdi dir=auto>Dentist</bdi>") && html.contains("Bins"));
        assert!(!html.contains("Ben&#39;s"), "only its owner's: {html}");
        assert!(html.contains("data-style=day") && html.contains("data-style=time"));
        // Read as ana, for three days.
        let calls = f.calls();
        assert_eq!(calls.len(), 1, "{calls:?}");
        assert!(calls[0].starts_with("ana GET /calendar/"), "{calls:?}");
        // One read row, by the person, with nothing of the calendar.
        let rows: Vec<_> = gw
            .audit
            .entries()
            .into_iter()
            .filter(|e| e.connector.as_deref() == Some("calendar"))
            .collect();
        assert_eq!(rows.len(), 1);
        assert_eq!(
            (rows[0].agent.as_str(), rows[0].outcome),
            ("person", "allowed")
        );
        let all = format!("{:?}", gw.audit.entries());
        assert!(!all.contains("Dentist") && !all.contains("Bins"), "{all}");
    }

    #[tokio::test]
    async fn another_persons_or_an_expired_or_a_wrong_grant_shows_nothing() {
        let f = fake::start().await;
        let gw = two_people(&f, Audit::memory()).await;
        let now = approvals::now() as i64;
        f.set_events("ben", events(now, "Ben's secret meeting"));
        let url = serve(gw.clone()).await;
        let (grant, secret) = parts(&agenda_card(&gw, "ana", 7).await.unwrap());
        let (bgrant, bsecret) = parts(&agenda_card(&gw, "ben", 7).await.unwrap());
        // Ana's grant with ben's secret, and ben's with ana's.
        for (g, s) in [
            (grant.as_str(), bsecret.as_str()),
            (bgrant.as_str(), secret.as_str()),
            (grant.as_str(), ""),
            ("nope", secret.as_str()),
        ] {
            let (st, v) = state(&url, g, s).await;
            assert_eq!(st, 403, "{v}");
            assert!(!v.to_string().contains("secret meeting"));
        }
        // A grant for another page (the memory card's) doesn't open it.
        let (mg, ms) = gw
            .schedules
            .grant_for("ben", Page::Memories, 3600, approvals::now())
            .await
            .unwrap();
        assert_eq!(state(&url, &mg, &ms).await.0, 403);
        // Expired.
        let (eg, es) = gw
            .schedules
            .grant_for("ben", Page::Agenda, 1, approvals::now() - 10)
            .await
            .unwrap();
        assert_eq!(state(&url, &eg, &es).await.0, 403);
        assert!(f.calls().is_empty(), "nothing was read: {:?}", f.calls());
    }

    #[tokio::test]
    async fn hostile_titles_and_places_are_shown_escaped_and_marked() {
        let f = fake::start().await;
        let gw = two_people(&f, Audit::memory()).await;
        let url = serve(gw.clone()).await;
        let now = approvals::now() as i64;
        for h in card::fixtures::hostile_texts() {
            f.set_events("ana", events(now, &h));
            let (grant, secret) = parts(&agenda_card(&gw, "ana", 2).await.unwrap());
            let (s, v) = state(&url, &grant, &secret).await;
            assert_eq!(s, 200, "{v}");
            let html = v["html"].as_str().unwrap();
            card::render::check(html).unwrap_or_else(|e| panic!("{h:?}: {e}\n{html}"));
            if h.contains('<') {
                assert!(!html.contains(&h), "{h} drawn as markup");
            }
            if h.contains('\u{202E}') {
                assert!(html.contains("⟦U+202E⟧"), "{html}");
            }
        }
    }

    #[tokio::test]
    async fn no_events_says_so_and_a_failed_record_reads_nothing() {
        let f = fake::start().await;
        let gw = two_people(&f, Audit::memory()).await;
        let url = serve(gw.clone()).await;
        let (grant, secret) = parts(&agenda_card(&gw, "ana", 1).await.unwrap());
        let (s, v) = state(&url, &grant, &secret).await;
        assert_eq!(s, 200, "{v}");
        let html = v["html"].as_str().unwrap();
        assert!(html.contains("<h1>Today</h1>"), "{html}");
        assert!(html.contains("Nothing on your calendar for these days."));
        // The audit log down: nothing is read.
        let f2 = fake::start().await;
        let gw2 = two_people(&f2, Audit::failing_after(0)).await;
        let url2 = serve(gw2.clone()).await;
        let (g2, s2) = parts(&agenda_card(&gw2, "ana", 1).await.unwrap());
        assert_eq!(state(&url2, &g2, &s2).await.0, 503);
        assert!(f2.calls().is_empty());
        // Google disconnected since: the gateway's words.
        gw.google
            .disconnect(&gw.settings.upstreams, &gw.secrets, "ana")
            .await
            .unwrap();
        let (s, v) = state(&url, &grant, &secret).await;
        assert_eq!(s, 503);
        assert_eq!(
            v["message"],
            "Google isn't connected. Ask your agent to show your calendar again."
        );
    }

    #[test]
    fn a_long_agenda_shows_its_first_rows_and_says_how_many_more() {
        let now = card::fixtures::NOW;
        let items: Vec<Value> = (0..60)
            .map(|i| {
                let at = |s: i64| jiff::Timestamp::from_second(now + s).unwrap().to_string();
                json!({"id": format!("e{i}"), "summary": format!("Event {i}"),
                    "start": {"dateTime": at(600 + i * 60)}, "end": {"dateTime": at(900 + i * 60)}})
            })
            .collect();
        let a = Agenda::of(&items, 7, now, jiff::tz::TimeZone::UTC);
        let html = card::render::card(&card_of(&a));
        assert_eq!(html.matches("class=item").count(), AGENDA_ROWS);
        assert!(html.contains("And 10 more"), "{html}");
        // An event with no title, and an all-day one.
        let items = vec![
            json!({"id": "a", "summary": "", "start": {"date": "2026-01-15"}, "end": {"date": "2026-01-16"}}),
        ];
        let html = card::render::card(&card_of(&Agenda::of(
            &items,
            7,
            now,
            jiff::tz::TimeZone::UTC,
        )));
        assert!(
            html.contains("(No title)") && html.contains("All day"),
            "{html}"
        );
    }
}
