//! A feature's model channel (specs/037 contract §4 `model`; specs/026,
//! ADR 0033): `cx.model.call` runs one of the purposes the feature
//! declared, for the owner the kernel derived, never anyone else's. It
//! offers the model no tools and returns `Untrusted` text or numbers.
//! Each call is one audit row (actor `core`, feature `model`, the purpose
//! as the action) with the owner, the version and byte counts, and no
//! content, on success and on failure. A background purpose waits while
//! any chat's run is in progress.

use super::audit::{Entry, Outcome as Logged, Who};
use super::cx::Owner;
use super::data::{Rows, Scope};
use super::declare::Feature;
use super::kernel::Kernel;
use super::seams::model::{self, CORE_PURPOSES, Content, Failure, Image, Kind, Purpose, Reply};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// A feature's handle on the model channel, for one owner.
pub struct Model<'a> {
    k: &'a Kernel,
    f: &'static Feature,
    owner: &'a Owner,
    rows: Rows<'a>,
}

impl<'a> Model<'a> {
    pub(in crate::core) fn new(
        k: &'a Kernel,
        f: &'static Feature,
        owner: &'a Owner,
        rows: Rows<'a>,
    ) -> Self {
        Model { k, f, owner, rows }
    }

    /// Runs `purpose` on this owner's `content`. Refused before anything
    /// is sent unless the feature declared the purpose.
    pub async fn call(
        &self,
        purpose: &'static Purpose,
        content: Content<'_>,
    ) -> Result<Reply, Failure> {
        if !self
            .f
            .reaches
            .purposes
            .iter()
            .any(|p| std::ptr::eq(*p, purpose))
        {
            return Err(Failure::Refused("not a purpose this feature declares"));
        }
        super::cx::not_holding(&self.rows, "a model call");
        self.k
            .model_call(purpose, self.owner.as_str(), content)
            .await
    }
}

/// One self-check's result, for the operator.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub purpose: &'static str,
    pub alias: &'static str,
    pub configured: bool,
    pub ok: bool,
    pub ms: u64,
    pub reason: Option<String>,
}

impl Check {
    pub fn to_json(&self) -> Value {
        json!({"purpose": self.purpose, "alias": self.alias, "configured": self.configured,
            "ok": self.ok, "ms": self.ms, "reason": self.reason})
    }
}

impl Kernel {
    /// One call on the channel, audited without its content.
    pub(in crate::core) async fn model_call(
        &self,
        purpose: &'static Purpose,
        owner: &str,
        content: Content<'_>,
    ) -> Result<Reply, Failure> {
        let started = Instant::now();
        let ch = &self.seams.model;
        let (bytes, images) = model::sizes(purpose, owner, &content, ch.limit(purpose.alias));
        let wait = async {
            if purpose.background {
                self.chats_quiet().await;
            }
        };
        let result = ch.send(purpose, owner, &content, wait).await;
        let (outcome, reason, out) = match &result {
            Ok(r) => (Logged::Allowed, None, model::out(r)),
            Err(f) => (Logged::Failed, Some(f.reason()), 0),
        };
        let mut e = Entry::new(Who::Core, outcome);
        e.owner = Some(owner.to_string());
        e.feature = Some("model".into());
        e.action = Some(purpose.name.into());
        e.args = json!({"version": purpose.version, "bytes_in": bytes, "images": images,
            "out": out, "ms": started.elapsed().as_millis() as u64});
        e.reason = reason;
        // A record of a call already made: it never stops the answer.
        self.audit.note(&e).await;
        result
    }

    /// Returns once no chat's run is in progress (a background purpose's
    /// wait); the purpose's own time bounds it.
    async fn chats_quiet(&self) {
        loop {
            let busy = async {
                let mut c = self.pool.sweep().await.ok()?;
                let tx = c.begin(Scope::all_owners()).await.ok()?;
                let r = tx
                    .rows()
                    .query_one(
                        "SELECT EXISTS (SELECT 1 FROM runs WHERE started_by = 'chat' \
                         AND state = 'running') AS busy",
                        &[],
                    )
                    .await
                    .ok()?;
                Some(r.get::<_, bool>("busy"))
            }
            .await
            .unwrap_or(false);
            if !busy {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// The channel's self-checks (`sesh doctor`'s `model-channel`): each
    /// of the core's check purposes whose alias is served, with content of
    /// sesh's own, as owner `sesh`; the others say they are not
    /// configured (L-OPS-015).
    pub async fn model_check(&self) -> Vec<Check> {
        use base64::Engine;
        let png = base64::engine::general_purpose::STANDARD
            .decode(model::CHECK_PNG)
            .unwrap_or_default();
        let image = [Image {
            mime: "image/png",
            bytes: png,
        }];
        let sentence = ["sesh checks that its embedding model answers.".to_string()];
        let passages = [
            "The ferry leaves at 07:40 from the east quay.".to_string(),
            "Check the oil level with the dipstick while the engine is warm.".to_string(),
        ];
        let mut out = vec![];
        for p in CORE_PURPOSES
            .iter()
            .copied()
            .filter(|p| p.name.starts_with("check-"))
        {
            if !self.seams.model.serves(p.alias) {
                out.push(Check {
                    purpose: p.name,
                    alias: p.alias,
                    configured: false,
                    ok: false,
                    ms: 0,
                    reason: Some("not configured".into()),
                });
                continue;
            }
            let started = Instant::now();
            let content = match p.kind {
                Kind::Text => Content::Text {
                    text: "What color is in the image?",
                    images: &image,
                },
                Kind::Vectors => Content::Texts(&sentence),
                Kind::Scores => Content::Rank {
                    query: "how do I check the engine oil level?",
                    passages: &passages,
                },
            };
            let r = self.model_call(p, "sesh", content).await;
            out.push(Check {
                purpose: p.name,
                alias: p.alias,
                configured: true,
                ok: r.is_ok(),
                ms: started.elapsed().as_millis() as u64,
                reason: r.err().map(|f| f.reason()),
            });
        }
        out
    }
}
