//! The conformance walk's seed for this feature (specs/116): built for
//! its own tests and, behind the crate's `testing` feature, for the tests
//! of the crate that lists the features. Never part of a gateway.

use super::store::{self, FileKind};
use sesh_gateway_core::folders::{Edit, Kind};

/// The conformance walk's seed: one entry holding the mark, in today's
/// note, and its ref for `id`.
pub(super) struct MemorySeed;

pub(super) static SEED: MemorySeed = MemorySeed;

impl sesh_gateway_core::declare::Seed for MemorySeed {
    fn seed<'a>(
        &'a self,
        cx: &'a mut sesh_gateway_core::cx::Cx<'_>,
        mark: &'a str,
    ) -> futures_util::future::BoxFuture<
        'a,
        Result<sesh_gateway_core::declare::Ids, sesh_gateway_core::cx::Refusal>,
    > {
        Box::pin(async move {
            let (date, time) = super::actions::today(cx);
            let path = store::note_path(&date);
            let folder = cx.folder()?;
            let line = store::line_for(
                FileKind::Note,
                &format!("Seeded entry {mark}"),
                &date,
                &time.clock_line(time.zone()),
                &folder.stamp(),
            );
            let (p, l) = (path.clone(), line.clone());
            let zone = time.zone().to_string();
            folder
                .change(Kind::Changed, &[path.as_str()], move |files| {
                    let old = files.get(&p).map(|t| t.text.as_str()).unwrap_or("");
                    let new =
                        store::with_note_zone(&store::with_entry(FileKind::Note, old, &l), &zone);
                    Ok((vec![Edit::put(p, new)], ()))
                })
                .await?;
            Ok(vec![("id", store::reference(&path, &line))])
        })
    }
}
