//! docs' feature tier (specs/037 contract §13; ADR 0043 d23): its own
//! rules on a real Postgres, through the kernel, with Paperless faked at
//! its seam. The fake answers with every person's documents, whoever is
//! asked about, so what is tested is the gateway's own filtering. Each
//! test names the ledger lines it checks.

use super::DOCS;
use super::client::{TaskState, task_state};
use crate::core::declare::{Ask, CredentialKind, Does, Feature, ToolIn, Whose};
use crate::core::kernel::{Authorised, Refused, Settings};
use crate::core::testing::fakes::{Asked, FakeService};
use crate::core::testing::world::{A1, World, world};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

static REG: &[&Feature] = &[&DOCS];

const ADMIN_PW: &str = "paperless-admin-pw-for-the-test";

/// The conformance walk's seed: an upload being read, its title holding
/// the mark, and a document id (the walk has no Paperless: a call with
/// it fails as the service does, never as another owner's).
pub(super) struct DocsSeed;

pub(super) static SEED: DocsSeed = DocsSeed;

impl crate::core::declare::Seed for DocsSeed {
    fn seed<'a>(
        &'a self,
        cx: &'a mut crate::core::cx::Cx<'_>,
        mark: &'a str,
    ) -> futures_util::future::BoxFuture<
        'a,
        Result<crate::core::declare::Ids, crate::core::cx::Refusal>,
    > {
        Box::pin(async move {
            cx.rows
                .execute(
                    "INSERT INTO docs_uploads (task, title, filename, added_at) \
                     VALUES ('t', $1, 'f.pdf', 0)",
                    &[&format!("Seeded {mark}")],
                )
                .await?;
            Ok(vec![("id", "11".to_string())])
        })
    }
}

