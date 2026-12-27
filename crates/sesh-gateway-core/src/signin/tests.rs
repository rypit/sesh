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

// ---------- passkeys (T017) ----------

use authenticator::Passkey;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use serde_json::Value;

const APP: &str = "https://chat.test";

async fn pw() -> World {
    world(REG, |s| {
        s.app_origins = vec!["http://127.0.0.1:31337".into(), APP.into()];
    })
    .await
}

/// `owner` with a passkey made through their first link: the passkey
/// and the sign-in's token.
async fn first_passkey(k: &Kernel, owner: &str) -> (Passkey, String) {
    let link = k.first_link(&Owner(owner.into())).await.unwrap();
    let options = k.first_passkey_begin(&link).await.unwrap();
    let mut p = Passkey::new(APP);
    let t = k
        .first_passkey_finish(&link, &p.create(&options), "iPhone")
        .await
        .unwrap();
    (p, t)
}

/// A passkey sign-in with `p` from client `c`.
async fn passkey_sign_in(k: &Kernel, p: &mut Passkey, c: &str) -> Result<String, Refused> {
    let options = k.passkey_signin_begin(c).await?;
    k.passkey_signin_finish(&p.get(&options), c, "Mac").await
}

#[test]
fn the_relying_party_is_the_first_https_origins_host() {
    let o = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(
        passkey::relying_party(&o(&[
            "http://127.0.0.1:31337",
            "https://Chat.Example.ts.net:8443",
            "https://other.test"
        ])),
        "chat.example.ts.net"
    );
    assert_eq!(passkey::relying_party(&o(&[])), "localhost");
    assert_eq!(
        passkey::relying_party(&o(&["http://127.0.0.1:31337"])),
        "localhost"
    );
    assert_eq!(
        passkey::relying_party(&o(&["https://192.0.2.7"])),
        "localhost",
        "an address is no relying party"
    );
}

#[tokio::test]
async fn a_first_link_makes_a_passkey_that_signs_in_with_no_user_name() {
    let w = pw().await;
    let k = &w.kernel;
    let link = k.first_link(&ana()).await.unwrap();
    let options = k.first_passkey_begin(&link).await.unwrap();
    // Discoverable, with the person verified, for this relying party.
    assert_eq!(options["rp"]["id"], "chat.test");
    assert_eq!(options["user"]["name"], "ana");
    let sel = &options["authenticatorSelection"];
    assert_eq!(sel["residentKey"], "required");
    assert_eq!(sel["userVerification"], "required");
    assert_eq!(
        B64.decode(options["user"]["id"].as_str().unwrap())
            .unwrap()
            .len(),
        16,
        "a UUID"
    );
    let mut p = Passkey::new(APP);
    let t = k
        .first_passkey_finish(&link, &p.create(&options), "iPhone")
        .await
        .unwrap();
    assert_eq!(k.signed_in(&t).await.unwrap().owner, ana());
    assert_eq!(k.first_link_owner(&link).await, Err(Refused::Link), "spent");
    let m = k.methods(&ana()).await.unwrap();
    assert_eq!(m.len(), 1);
    assert_eq!(m[0]["kind"], "passkey");
    assert_eq!(m[0]["device"], "iPhone");
    // The spent link makes no second passkey.
    assert_eq!(
        k.first_passkey_begin(&link).await.err(),
        Some(Refused::Link)
    );
    // Signing in names no one: the passkey does.
    let options = k.passkey_signin_begin("c1").await.unwrap();
    assert_eq!(options["rpId"], "chat.test");
    assert_eq!(options["userVerification"], "required");
    assert!(
        options
            .get("allowCredentials")
            .and_then(Value::as_array)
            .is_none_or(Vec::is_empty),
        "{options}"
    );
    let t = k
        .passkey_signin_finish(&p.get(&options), "c1", "Mac")
        .await
        .unwrap();
    let s = k.signed_in(&t).await.unwrap();
    assert_eq!((s.owner, s.device.as_str()), (ana(), "Mac"));
    assert_eq!(s.checked_at, START, "a passkey is a fresh check");
    let m = k.methods(&ana()).await.unwrap();
    assert!(m[0]["used_at"].is_string());
    // What is kept and audited holds no challenge and no credential.
    let kept =
        w.db.admin_rows("SELECT credential::text AS c, cred_id FROM signin_methods")
            .await;
    let c: String = kept[0].get("c");
    assert!(!c.contains(options["challenge"].as_str().unwrap()));
    assert_eq!(kept[0].get::<_, String>("cred_id"), B64.encode(&p.id));
    let audit =
        w.db.admin_rows(
            "SELECT action, args_summary::text AS a, coalesce(reason, '') AS r FROM audit \
             WHERE feature = 'signin'",
        )
        .await;
    let actions: Vec<String> = audit.iter().map(|r| r.get("action")).collect();
    assert!(
        actions.contains(&"first-passkey".to_string()),
        "{actions:?}"
    );
    assert!(actions.contains(&"passkey".to_string()), "{actions:?}");
    let id = B64.encode(&p.id);
    for r in &audit {
        let a: String = r.get("a");
        let why: String = r.get("r");
        assert!(!a.contains(&id) && !why.contains(&id));
        assert!(!a.contains(options["challenge"].as_str().unwrap()));
    }
}

