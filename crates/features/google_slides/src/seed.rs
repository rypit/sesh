//! The conformance walk's seed for this feature (specs/116): built for
//! its own tests and, behind the crate's `testing` feature, for the tests
//! of the crate that lists the features. Never part of a gateway.

/// The conformance walk's seed: nothing is stored, so nothing is
/// written; a presentation id for the calls that take one (the walk has
/// no Slides server: a call with it fails as the service does).
pub(super) struct NoRows;

pub(super) static SEED: NoRows = NoRows;

impl sesh_gateway_core::declare::Seed for NoRows {
    fn seed<'a>(
        &'a self,
        _: &'a mut sesh_gateway_core::cx::Cx<'_>,
        _: &'a str,
    ) -> futures_util::future::BoxFuture<
        'a,
        Result<sesh_gateway_core::declare::Ids, sesh_gateway_core::cx::Refusal>,
    > {
        Box::pin(async move { Ok(vec![("id", "slideseeded1".to_string())]) })
    }
}