/// Paperless, faked: users, tags, documents and reading tasks.
struct Paperless {
    users: Vec<(u64, String, Value)>,
    tags: Vec<(u64, String, Value)>,
    docs: Vec<Value>,
    /// task id -> (document id, status, whether it names the document).
    tasks: Vec<(String, u64, &'static str, bool)>,
    /// The multipart bodies it was given.
    uploads: Vec<String>,
}

fn doc(id: u64, owner: u64, title: &str, file: &str, mime: &str, size: u64) -> Value {
    json!({"id": id, "owner": owner, "title": title, "content": format!("The text of {title}"),
        "tags": [], "created": "2026-01-01", "original_file_name": file, "mime_type": mime,
        "original_size": size})
}

/// The admin is 99, ana's user 2; ben has none yet. Ben's and an
/// unassigned document share titles with what tests file.
fn seeded() -> Paperless {
    Paperless {
        users: vec![
            (99, super::client::ADMIN.into(), json!(null)),
            (2, "sesh-ana".into(), json!(null)),
            (5, "sesh-ana2".into(), json!(null)),
        ],
        // Ben's "Pay" shares a name with what ana files under (F28).
        tags: vec![(1, "Tax".into(), json!(2)), (2, "Pay".into(), json!(3))],
        docs: vec![
            doc(11, 2, "ana payslip", "payslip.pdf", "application/pdf", 6),
            doc(12, 3, "ben medical", "medical.pdf", "application/pdf", 6),
            doc(13, 99, "Nameless scan", "other.pdf", "application/pdf", 6),
            doc(14, 3, "Nameless scan", "nameless.pdf", "application/pdf", 6),
            doc(
                15,
                2,
                "an installer",
                "setup.exe",
                "application/x-msdownload",
                6,
            ),
            doc(21, 2, "slow", "slow.pdf", "application/pdf", 6),
            doc(22, 2, "nameless", "nameless.pdf", "application/pdf", 6),
            doc(23, 2, "broken", "broken.pdf", "application/pdf", 6),
            doc(24, 2, "big", "big.pdf", "application/pdf", 3 << 20),
            doc(25, 5, "ana2's", "x.pdf", "application/pdf", 6),
        ],
        tasks: vec![],
        uploads: vec![],
    }
}

/// A multipart field's text value.
fn field(body: &str, name: &str) -> Vec<String> {
    body.split(&format!("name=\"{name}\""))
        .skip(1)
        .filter_map(|rest| {
            let start = rest.find("\r\n\r\n")? + 4;
            let end = rest[start..].find("\r\n")?;
            Some(rest[start..start + end].to_string())
        })
        .collect()
}

impl Paperless {
    fn answer(&mut self, a: &Asked) -> (u16, Value) {
        if a.basic != Some((super::client::ADMIN.into(), ADMIN_PW.into())) {
            return (401, json!({"detail": "Invalid username/password."}));
        }
        let path: Vec<&str> = a.path.trim_matches('/').split('/').collect();
        let body = a.json();
        match (a.method.as_str(), path.as_slice()) {
            // The admin first, as if the filter were ignored: the gateway
            // must pick the exact name.
            ("GET", ["api", "users"]) => {
                let want = a.param("username__iexact").unwrap_or("");
                let r: Vec<Value> = self
                    .users
                    .iter()
                    .filter(|(id, n, _)| *id == 99 || n.starts_with(want))
                    .map(|(id, n, _)| json!({"id": id, "username": n}))
                    .collect();
                (200, json!({"results": r}))
            }
            ("PATCH", ["api", "users", id]) => {
                let id: u64 = id.parse().unwrap_or(0);
                for u in self.users.iter_mut().filter(|u| u.0 == id) {
                    u.2 = body.clone();
                }
                (200, json!({"id": id}))
            }
            ("POST", ["api", "users"]) => {
                let id = 100 + self.users.len() as u64;
                self.users
                    .push((id, body["username"].as_str().unwrap().into(), body.clone()));
                (201, json!({"id": id}))
            }
            // As the admin: every tag, whoever's, unless an owner is named.
            ("GET", ["api", "tags"]) => {
                let owner = a.param("owner__id").map(|o| json!(o.parse::<u64>().ok()));
                (
                    200,
                    json!({"results": self.tags.iter()
                        .filter(|(_, _, o)| owner.as_ref().is_none_or(|w| w == o))
                        .map(|(id, n, o)| json!({"id": id, "name": n, "owner": o}))
                        .collect::<Vec<_>>()}),
                )
            }
            ("POST", ["api", "tags"]) => {
                let id = 10 + self.tags.len() as u64;
                self.tags.push((
                    id,
                    body["name"].as_str().unwrap().into(),
                    body["owner"].clone(),
                ));
                (201, json!({"id": id}))
            }
            ("GET", ["api", "documents"]) => {
                if a.param("query") == Some("fresh") {
                    return (200, json!({"results": []}));
                }
                (200, json!({"results": self.docs}))
            }
            ("GET", ["api", "documents", id]) => {
                match self
                    .docs
                    .iter()
                    .find(|d| d["id"].as_u64() == id.parse().ok())
                {
                    Some(d) => (200, d.clone()),
                    None => (404, json!({"detail": "Not found."})),
                }
            }
            ("PATCH", ["api", "documents", id]) => {
                for d in self
                    .docs
                    .iter_mut()
                    .filter(|d| d["id"].as_u64() == id.parse().ok())
                {
                    d["owner"] = body["owner"].clone();
                }
                (200, json!({}))
            }
            ("GET", ["api", "documents", id, "download"]) => {
                assert_eq!(a.param("original"), Some("true"));
                (200, json!(format!("file {id}")))
            }
            ("POST", ["api", "documents", "post_document"]) => {
                let text = String::from_utf8_lossy(&a.body).to_string();
                self.uploads.push(text.clone());
                let file = text
                    .split("filename=\"")
                    .nth(1)
                    .and_then(|r| r.split('"').next())
                    .unwrap_or("")
                    .to_string();
                let title = field(&text, "title").pop().unwrap_or_default();
                let id = 500 + self.docs.len() as u64;
                self.docs
                    .push(doc(id, 99, &title, &file, "application/pdf", 6));
                let (status, names) = match file.as_str() {
                    "slow.pdf" => ("STARTED", true),
                    "broken.pdf" => ("FAILURE", true),
                    "nameless.pdf" => ("SUCCESS", false),
                    _ => ("SUCCESS", true),
                };
                let task = format!("task-{id}");
                self.tasks.push((task.clone(), id, status, names));
                (200, json!(task))
            }
            ("GET", ["api", "tasks"]) => {
                let want = a.param("task_id").unwrap_or("");
                let r: Vec<Value> = self
                    .tasks
                    .iter()
                    .filter(|t| t.0 == want)
                    .map(|(t, id, status, names)| {
                        let mut v = json!({"task_id": t, "status": status});
                        if *names {
                            v["related_document"] = json!(id.to_string());
                        }
                        v
                    })
                    .collect();
                (200, json!(r))
            }
            _ => (404, json!({})),
        }
    }