#[tokio::test]
async fn a_replayed_assertion_or_a_counter_that_did_not_move_is_refused() {
    let w = pw().await;
    let k = &w.kernel;
    let link = k.first_link(&ana()).await.unwrap();
    let options = k.first_passkey_begin(&link).await.unwrap();
    let mut p = Passkey::new(APP);
    p.counter = Some(4);
    let made = p.create(&options);
    k.first_passkey_finish(&link, &made, "iPhone")
        .await
        .unwrap();
    // The same creation again: its challenge is spent.
    let again = k.first_link(&ana()).await.unwrap();
    assert_eq!(
        k.first_passkey_finish(&again, &made, "iPhone").await,
        Err(Refused::Wrong)
    );
    let options = k.passkey_signin_begin("c1").await.unwrap();
    let answer = p.get(&options);
    k.passkey_signin_finish(&answer, "c1", "Mac").await.unwrap();
    assert_eq!(
        k.passkey_signin_finish(&answer, "c1", "Mac").await,
        Err(Refused::Wrong),
        "a replay finds no challenge"
    );
    // Kept at 6 now. A cloned authenticator: a new challenge, the
    // counter not moved on.
    p.counter = Some(6);
    assert_eq!(passkey_sign_in(k, &mut p, "c1").await.err(), None, "7");
    p.counter = Some(6);
    assert_eq!(
        passkey_sign_in(k, &mut p, "c1").await,
        Err(Refused::Wrong),
        "7 again"
    );
    p.counter = Some(9);
    assert!(passkey_sign_in(k, &mut p, "c1").await.is_ok(), "10");
    // Two uses of one counter at once sign in once.
    let o1 = k.passkey_signin_begin("c1").await.unwrap();
    let o2 = k.passkey_signin_begin("c1").await.unwrap();
    p.counter = Some(10);
    let a1 = p.get(&o1);
    p.counter = Some(10);
    let a2 = p.get(&o2);
    let (r1, r2) = tokio::join!(
        k.passkey_signin_finish(&a1, "c1", "a"),
        k.passkey_signin_finish(&a2, "c1", "b")
    );
    assert_eq!(
        [r1.is_ok(), r2.is_ok()].iter().filter(|x| **x).count(),
        1,
        "{r1:?} {r2:?}"
    );
    assert_eq!(k.passkeys.len(), 0, "each ceremony used once");
}

#[tokio::test]
async fn another_persons_passkey_signs_in_as_its_owner_only() {
    let w = pw().await;
    let k = &w.kernel;
    let (ana_key, _) = first_passkey(k, "ana").await;
    let (mut ben_key, _) = first_passkey(k, "ben").await;
    // Ben's key under ana's credential id: the user handle and the
    // signature are not ana's.
    let ana_id = ana_key.id.clone();
    let ben_id = std::mem::replace(&mut ben_key.id, ana_id);
    assert_eq!(
        passkey_sign_in(k, &mut ben_key, "c1").await,
        Err(Refused::Wrong)
    );
    // Ana's credential id and ana's user handle, signed by ben's key.
    ben_key.user = ana_key.user.clone();
    assert_eq!(
        passkey_sign_in(k, &mut ben_key, "c1").await,
        Err(Refused::Wrong)
    );
    // Ben's own passkey, naming ana's user handle.
    ben_key.id = ben_id;
    assert_eq!(
        passkey_sign_in(k, &mut ben_key, "c1").await,
        Err(Refused::Wrong)
    );
    // Ben's as it is: ben.
    let (mut ben_key2, _) = (ben_key, ());
    let ben_user = {
        let rows = w
            .db
            .admin_rows("SELECT credential->>'user' AS u FROM signin_methods WHERE owner = 'ben'")
            .await;
        B64.decode(rows[0].get::<_, String>("u")).unwrap()
    };
    ben_key2.user = ben_user;
    let t = passkey_sign_in(k, &mut ben_key2, "c2").await.unwrap();
    assert_eq!(k.signed_in(&t).await.unwrap().owner, Owner("ben".into()));
}

