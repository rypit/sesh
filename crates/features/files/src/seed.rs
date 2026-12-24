//! The conformance walk's seed for this feature (specs/116): built for
//! its own tests and, behind the crate's `testing` feature, for the tests
//! of the crate that lists the features. Never part of a gateway.

/// The conformance walk's seed: one entry, its name holding the mark.
pub(super) struct FilesSeed;

pub(super) static SEED: FilesSeed = FilesSeed;

impl sesh_gateway_core::declare::Seed for FilesSeed {
    fn seed<'a>(
        &'a self,
        cx: &'a mut sesh_gateway_core::cx::Cx<'_>,
        mark: &'a str,
    ) -> futures_util::future::BoxFuture<
        'a,
        Result<sesh_gateway_core::declare::Ids, sesh_gateway_core::cx::Refusal>,
    > {
        Box::pin(async move {
            let n = cx.now as u64 + mark.len() as u64;
            let stored = format!("00000000-0000-4000-9000-{:012x}", n % 0xffff_ffff_ffff);
            let text = format!("Seeded text {mark}");
            let (e, _) = super::store::add(
                &cx.rows,
                &cx.files,
                super::store::New {
                    stored: Some(&stored),
                    name: &format!("Seeded {mark}.txt"),
                    kind: "text/plain",
                    size: text.len() as i64,
                    origin: super::store::Origin::Sent,
                    bytes: Some(text.as_bytes()),
                    unread: None,
                },
                cx.now,
                100,
            )
            .await?
            .expect("room");
            super::store::record(
                &cx.rows,
                &e.id,
                &super::store::Progress {
                    body: text,
                    ..Default::default()
                },
                cx.now,
            )
            .await?;
            Ok(vec![("id", e.id)])
        })
    }
}