    fn owner_of(&self, id: u64) -> Option<u64> {
        self.docs
            .iter()
            .find(|d| d["id"] == id)
            .and_then(|d| d["owner"].as_u64())
    }
}

struct Served {
    w: World,
    svc: Arc<FakeService>,
    paperless: Arc<Mutex<Paperless>>,
}

impl Served {
    fn uploads(&self) -> usize {
        self.paperless.lock().unwrap().uploads.len()
    }
}

async fn served_with(tune: impl FnOnce(&mut Settings) + 'static) -> Served {
    let paperless = Arc::new(Mutex::new(seeded()));
    let p = paperless.clone();
    let svc = FakeService::start(move |a| {
        let (status, body) = p.lock().unwrap().answer(a);
        (status, serde_json::to_vec(&body).unwrap())
    })
    .await;
    let url = svc.url.clone();
    let w = world(REG, move |s| {
        s.outside.insert("paperless".into(), url);
        tune(s);
    })
    .await;
    w.store.set("DOCS__ADMIN_PASSWORD", ADMIN_PW);
    Served { w, svc, paperless }
}

async fn served() -> Served {
    served_with(|_| {}).await
}

async fn act(w: &World, who: &Authorised, action: &str, args: Value) -> Result<Value, Refused> {
    w.kernel
        .act(who, "docs", action, args)
        .await
        .map(|o| o.result)
}

/// A reference to document `id`, issued to ana's agent.
async fn reference(w: &World, id: u64) -> String {
    let r = act(w, &w.agent("a1", 1), "ref", json!({"id": id}))
        .await
        .unwrap();
    r["ref"].as_str().unwrap().to_string()
}

fn ids(v: &Value) -> Vec<u64> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|d| {
            assert!(d.get("owner").is_none(), "every result is the owner's");
            d["id"].as_u64().unwrap()
        })
        .collect()
}

#[test]
fn the_declaration_is_what_it_should_be() {
    // L-FIL-027 (docs.upload under its own approval behaviour: it never
    // asks and takes no standing rule), L-EGR-030 (a document's reply is
    // limited to 16 MiB)
    assert_eq!(DOCS.id, "docs");
    let ids: Vec<&str> = DOCS.actions.iter().map(|a| a.id).collect();
    assert_eq!(ids, ["search", "get", "upload", "ref"]);
    for a in DOCS.actions {
        assert_eq!(a.surfaces.tool, Some(ToolIn::AnyRun), "{}", a.id);
        assert!(a.surfaces.command.is_none(), "{}", a.id);
        let change = matches!(a.does, Does::Change(_));
        assert_eq!(change, a.id == "upload", "{}", a.id);
    }
    let Does::Change(c) = &DOCS.actions[2].does else {
        panic!("upload is a change")
    };
    assert!(matches!(c.ask, Ask::Never) && !c.standing && !c.confirms);
    let [o] = DOCS.outside else {
        panic!("one service")
    };
    assert_eq!((o.component, o.reply_max), ("paperless", 16 << 20));
    let [cred] = DOCS.credentials else {
        panic!("one credential")
    };
    assert_eq!(
        (cred.name, cred.whose, cred.kind),
        ("ADMIN_PASSWORD", Whose::Install, CredentialKind::Key)
    );
    assert!(DOCS.files.is_some());
    let input = DOCS.actions[2].run.input().unwrap();
    assert_eq!(input["required"], json!(["ref", "title"]));
    assert_eq!(input["properties"]["tags"]["maxItems"], 10);
    assert_eq!(input["properties"]["tags"]["items"]["maxLength"], 50);
}

