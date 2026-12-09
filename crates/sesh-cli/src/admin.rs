//! The CLI's one way to the gateway's admin listener (specs/017, ADR
//! 0024; specs/037 contract §11): this host's loopback, the admin token.

use crate::host::http::{Http, Reply};
use crate::secrets::Secrets;
use anyhow::{Context, Result};
use serde_json::Value;
use std::path::Path;

/// The gateway's admin API: its own listener on this host's loopback, at
/// `ports.admin` in `sesh.toml`, or `SESH_ADMIN_PORT`.
pub fn admin_url() -> String {
    let port = std::env::var("SESH_ADMIN_PORT")
        .ok()
        .and_then(|p| p.parse::<u16>().ok())
        .or_else(|| {
            crate::init::data_dir()
                .ok()
                .and_then(|d| crate::config::Config::load(&d).ok())
                .map(|c| c.ports.admin)
        })
        .unwrap_or(7005);
    format!("http://127.0.0.1:{port}/admin")
}

pub fn admin_token(dir: &Path) -> Result<String> {
    Secrets::load(dir)?
        .get("SESH_GATEWAY_ADMIN_TOKEN")
        .map(str::to_string)
        .context("no gateway admin token; run `sesh init` and `sesh up`")
}

/// What every admin command says when the gateway doesn't answer.
pub const UNREACHABLE: &str = "can't reach the gateway; run `sesh up`";

/// GET an admin API path (`/commands`, `/version`) with the admin token.
pub fn admin_get(dir: &Path, http: &dyn Http, path: &str) -> Result<Reply> {
    let token = admin_token(dir)?;
    http.get(&format!("{}{path}", admin_url()), Some(&token))
        .context(UNREACHABLE)
}

/// POST to an admin API path with the admin token.
pub fn admin_post(dir: &Path, http: &dyn Http, path: &str, body: &Value) -> Result<Reply> {
    let token = admin_token(dir)?;
    http.post(&format!("{}{path}", admin_url()), Some(&token), body)
        .context(UNREACHABLE)
}
