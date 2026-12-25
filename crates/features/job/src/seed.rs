//! The conformance walk's seed for this feature (specs/116): built for
//! its own tests and, behind the crate's `testing` feature, for the tests
//! of the crate that lists the features. Never part of a gateway.

use futures_util::future::BoxFuture;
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
                    skill: None,
                    now: cx.now,
                },
            )
            .await?;
            // A skill whose file name is the same id, so the one `id` the
            // walk passes finds the job for the job's actions and the
            // skill for `remove`, `approve` and `put_back`.
            let text = super::skill::write(
                &id,
                &format!("seeded {mark}"),
                &[
                    super::plan::Step {
                        kind: super::plan::Asked::Find,
                        title: "Look".into(),
                        about: format!("seeded {mark}"),
                        tool: None,
                        args: None,
                        hours: None,
                        question: None,
                    },
                    super::plan::Step {
                        kind: super::plan::Asked::Write,
                        title: "Write".into(),
                        about: format!("seeded {mark}"),
                        tool: None,
                        args: None,
                        hours: None,
                        question: None,
                    },
                ],
            );
            let path = format!("{}{id}.md", super::skill::TOP);
            let versions = cx
                .folder()?
                .write(
                    sesh_gateway_core::folders::Kind::Made,
                    &[sesh_gateway_core::folders::Write {
                        path: &path,
                        text: &text,
                        from: None,
                    }],
                )
                .await?;
            super::store::approved(
                &cx.rows,
                &sesh_gateway_core::folders::paths::digest(&path),
                &versions[0],
                cx.now,
            )
            .await?;
            Ok(vec![("id", id)])
        })
    }
}