#[tokio::test]
async fn a_person_sees_their_own_documents_only() {
    // L-ISO-060
    let s = served().await;
    let w = &s.w;
    let (ana, ben) = (w.agent("a1", 1), w.agent("b1", 1));
    let r = act(w, &ana, "search", json!({"query": "x", "limit": 25}))
        .await
        .unwrap();
    // The fake gave everyone's: ana's alone are kept.
    assert_eq!(ids(&r), [11, 15, 21, 22, 23, 24]);
    let asked = s.svc.last();
    assert_eq!(asked.param("query"), Some("x"));
    assert_eq!(asked.param("owner__id__in"), Some("2"));
    assert_eq!(asked.param("page_size"), Some("25"));
    // A document read moments ago is found by title and content.
    let r = act(w, &ana, "search", json!({"query": "fresh", "limit": 2}))
        .await
        .unwrap();
    assert_eq!(ids(&r), [11, 15]);
    assert_eq!(s.svc.last().param("title_content"), Some("fresh"));
    let d = act(w, &ana, "get", json!({"id": 11})).await.unwrap();
    assert_eq!(d["title"], "ana payslip");
    assert_eq!(d["content"], "The text of ana payslip");
    assert!(d.get("owner").is_none());
    // Another person's, an unassigned one and none at all read alike.
    for (who, id) in [(&ana, 12), (&ana, 13), (&ana, 25), (&ana, 999), (&ben, 11)] {
        let e = act(w, who, "get", json!({"id": id})).await.unwrap_err();
        assert_eq!((e.status, e.message.as_str()), (404, "not found"), "{id}");
        let e = act(w, who, "ref", json!({"id": id})).await.unwrap_err();
        assert_eq!(e.status, 404, "{id}");
    }
    // An owner can't be named.
    let e = act(w, &ben, "search", json!({"query": "x", "owner": "ana"}))
        .await
        .unwrap_err();
    assert_eq!(e.status, 400);
}

#[tokio::test]
async fn the_persons_account_is_matched_exactly_or_made_and_no_password_leaks() {
    // L-ISO-060 (one Paperless user per person, by exact name), L-SEC-031
    let s = served().await;
    let w = &s.w;
    // ana is 2, not the admin listed first, nor ana2.
    act(w, &w.agent("a1", 1), "search", json!({"query": "x"}))
        .await
        .unwrap();
    assert_eq!(s.svc.seen()[0].param("username__iexact"), Some("sesh-ana"));
    // ben has none: one is made, active, with a password nobody keeps.
    let r = act(w, &w.agent("b1", 1), "search", json!({"query": "x"}))
        .await
        .unwrap();
    assert_eq!(r, json!([]));
    let made = s
        .paperless
        .lock()
        .unwrap()
        .users
        .iter()
        .find(|u| u.1 == "sesh-ben")
        .cloned()
        .unwrap();
    assert_eq!(made.2["is_active"], true);
    let pw = made.2["password"].as_str().unwrap().to_string();
    assert_eq!(pw.len(), 64);
    let audit = json!(w.db.audit_rows().await).to_string();
    for secret in [ADMIN_PW, &pw] {
        assert!(!audit.contains(secret) && !r.to_string().contains(secret));
    }
    assert!(
        s.svc
            .seen()
            .iter()
            .all(|a| a.user() == Some(super::client::ADMIN)),
        "every request is the admin's"
    );
}

#[test]
fn text_is_cut_and_task_state_is_read_from_each_shape() {
    // L-OTH-018
    let d = super::client::document(&json!({"id": 1, "title": "t",
        "content": "\u{e9}".repeat(super::client::CONTENT_CAP)}));
    let content = d["content"].as_str().unwrap();
    assert!(content.ends_with("… [cut]") && content.len() <= super::client::CONTENT_CAP + 10);
    let t = "abc";
    assert_eq!(task_state(&json!([]), t), TaskState::Waiting);
    assert_eq!(
        task_state(&json!([{"task_id": "abc", "status": "STARTED"}]), t),
        TaskState::Waiting
    );
    for (list, id) in [
        (
            json!([{"task_id": "abc", "status": "SUCCESS", "related_document": "7"}]),
            7,
        ),
        (
            json!({"results": [{"task_id": "abc", "status": "success", "result": {"document_id": 8}}]}),
            8,
        ),
        (
            json!([{"task_id": "abc", "status": "SUCCESS", "result": "{'document_id': 9}"}]),
            9,
        ),
        (
            json!([{"task_id": "abc", "status": "SUCCESS", "result": "Success. New document id 10 created"}]),
            10,
        ),
    ] {
        assert_eq!(task_state(&list, t), TaskState::Done(id));
    }
    // Another task's entry (a filter Paperless ignored) is not ours.
    assert_eq!(
        task_state(
            &json!([{"task_id": "zzz", "status": "SUCCESS", "related_document": 1}]),
            t
        ),
        TaskState::Waiting
    );
    assert_eq!(
        task_state(
            &json!([{"task_id": "abc", "status": "SUCCESS", "result": null}]),
            t
        ),
        TaskState::Finished
    );
    assert_eq!(
        task_state(
            &json!([{"task_id": "abc", "status": "FAILURE", "result": "bad pdf"}]),
            t
        ),
        TaskState::Failed
    );
}

