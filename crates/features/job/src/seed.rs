//! The conformance walk's seed for this feature (specs/116): built for
//! its own tests and, behind the crate's `testing` feature, for the tests
//! of the crate that lists the features. Never part of a gateway.

use futures_util::future::BoxFuture;
use serde_json::json;
use sesh_gateway_core::cx::{Cx, Refusal};

/// The conformance walk's seed: one job of the owner's.
pub(super) struct JobSeed;

pub(super) static SEED: JobSeed = JobSeed;

impl sesh_gateway_core::declare::Seed for JobSeed {
    fn seed<'a>(
        &'a self,
        cx: &'a mut Cx<'_>,
        mark: &'a str,
    ) -> BoxFuture<'a, Result<sesh_gateway_core::declare::Ids, Refusal>> {
        Box::pin(async move {
            use super::plan::{Kind, Planned};
            use sesh_gateway_core::testing::world::{A1, B1};
            let id = sesh_core::util::random_hex(16).unwrap();
            let agent = if cx.owner.as_str() == "ana" { A1 } else { B1 };
            let step = |kind, title: &str| Planned {
                kind,
                title: title.into(),
                about: format!("seeded {mark}"),
                tool: None,
                args: None,
                hours: None,
                question: None,
            };
            super::store::insert(
                &cx.rows,
                &super::store::New {
                    id: &id,
                    agent,
                    chat: None,
                    request: &format!("seeded {mark}"),
                    steps: &[
                        step(Kind::Find, "Look"),
                        step(Kind::Write, "Write"),
                        step(Kind::Final, "Final Review"),
                    ],
                    recipe: None,
                    now: cx.now,
                },
            )
            .await?;
            // A recipe under the same id, so the one `id` the walk passes
            // finds the job for the job's actions and the recipe for
            // `remove`.
            super::store::recipe_saved(
                &cx.rows,
                &id,
                &id,
                &format!("seeded {}", &id[..12]),
                &format!("seeded {mark}"),
                &json!([{"kind": "find", "title": "Look", "about": format!("seeded {mark}")}]),
                cx.now,
            )
            .await?;
            Ok(vec![("id", id)])
        })
    }
}
