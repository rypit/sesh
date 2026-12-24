//! The conformance walk's seed for this feature (specs/116): built for
//! its own tests and, behind the crate's `testing` feature, for the tests
//! of the crate that lists the features. Never part of a gateway.

/// The conformance walk's seed: one fact holding the mark, in the
/// profile, and its id for `id`.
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
            let id = super::store::insert(&cx.rows, &format!("Seeded fact {mark}"), cx.now).await?;
            super::store::set_profile(&cx.rows, id, true, 20, 2000).await?;
            Ok(vec![("id", id.to_string())])
        })
    }
}