#[tokio::test]
async fn a_file_reference_is_filed_under_its_owner_with_its_title_and_tags() {
    // L-FIL-026, L-ISO-060 (every upload is given the caller's owner),
    // L-FIL-027 (it asks nobody; audited before it acts, with no title)
    let s = served().await;
    let w = &s.w;
    let r = reference(w, 11).await;
    let o = act(
        w,
        &w.agent("a1", 2),
        "upload",
        json!({"ref": r, "title": "Payslip copy", "tags": ["tax", "pay"]}),
    )
    .await
    .unwrap();
    let id = o["id"].as_u64().unwrap();
    assert_eq!(
        o,
        json!({"id": id, "title": "Payslip copy", "status": "filed"})
    );
    let made = id.to_string();
    assert_eq!(
        w.made("docs", "upload").await.as_deref(),
        Some(made.as_str())
    );
    assert!(w.channel.all().is_empty(), "nobody was asked");
    {
        let p = s.paperless.lock().unwrap();
        assert_eq!(p.owner_of(id), Some(2), "given to ana's user");
        let body = &p.uploads[0];
        assert!(body.contains("filename=\"payslip.pdf\"") && body.contains("file 11"));
        assert_eq!(field(body, "title"), ["Payslip copy"]);
        // "tax" matched her existing tag, whatever its case; "pay" was
        // made, as ana's: ben's tag of that name is not hers (F28).
        assert_eq!(field(body, "tags"), ["1", "12"]);
        assert_eq!(p.tags.last().unwrap().2, json!(2));
    }
    let rows = w.db.audit_rows().await;
    let upload: Vec<&Value> = rows.iter().filter(|r| r["action"] == "upload").collect();
    let outcomes: Vec<&str> = upload
        .iter()
        .map(|r| r["outcome"].as_str().unwrap())
        .collect();
    assert_eq!(outcomes, ["attempted", "allowed"]);
    assert!(!json!(rows).to_string().contains("Payslip copy"));
}

#[tokio::test]
async fn an_upload_takes_only_the_callers_live_reference_of_an_allowed_type() {
    // L-ISO-063 (docs: only the caller's live reference of an allowed
    // type); a file over docs' limit is refused before it is read
    let s = served_with(|s| {
        s.features.insert("docs".into(), json!({"max_mb": 2}));
    })
    .await;
    let w = &s.w;
    let anas = reference(w, 11).await;
    let refused = |who: Authorised, r: String| {
        let k = w.kernel.clone();
        async move {
            k.act(&who, "docs", "upload", json!({"ref": r, "title": "t"}))
                .await
                .unwrap_err()
        }
    };
    let unknown = (
        400,
        "That file reference is unknown or has expired; nothing was filed.".to_string(),
    );
    let e = refused(w.agent("b1", 1), anas.clone()).await;
    assert_eq!((e.status, e.message), unknown, "another agent's");
    let e = refused(w.agent("a1", 1), "0".repeat(32)).await;
    assert_eq!((e.status, e.message), unknown, "none such");
    let exe = reference(w, 15).await;
    let e = refused(w.agent("a1", 1), exe).await;
    assert_eq!(
        (e.status, e.message.as_str()),
        (
            400,
            "Only a PDF or an image (PNG, JPEG, TIFF) can be filed; nothing was filed."
        )
    );
    let big = reference(w, 24).await;
    let e = refused(w.agent("a1", 1), big).await;
    assert_eq!(
        (e.status, e.message.as_str()),
        (
            400,
            "That file is larger than 2 MB, the most filed; nothing was filed."
        )
    );
    // Expired: unknown.
    w.clock.set(crate::core::testing::world::START + 4000);
    let e = refused(w.agent("a1", 1), anas).await;
    assert_eq!((e.status, e.message), unknown, "expired");
    assert_eq!(s.uploads(), 0, "nothing reached the document service");
    assert!(
        !s.svc.seen().iter().any(|a| a.path.ends_with("/download/")),
        "no file was read"
    );
}

