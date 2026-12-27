//! specs/123 T010, T015, T026: the sign-in tables, password sign-in,
//! sign-ins and first links.

use super::*;
use crate::testing::probe::PROBE;
use crate::testing::world::{START, World, world};

static REG: &[&crate::declare::Feature] = &[&PROBE];

async fn w() -> World {
    world(REG, |_| {}).await
}

fn ana() -> Owner {
    Owner("ana".into())
}

/// A password set for `owner` straight into the table.
async fn with_password(w: &World, owner: &str, p: &str) {
    let h = password::hash(p).unwrap();
    w.db.admin(&format!(
        "INSERT INTO signin_methods (id, owner, kind, hash, added_at) \
         VALUES ('{}', '{owner}', 'password', '{h}', {START})",
        sesh_core::util::random_hex(16).unwrap()
    ))
    .await;
}

const PW: &str = "correct horse battery";

#[test]
fn a_nobody_hash_is_a_hash() {
    // The unknown name's comparison does the same work as a known one's.
    use argon2::password_hash::phc::PasswordHash;
    let h = PasswordHash::new(password::NOBODY_FOR_TESTS).unwrap();
    assert_eq!(h.algorithm.as_str(), "argon2id");
    assert!(!password::matches(
        "anything at all",
        password::NOBODY_FOR_TESTS
    ));
}

#[test]
fn a_password_is_kept_as_argon2id_and_only_its_own_matches() {
    let h = password::hash(PW).unwrap();
    assert!(h.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"), "{h}");
    assert!(!h.contains(PW));
    assert!(password::matches(PW, &h));
    assert!(!password::matches("correct horse battery!", &h));
    assert_ne!(h, password::hash(PW).unwrap(), "a fresh salt each time");
    assert!(!password::acceptable("eleven char"));
    assert!(password::acceptable("twelve chars"));
    assert!(!password::acceptable(&"x".repeat(PASSWORD_MAX + 1)));
}

#[tokio::test]
async fn the_tables_are_the_owners_and_at_most_one_password_each() {
    let w = w().await;
    with_password(&w, "ana", PW).await;
    with_password(&w, "ben", PW).await;
    // A second password of ana's is refused by the table.
    let h = password::hash(PW).unwrap();
    assert!(
        w.db.admin_try(&format!(
            "INSERT INTO signin_methods (id, owner, kind, hash, added_at) \
             VALUES ('{}', 'ana', 'password', '{h}', {START})",
            sesh_core::util::random_hex(16).unwrap()
        ))
        .await
        .is_err()
    );
    // In ana's transaction, ben's rows are not there.
    let mut c = w.kernel.pool.conn().await.unwrap();
    let tx = c.begin(Scope::owner("ana").unwrap()).await.unwrap();
    for table in ["signin_methods", "signins", "first_links"] {
        let n: i64 = tx
            .rows()
            .query_one(
                &format!("SELECT count(*) AS n FROM {table} WHERE owner = 'ben'"),
                &[],
            )
            .await
            .unwrap()
            .get("n");
        assert_eq!(n, 0, "{table}");
    }
    let n: i64 = tx
        .rows()
        .query_one("SELECT count(*) AS n FROM signin_methods", &[])
        .await
        .unwrap()
        .get("n");
    assert_eq!(n, 1, "ana's own only");
    // Forced row-level security on each.
    for table in ["signin_methods", "signins", "first_links"] {
        let r =
            w.db.admin_rows(&format!(
                "SELECT relforcerowsecurity AS f FROM pg_class WHERE relname = '{table}'"
            ))
            .await;
        assert!(r[0].get::<_, bool>("f"), "{table}");
    }
}

#[tokio::test]
async fn a_password_signs_in_and_the_token_is_kept_only_as_its_hash() {
    let w = w().await;
    with_password(&w, "ana", PW).await;
    let t = w
        .kernel
        .sign_in_password("ana", PW, "10.0.0.1", "Ana's phone")
        .await
        .unwrap();
    assert!(plain_token(&t) && t.len() == 43, "256 bits: {t}");
    let s = w.kernel.signed_in(&t).await.unwrap();
    assert_eq!(s.owner, ana());
    assert_eq!(s.device, "Ana's phone");
    let rows =
        w.db.admin_rows("SELECT token_hash, owner FROM signins")
            .await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get::<_, String>("token_hash"), token_hash(&t));
    let all = w.db.admin_rows("SELECT * FROM signins").await;
    assert!(!format!("{all:?}").contains(&t), "never the token itself");
    // An unknown, empty or odd token is no one.
    for bad in ["", "x", &new_token(), "not a token at all!!"] {
        assert!(w.kernel.signed_in(bad).await.is_none(), "{bad}");
    }
}

