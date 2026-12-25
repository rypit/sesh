//! The conformance walk's seed for this feature (specs/116): built for
//! its own tests and, behind the crate's `testing` feature, for the tests
//! of the crate that lists the features. Never part of a gateway.

use super::file::{Brief, Def, What};
use futures_util::future::BoxFuture;
use sesh_gateway_core::cx::{Cx, Refusal};
use sesh_gateway_core::folders::{Kind, Write};
use sesh_gateway_core::testing::world::{A1, B1};

/// The conformance walk's seed: one schedule of the owner's, its file
/// written as an approved one is.
pub(super) struct ScheduleSeed;

pub(super) static SEED: ScheduleSeed = ScheduleSeed;

impl sesh_gateway_core::declare::Seed for ScheduleSeed {
    fn seed<'a>(
        &'a self,
        cx: &'a mut Cx<'_>,
        mark: &'a str,
    ) -> BoxFuture<'a, Result<sesh_gateway_core::declare::Ids, Refusal>> {
        Box::pin(async move {
            let id = sesh_core::util::random_hex(16).unwrap();
            let agent = if cx.owner.as_str() == "ana" { A1 } else { B1 };
            let def = Def::new(
                "Seeded",
                &["hourly".into()],
                "UTC",
                What::Brief(Brief {
                    each_time: format!("seeded {mark}"),
                    ..Brief::default()
                }),
            )
            .map_err(Refusal::Invalid)?;
            let folder = format!("seeded-{}", &id[..8]);
            let path = format!("{}{folder}/schedule.md", super::file::TOP);
            let text = def.text();
            let version = cx
                .folder()?
                .write(
                    Kind::Made,
                    &[Write {
                        path: &path,
                        text: &text,
                        from: None,
                    }],
                )
                .await?
                .remove(0);
            super::store::insert(
                &cx.rows,
                &super::store::New {
                    id: &id,
                    agent,
                    name: "Seeded",
                    folder: &folder,
                    approved: &version,
                    when_lines: &def.when,
                    tz: &def.tz,
                    chat: None,
                    next_run_at: cx.now + 3600,
                    ends_at: cx.now + 86_400 * 30,
                    rings: false,
                    now: cx.now,
                },
            )
            .await?;
            Ok(vec![("id", id)])
        })
    }
}