#[tokio::test]
async fn a_documents_bytes_go_only_to_an_owner_who_may_read_it() {
    // L-ISO-061: a reference issued wrongly (to ana's agent, for ben's or
    // an unassigned document) reads nothing.
    let s = served().await;
    let w = &s.w;
    for (n, key) in [(1, "12"), (2, "13"), (3, "not-an-id")] {
        let id = format!("{n:032}");
        w.db.admin(&format!(
            "INSERT INTO file_refs (id, owner, agent, feature, key, name, mime, size, created_at, \
             expires_at) VALUES ('{id}', 'ana', '{A1}', 'docs', '{key}', 'x.pdf', 'application/pdf', \
             6, 0, 9999999999)"
        ))
        .await;
        let e = act(
            w,
            &w.agent("a1", 1),
            "upload",
            json!({"ref": id, "title": "t"}),
        )
        .await
        .unwrap_err();
        assert_eq!(e.status, 404, "{key}");
    }
    assert_eq!(s.uploads(), 0);
    assert!(!s.svc.seen().iter().any(|a| a.path.ends_with("/download/")));
}

#[tokio::test]
async fn a_nameless_finished_upload_is_found_among_unassigned_only() {
    // L-ISO-062: by title and file name together, only among the admin's
    // own documents; never ben's with the same title.
    let s = served().await;
    let w = &s.w;
    let r = reference(w, 22).await;
    let o = act(
        w,
        &w.agent("a1", 1),
        "upload",
        json!({"ref": r, "title": "Nameless scan"}),
    )
    .await
    .unwrap();
    let id = o["id"].as_u64().unwrap();
    assert!(id >= 500, "the new upload, not {id}");
    {
        let p = s.paperless.lock().unwrap();
        assert_eq!(p.owner_of(id), Some(2));
        assert_eq!(p.owner_of(14), Some(3), "ben's is untouched");
        assert_eq!(p.owner_of(13), Some(99), "another file's is untouched");
    }
    let found = s
        .svc
        .seen()
        .into_iter()
        .find(|a| a.param("title__iexact").is_some())
        .unwrap();
    assert_eq!(found.param("owner__id"), Some("99"));
}

#[tokio::test]
async fn same_named_uploads_are_not_given_away() {
    // specs/081 FR-006 (F28): two uploads with the same title and file
    // name, both read and neither named: neither is given to anyone
    // while both are the admin's; once the other has its owner, ana's
    // is hers.
    let s = served().await;
    let w = &s.w;
    // Another person's upload of the same name, read and not yet given.
    s.paperless.lock().unwrap().docs.push(doc(
        30,
        99,
        "Same scan",
        "nameless.pdf",
        "application/pdf",
        6,
    ));
    let r = reference(w, 22).await;
    let o = act(
        w,
        &w.agent("a1", 1),
        "upload",
        json!({"ref": r, "title": "Same scan"}),
    )
    .await
    .unwrap();
    assert_eq!(o["status"], "processing", "{o}");
    let mine = {
        let p = s.paperless.lock().unwrap();
        p.tasks.last().unwrap().1
    };
    {
        let p = s.paperless.lock().unwrap();
        assert_eq!(p.owner_of(30), Some(99), "the other upload isn't ana's");
        assert_eq!(p.owner_of(mine), Some(99), "nor is hers given yet");
    }
    // Still two: tried again later, nothing given.
    let ran = w.kernel.run_deferred().await;
    assert_eq!((ran.done, ran.retried), (0, 1));
    assert_eq!(s.paperless.lock().unwrap().owner_of(30), Some(99));
    // The other is given to its owner: ana's is the only one left.
    s.paperless.lock().unwrap().docs.iter_mut().for_each(|d| {
        if d["id"] == 30 {
            d["owner"] = json!(3);
        }
    });
    w.clock.set(crate::core::testing::world::START + 3600);
    let ran = w.kernel.run_deferred().await;
    assert_eq!(ran.done, 1);
    let p = s.paperless.lock().unwrap();
    assert_eq!(p.owner_of(mine), Some(2));
    assert_eq!(p.owner_of(30), Some(3));
}