#[tokio::test]
async fn a_wrong_name_or_password_answers_alike_and_is_audited_without_it() {
    let w = w().await;
    with_password(&w, "ana", PW).await;
    for (user, pw) in [
        ("ana", "not the password"),
        ("nobody", PW),
        ("ben", PW),
        ("Ana", PW),
        ("", PW),
    ] {
        assert_eq!(
            w.kernel.sign_in_password(user, pw, "c1", "d").await,
            Err(Refused::Wrong),
            "{user}"
        );
    }
    let audit =
        w.db.admin_rows(
            "SELECT reason, args_summary::text AS a, owner FROM audit WHERE feature = 'signin'",
        )
        .await;
    assert_eq!(audit.len(), 5);
    for r in &audit {
        assert_eq!(
            r.get::<_, Option<String>>("reason").as_deref(),
            Some("signin-failed")
        );
        let a: String = r.get("a");
        assert!(!a.contains(PW) && !a.contains("not the password") && !a.contains("ana"));
        assert_eq!(r.get::<_, Option<String>>("owner"), None);
    }
}

#[tokio::test]
async fn failures_slow_the_name_and_the_client_and_a_success_clears_them() {
    let w = w().await;
    with_password(&w, "ana", PW).await;
    let k = &w.kernel;
    for _ in 0..FREE_FAILURES {
        assert_eq!(
            k.sign_in_password("ana", "wrong password", "c1", "d").await,
            Err(Refused::Wrong)
        );
    }
    // Now slowed: even the right password isn't checked.
    assert_eq!(
        k.sign_in_password("ana", PW, "c1", "d").await,
        Err(Refused::Slowed(1))
    );
    // The name is slowed from another client too, and the client for
    // another name.
    assert!(matches!(
        k.sign_in_password("ana", PW, "c2", "d").await,
        Err(Refused::Slowed(_))
    ));
    assert!(matches!(
        k.sign_in_password("ben", PW, "c1", "d").await,
        Err(Refused::Slowed(_))
    ));
    w.clock.set(START + 2);
    assert_eq!(
        k.sign_in_password("ana", "wrong again", "c1", "d").await,
        Err(Refused::Wrong)
    );
    assert_eq!(
        k.sign_in_password("ana", PW, "c1", "d").await,
        Err(Refused::Slowed(2)),
        "each next wait doubles"
    );
    assert_eq!(Slowed::delay(5), 1);
    assert_eq!(Slowed::delay(6), 2);
    assert_eq!(Slowed::delay(20), LONGEST_WAIT_SECS);
    w.clock.set(START + 10);
    assert!(k.sign_in_password("ana", PW, "c1", "d").await.is_ok());
    // Cleared: one more failure doesn't slow.
    assert_eq!(
        k.sign_in_password("ana", "wrong password", "c1", "d").await,
        Err(Refused::Wrong)
    );
    assert!(k.sign_in_password("ana", PW, "c1", "d").await.is_ok());
}

#[tokio::test]
async fn a_sign_in_lasts_thirty_days_from_its_last_use() {
    let w = w().await;
    with_password(&w, "ana", PW).await;
    let k = &w.kernel;
    let t = k.sign_in_password("ana", PW, "c", "d").await.unwrap();
    // Used on day 29: it lasts another thirty.
    w.clock.set(START + 29 * 86_400);
    assert!(k.signed_in(&t).await.is_some());
    w.clock.set(START + 58 * 86_400);
    assert!(k.signed_in(&t).await.is_some());
    // Unused for longer than thirty days: ended.
    w.clock.set(START + 89 * 86_400);
    assert!(k.signed_in(&t).await.is_none());
    w.clock.set(START + 89 * 86_400 + 1);
    assert!(k.signed_in(&t).await.is_none(), "and stays ended");
}

#[tokio::test]
async fn a_use_is_written_at_most_once_a_minute() {
    let w = w().await;
    with_password(&w, "ana", PW).await;
    let k = &w.kernel;
    let t = k.sign_in_password("ana", PW, "c", "d").await.unwrap();
    let used = || async {
        w.db.admin_rows("SELECT used_at FROM signins").await[0].get::<_, i64>("used_at")
    };
    w.clock.set(START + 30);
    k.signed_in(&t).await.unwrap();
    assert_eq!(used().await, START);
    w.clock.set(START + 61);
    k.signed_in(&t).await.unwrap();
    assert_eq!(used().await, START + 61);
}

#[tokio::test]
async fn signing_out_ends_one_and_signing_out_elsewhere_ends_the_rest() {
    let w = w().await;
    with_password(&w, "ana", PW).await;
    with_password(&w, "ben", PW).await;
    let k = &w.kernel;
    let phone = k.sign_in_password("ana", PW, "c", "phone").await.unwrap();
    let laptop = k.sign_in_password("ana", PW, "c", "laptop").await.unwrap();
    let tablet = k.sign_in_password("ana", PW, "c", "tablet").await.unwrap();
    let bens = k.sign_in_password("ben", PW, "c", "ben").await.unwrap();
    let s = k.signed_in(&phone).await.unwrap();
    let listed = k.signins_of(&s).await.unwrap();
    assert_eq!(listed.len(), 3, "ana's alone");
    assert_eq!(listed.iter().filter(|l| l.current).count(), 1);
    assert_eq!(k.sign_out_others(&s).await.unwrap(), 2);
    assert!(k.signed_in(&laptop).await.is_none());
    assert!(k.signed_in(&tablet).await.is_none());
    assert!(k.signed_in(&phone).await.is_some());
    assert!(k.signed_in(&bens).await.is_some(), "another person's stays");
    k.sign_out(&s).await.unwrap();
    assert!(k.signed_in(&phone).await.is_none());
}

