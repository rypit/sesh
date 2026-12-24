//! The conformance walk's seed for this feature (specs/116): built for
//! its own tests and, behind the crate's `testing` feature, for the tests
//! of the crate that lists the features. Never part of a gateway.

use super::LOGIN;
use futures_util::future::BoxFuture;
use sesh_gateway_core::cards::model::words::Host;
use sesh_gateway_core::credentials::Login;
use sesh_gateway_core::cx::{Cx, Refusal};
use sesh_gateway_core::declare::{Ids, Seed};
use sesh_gateway_core::seams::secrets::SecretValue;

/// The walk's data: a login stored for a site named for the mark.
pub(super) struct BrowserSeed;
pub(super) static SEED: BrowserSeed = BrowserSeed;

impl Seed for BrowserSeed {
    fn seed<'a>(
        &'a self,
        cx: &'a mut Cx<'_>,
        mark: &'a str,
    ) -> BoxFuture<'a, Result<Ids, Refusal>> {
        Box::pin(async move {
            let site = format!("{}.example", mark.to_ascii_lowercase());
            let host = Host::new(&site).ok_or(Refusal::NotFound)?;
            let login = Login {
                username: SecretValue::new(format!("user-{mark}")),
                password: SecretValue::new(format!("pw-{mark}")),
                totp: None,
            };
            cx.secrets
                .store_for_test(LOGIN, &host, &login, cx.now)
                .await?;
            Ok(vec![("id", site)])
        })
    }
}