#[tokio::test]
async fn an_unknown_passkey_answers_as_a_wrong_password_and_is_slowed() {
    let w = pw().await;
    let k = &w.kernel;
    first_passkey(k, "ana").await;
    let mut stranger = Passkey::new(APP);
    stranger.user = vec![7; 16];
    for _ in 0..FREE_FAILURES {
        assert_eq!(
            passkey_sign_in(k, &mut stranger, "c9").await,
            Err(Refused::Wrong)
        );
    }
    // Slowed by client, before any options are given.
    assert_eq!(k.passkey_signin_begin("c9").await, Err(Refused::Slowed(1)));
    assert!(k.passkey_signin_begin("c8").await.is_ok());
    // A body that is no passkey's answer at all counts too.
    w.clock.set(START + 120);
    for bad in [json!({}), json!({"response": "x"}), json!("text")] {
        assert_eq!(
            k.passkey_signin_finish(&bad, "c7", "d").await,
            Err(Refused::Wrong)
        );
    }
    let audit =
        w.db.admin_rows(
            "SELECT owner, reason FROM audit WHERE feature = 'signin' AND action = 'passkey'",
        )
        .await;
    assert_eq!(audit.len(), FREE_FAILURES as usize + 3);
    for r in &audit {
        assert_eq!(r.get::<_, Option<String>>("owner"), None);
        assert_eq!(
            r.get::<_, Option<String>>("reason").as_deref(),
            Some("signin-failed")
        );
    }
}

#[tokio::test]
async fn a_passkey_without_user_verification_is_refused() {
    let w = pw().await;
    let k = &w.kernel;
    let link = k.first_link(&ana()).await.unwrap();
    let options = k.first_passkey_begin(&link).await.unwrap();
    let mut p = Passkey::new(APP);
    p.verified = false;
    assert_eq!(
        k.first_passkey_finish(&link, &p.create(&options), "d")
            .await,
        Err(Refused::Wrong)
    );
    assert_eq!(k.first_link_owner(&link).await, Ok(ana()), "not spent");
    let options = k.first_passkey_begin(&link).await.unwrap();
    p.verified = true;
    k.first_passkey_finish(&link, &p.create(&options), "d")
        .await
        .unwrap();
    p.verified = false;
    assert_eq!(passkey_sign_in(k, &mut p, "c1").await, Err(Refused::Wrong));
    p.verified = true;
    assert!(passkey_sign_in(k, &mut p, "c1").await.is_ok());
}

#[tokio::test]
async fn a_wrong_origin_or_relying_party_is_refused() {
    let w = pw().await;
    let k = &w.kernel;
    let link = k.first_link(&ana()).await.unwrap();
    for (origin, rp) in [
        ("https://evil.test", None),
        ("https://chat.test.evil.test", None),
        ("https://chat.test:444", None),
        (APP, Some("evil.test")),
        (APP, Some("test")),
    ] {
        let options = k.first_passkey_begin(&link).await.unwrap();
        let mut p = Passkey::new(origin);
        p.rp = rp.map(str::to_string);
        assert_eq!(
            k.first_passkey_finish(&link, &p.create(&options), "d")
                .await,
            Err(Refused::Wrong),
            "{origin} {rp:?}"
        );
    }
    let (mut p, _) = first_passkey(k, "ana").await;
    p.origin = "https://evil.test".into();
    assert_eq!(passkey_sign_in(k, &mut p, "c1").await, Err(Refused::Wrong));
    p.origin = APP.into();
    p.rp = Some("evil.test".into());
    assert_eq!(passkey_sign_in(k, &mut p, "c1").await, Err(Refused::Wrong));
    p.rp = None;
    assert!(passkey_sign_in(k, &mut p, "c1").await.is_ok());
}

