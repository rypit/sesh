//! google_mail's feature tier (specs/041).

/// The conformance walk's seed: nothing is stored, so nothing is
/// written; a thread id for the calls that take one (the walk has no
/// Gmail server: a call with it fails as the service does).
pub(super) struct NoRows;

pub(super) static SEED: NoRows = NoRows;

impl crate::core::declare::Seed for NoRows {
    fn seed<'a>(
        &'a self,
        _: &'a mut crate::core::cx::Cx<'_>,
        _: &'a str,
    ) -> futures_util::future::BoxFuture<
        'a,
        Result<crate::core::declare::Ids, crate::core::cx::Refusal>,
    > {
        Box::pin(async move { Ok(vec![("id", "threadseeded1".to_string())]) })
    }
}