#[tokio::test]
async fn a_user_removed_from_the_users_file_is_signed_out_at_their_next_request() {
    let w = w().await;
    with_password(&w, "ana", PW).await;
    let k = &w.kernel;
    let t = k.sign_in_password("ana", PW, "c", "d").await.unwrap();
    w.dir.change(|_, u| u.users.retain(|u| u.name != "ana"));
    assert!(k.signed_in(&t).await.is_none());
    let ended = w.db.admin_rows("SELECT ended_at FROM signins").await;
    assert!(ended[0].get::<_, Option<i64>>("ended_at").is_some());
}

#[tokio::test]
async fn a_new_password_needs_the_old_or_a_fresh_check_and_ends_the_others() {
    let w = w().await;
    with_password(&w, "ana", PW).await;
    let k = &w.kernel;
    let here = k.sign_in_password("ana", PW, "c", "here").await.unwrap();
    let there = k.sign_in_password("ana", PW, "c", "there").await.unwrap();
    let s = k.signed_in(&here).await.unwrap();
    assert_eq!(
        k.set_password(&s, Some("not it"), "a new long password")
            .await,
        Err(Refused::Wrong)
    );
    assert_eq!(
        k.set_password(&s, Some(PW), "short").await,
        Err(Refused::Weak)
    );
    k.set_password(&s, Some(PW), "a new long password")
        .await
        .unwrap();
    assert!(k.signed_in(&there).await.is_none(), "the others end");
    assert!(k.signed_in(&here).await.is_some());
    assert!(k.sign_in_password("ana", PW, "c", "d").await.is_err());
    assert!(
        k.sign_in_password("ana", "a new long password", "c", "d")
            .await
            .is_ok()
    );
    // Past ten minutes, a change without the current password asks for
    // a fresh check.
    w.clock.set(START + FRESH_SECS + 1);
    let s = k.signed_in(&here).await.unwrap();
    assert_eq!(
        k.set_password(&s, None, "yet another long one").await,
        Err(Refused::Fresh)
    );
}

#[tokio::test]
async fn a_first_link_works_once_for_a_day_and_a_newer_one_replaces_it() {
    let w = w().await;
    let k = &w.kernel;
    assert_eq!(
        k.first_link(&Owner("nobody".into())).await,
        Err(Refused::NotFound)
    );
    let old = k.first_link(&ana()).await.unwrap();
    let link = k.first_link(&ana()).await.unwrap();
    assert_eq!(
        k.first_link_owner(&old).await,
        Err(Refused::Link),
        "replaced"
    );
    assert_eq!(k.first_link_owner(&link).await, Ok(ana()));
    assert_eq!(
        k.first_password(&link, "short", "d").await,
        Err(Refused::Weak)
    );
    let t = k.first_password(&link, PW, "phone").await.unwrap();
    assert_eq!(k.signed_in(&t).await.unwrap().owner, ana());
    assert_eq!(k.first_link_owner(&link).await, Err(Refused::Link), "spent");
    assert_eq!(
        k.first_password(&link, PW, "phone").await,
        Err(Refused::Link)
    );
    assert!(k.sign_in_password("ana", PW, "c", "d").await.is_ok());
    // Past its day.
    let late = k.first_link(&ana()).await.unwrap();
    w.clock.set(START + links::LASTS_SECS + 1);
    assert_eq!(k.first_link_owner(&late).await, Err(Refused::Link));
    // Only its hash is kept.
    let all = w.db.admin_rows("SELECT * FROM first_links").await;
    assert!(!format!("{all:?}").contains(&late));
    // Unknown tokens answer alike.
    for bad in ["", "zzz", &new_token()] {
        assert_eq!(k.first_link_owner(bad).await, Err(Refused::Link), "{bad}");
    }
}

#[tokio::test]
async fn two_uses_of_one_link_at_once_sign_in_once() {
    let w = w().await;
    let k = w.kernel.clone();
    let link = k.first_link(&ana()).await.unwrap();
    let (a, b) = tokio::join!(
        k.first_password(&link, PW, "a"),
        k.first_password(&link, "another long password", "b")
    );
    assert_eq!(
        [a.is_ok(), b.is_ok()].iter().filter(|x| **x).count(),
        1,
        "{a:?} {b:?}"
    );
    let n = w.db.admin_rows("SELECT * FROM signins").await.len();
    assert_eq!(n, 1);
}