#[tokio::test]
async fn adding_a_passkey_needs_a_fresh_check_and_a_ceremony_of_its_own() {
    let w = pw().await;
    with_password(&w, "ana", PW).await;
    let k = &w.kernel;
    let t = k.sign_in_password("ana", PW, "c", "Mac").await.unwrap();
    let s = k.signed_in(&t).await.unwrap();
    let options = k.add_passkey_begin(&s).await.unwrap();
    assert_eq!(options["user"]["name"], "ana");
    let mut p = Passkey::new(APP);
    k.add_passkey_finish(&s, &p.create(&options), "MacBook")
        .await
        .unwrap();
    let m = k.methods(&ana()).await.unwrap();
    assert_eq!(m.len(), 2);
    assert!(
        m.iter()
            .any(|x| x["kind"] == "passkey" && x["device"] == "MacBook")
    );
    assert!(passkey_sign_in(k, &mut p, "c").await.is_ok());
    // A second passkey keeps the person's user handle and leaves out the
    // first.
    let options = k.add_passkey_begin(&s).await.unwrap();
    assert_eq!(
        B64.decode(options["user"]["id"].as_str().unwrap()).unwrap(),
        p.user
    );
    let excluded: Vec<&str> = options["excludeCredentials"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert_eq!(excluded, vec![B64.encode(&p.id).as_str()]);
    // The same passkey again is kept once.
    assert_eq!(
        k.add_passkey_finish(&s, &p.create(&options), "again").await,
        Err(Refused::Wrong)
    );
    // Another person's ceremony doesn't add to ana: ben's first link's
    // options, answered to ana's Account.
    let ben_link = k.first_link(&Owner("ben".into())).await.unwrap();
    let theirs = k.first_passkey_begin(&ben_link).await.unwrap();
    assert_eq!(
        k.add_passkey_finish(&s, &Passkey::new(APP).create(&theirs), "x")
            .await,
        Err(Refused::Wrong)
    );
    // A sign-in's challenge makes no passkey.
    let o = k.passkey_signin_begin("c").await.unwrap();
    let mut q = Passkey::new(APP);
    let mut made = q.create(&json!({"user": {"id": B64.encode([1u8; 16])}, "rp": {"id": "chat.test"}, "challenge": o["challenge"]}));
    made["id"] = json!(B64.encode(&q.id));
    assert_eq!(
        k.add_passkey_finish(&s, &made, "x").await,
        Err(Refused::Wrong)
    );
    assert_eq!(k.methods(&ana()).await.unwrap().len(), 2);
    // Past ten minutes: a fresh check first, at either step.
    let begun = k.add_passkey_begin(&s).await.unwrap();
    w.clock.set(START + FRESH_SECS + 1);
    let s = k.signed_in(&t).await.unwrap();
    assert_eq!(k.add_passkey_begin(&s).await, Err(Refused::Fresh));
    assert_eq!(
        k.add_passkey_finish(&s, &Passkey::new(APP).create(&begun), "x")
            .await,
        Err(Refused::Fresh)
    );
    // A passkey sign-in is that check.
    let t = passkey_sign_in(k, &mut p, "c").await.unwrap();
    let s = k.signed_in(&t).await.unwrap();
    assert!(k.add_passkey_begin(&s).await.is_ok());
}

#[tokio::test]
async fn removing_a_method_needs_a_fresh_check_and_never_takes_the_last() {
    // T055: §3's `DELETE /api/methods/{id}`.
    let w = pw().await;
    with_password(&w, "ana", PW).await;
    let k = &w.kernel;
    let t = k.sign_in_password("ana", PW, "c", "Mac").await.unwrap();
    let s = k.signed_in(&t).await.unwrap();
    let only = k.methods(&ana()).await.unwrap();
    assert_eq!(only.len(), 1);
    let pw_id = only[0]["id"].as_str().unwrap().to_string();
    assert_eq!(k.remove_method(&s, &pw_id).await, Err(Refused::Last));
    // A passkey added, the password can go; the passkey then can't.
    let options = k.add_passkey_begin(&s).await.unwrap();
    let mut p = Passkey::new(APP);
    k.add_passkey_finish(&s, &p.create(&options), "iPhone")
        .await
        .unwrap();
    let key_id = k
        .methods(&ana())
        .await
        .unwrap()
        .iter()
        .find(|m| m["kind"] == "passkey")
        .and_then(|m| m["id"].as_str().map(str::to_string))
        .unwrap();
    // Another person's method id is not found, as an unknown one.
    let ben_link = k.first_link(&Owner("ben".into())).await.unwrap();
    k.first_password(&ben_link, PW, "d").await.unwrap();
    let ben_id = k.methods(&Owner("ben".into())).await.unwrap()[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(k.remove_method(&s, &ben_id).await, Err(Refused::NotFound));
    assert_eq!(k.remove_method(&s, "nothing").await, Err(Refused::NotFound));
    assert_eq!(k.methods(&Owner("ben".into())).await.unwrap().len(), 1);
    // Past ten minutes, a fresh check first.
    w.clock.set(START + FRESH_SECS + 1);
    let stale = k.signed_in(&t).await.unwrap();
    assert_eq!(k.remove_method(&stale, &pw_id).await, Err(Refused::Fresh));
    let t = passkey_sign_in(k, &mut p, "c").await.unwrap();
    let s = k.signed_in(&t).await.unwrap();
    k.remove_method(&s, &pw_id).await.unwrap();
    assert_eq!(k.remove_method(&s, &key_id).await, Err(Refused::Last));
    let left = k.methods(&ana()).await.unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0]["kind"], "passkey");
}