#[tokio::test]
async fn a_file_not_read_in_time_is_given_its_owner_later() {
    // contract §10 (docs' deferred work: an item names its upload by id,
    // never content); L-FIL-026
    let s = served().await;
    let w = &s.w;
    let r = reference(w, 21).await;
    let o = act(
        w,
        &w.agent("a1", 1),
        "upload",
        json!({"ref": r, "title": "Slow scan"}),
    )
    .await
    .unwrap();
    assert_eq!(o["status"], "processing");
    let rows =
        w.db.admin_rows("SELECT owner, title FROM docs_uploads")
            .await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get::<_, String>("owner"), "ana");
    let items =
        w.db.admin_rows("SELECT feature, kind, item FROM deferred")
            .await;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].get::<_, String>("kind"), "file");
    assert!(
        items[0]
            .get::<_, String>("item")
            .chars()
            .all(|c| c.is_ascii_digit())
    );
    let doc = {
        let p = s.paperless.lock().unwrap();
        p.tasks.last().unwrap().1
    };
    // Still being read: tried again later.
    let ran = w.kernel.run_deferred().await;
    assert_eq!((ran.done, ran.retried), (0, 1));
    assert_eq!(s.paperless.lock().unwrap().owner_of(doc), Some(99));
    // Read: given ana's user, and forgotten.
    s.paperless.lock().unwrap().tasks.last_mut().unwrap().2 = "SUCCESS";
    w.clock.set(crate::core::testing::world::START + 3600);
    let ran = w.kernel.run_deferred().await;
    assert_eq!(ran.done, 1);
    assert_eq!(s.paperless.lock().unwrap().owner_of(doc), Some(2));
    assert!(
        w.db.admin_rows("SELECT 1 FROM docs_uploads")
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn a_file_paperless_cannot_read_is_refused_in_fixed_words() {
    // L-UNT-042's docs part: nothing of the service's reply is used
    let s = served().await;
    let w = &s.w;
    let r = reference(w, 23).await;
    let e = act(
        w,
        &w.agent("a1", 1),
        "upload",
        json!({"ref": r, "title": "Broken"}),
    )
    .await
    .unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (
            502,
            "The document service couldn't read the file; nothing was filed."
        )
    );
}

#[tokio::test]
async fn without_its_service_or_its_password_nothing_is_done() {
    // L-CNT-036 (feature: how it failed, never where), L-SEC-031
    let w = world(REG, |_| {}).await;
    let e = act(&w, &w.agent("a1", 1), "search", json!({"query": "x"}))
        .await
        .unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (
            503,
            "The document service isn't set up: its admin password is not set. Nothing was done."
        )
    );
    w.store.set("DOCS__ADMIN_PASSWORD", ADMIN_PW);
    let e = act(&w, &w.agent("a1", 1), "search", json!({"query": "x"}))
        .await
        .unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (502, "paperless could not be reached.")
    );
    let s = served().await;
    s.w.store.set("DOCS__ADMIN_PASSWORD", "wrong");
    let e = act(&s.w, &s.w.agent("a1", 1), "search", json!({"query": "x"}))
        .await
        .unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (
            502,
            "The document service refused the gateway's admin account; nothing was done."
        )
    );
}

#[tokio::test]
async fn the_operator_rotates_paperlesss_admin_password_through_this_seam_only() {
    // L-OPS-013 (Paperless's half: the admin found by its exact name, only
    // a password of the generated shape, audited without its value)
    use crate::core::seams::secrets::SecretValue;
    use crate::core::testing::world::ADMIN;
    let s = served().await;
    let new = "N3w-generated_password-0123456789";
    let r =
        s.w.kernel
            .rotate_credential(
                ADMIN,
                "docs",
                "ADMIN_PASSWORD",
                SecretValue::new("x".into()),
            )
            .await;
    assert_eq!(r.unwrap_err().status, 400);
    s.w.kernel
        .rotate_credential(
            ADMIN,
            "docs",
            "ADMIN_PASSWORD",
            SecretValue::new(new.into()),
        )
        .await
        .unwrap();
    let changed: Vec<(String, String)> = s
        .svc
        .seen()
        .into_iter()
        .filter(|a| a.method != "GET")
        .map(|a| (a.method, a.path))
        .collect();
    assert_eq!(
        changed,
        [("PATCH".to_string(), "/api/users/99/".to_string())]
    );
    assert_eq!(s.paperless.lock().unwrap().users[0].2["password"], new);
    let rows = s.w.db.audit_rows().await;
    assert!(rows.iter().all(|r| !r.to_string().contains(new)));
    // No other credential, and no feature's that declares none, is rotated.
    for (f, n) in [("docs", "TOKEN"), ("news", "ADMIN_PASSWORD"), ("nope", "X")] {
        let r =
            s.w.kernel
                .rotate_credential(ADMIN, f, n, SecretValue::new(new.into()))
                .await;
        assert_eq!(r.unwrap_err().status, 404, "{f}.{n}");
    }
}