#[tokio::test]
async fn only_a_few_password_hashes_run_at_once_and_the_rest_are_slowed() {
    // T058 (review): each Argon2 check holds 19 MiB, so a burst of
    // sign-ins must not run them all at once.
    let w = pw().await;
    with_password(&w, "ana", PW).await;
    let k = &w.kernel;
    let held = k
        .argon
        .try_acquire_many(password::ARGON_AT_ONCE as u32)
        .unwrap();
    assert_eq!(
        k.sign_in_password("ana", PW, "c1", "Mac").await,
        Err(Refused::Slowed(1))
    );
    assert_eq!(
        k.sign_in_password("nobody", PW, "c2", "Mac").await,
        Err(Refused::Slowed(1))
    );
    drop(held);
    assert!(k.sign_in_password("ana", PW, "c1", "Mac").await.is_ok());
}

#[tokio::test]
async fn guessing_the_current_password_on_a_change_is_slowed() {
    // T058 (review): a stolen sign-in can't try passwords freely.
    let w = pw().await;
    with_password(&w, "ana", PW).await;
    let k = &w.kernel;
    let t = k.sign_in_password("ana", PW, "c", "Mac").await.unwrap();
    let s = k.signed_in(&t).await.unwrap();
    for _ in 0..FREE_FAILURES {
        assert_eq!(
            k.set_password(&s, Some("not the password"), "a brand new passphrase")
                .await,
            Err(Refused::Wrong)
        );
    }
    assert_eq!(
        k.set_password(&s, Some(PW), "a brand new passphrase").await,
        Err(Refused::Slowed(1)),
        "slowed even with the right one"
    );
    let failed =
        w.db.admin_rows(
            "SELECT count(*) FROM audit WHERE action = 'set-password' AND reason = 'signin-failed'",
        )
        .await[0]
            .get::<_, i64>(0);
    assert_eq!(failed, FREE_FAILURES as i64);
}

#[tokio::test]
async fn a_first_link_ends_every_sign_in_the_person_had() {
    // T058 (review): the operator's new link is how a person gets back
    // in; a stolen sign-in doesn't outlive it.
    let w = pw().await;
    with_password(&w, "ana", PW).await;
    let k = &w.kernel;
    let old = k.sign_in_password("ana", PW, "c", "Mac").await.unwrap();
    let link = k.first_link(&ana()).await.unwrap();
    let new = k
        .first_password(&link, "another long passphrase", "iPhone")
        .await
        .unwrap();
    assert!(k.signed_in(&old).await.is_none(), "the old sign-in ended");
    assert!(k.signed_in(&new).await.is_some());
    // The same through a first link's passkey.
    let link = k.first_link(&ana()).await.unwrap();
    let options = k.first_passkey_begin(&link).await.unwrap();
    let mut p = Passkey::new(APP);
    let third = k
        .first_passkey_finish(&link, &p.create(&options), "iPad")
        .await
        .unwrap();
    assert!(k.signed_in(&new).await.is_none());
    assert!(k.signed_in(&third).await.is_some());
}

#[tokio::test]
async fn a_flood_of_passkey_sign_ins_doesnt_shut_out_a_new_one() {
    // T058 (review): a signed-out client filling the waiting sign-in
    // ceremonies pushes out the oldest; a first link's and Account's
    // ceremonies are kept apart.
    let w = pw().await;
    let k = &w.kernel;
    let link = k.first_link(&ana()).await.unwrap();
    let made = k.first_passkey_begin(&link).await.unwrap();
    for i in 0..passkey::CEREMONIES_MAX {
        k.passkey_signin_begin(&format!("c{}", i % 7))
            .await
            .unwrap();
    }
    let options = k.passkey_signin_begin("c-late").await.unwrap();
    // The first link's ceremony still waits, and the newest sign-in's.
    let mut p = Passkey::new(APP);
    k.first_passkey_finish(&link, &p.create(&made), "iPhone")
        .await
        .unwrap();
    assert!(
        k.passkey_signin_finish(&p.get(&options), "c-late", "Mac")
            .await
            .is_ok()
    );
}
