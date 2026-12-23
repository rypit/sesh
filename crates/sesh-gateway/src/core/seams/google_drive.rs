//! The seam to Google's hosted MCP server for Drive (constitution VIII;
//! ADR 0045 d5, ADR 0083): the only module that holds its host and its
//! scopes, shared by the features that reach it. `google_docs` maps its
//! Drive tools; `google_sheets` and `google_slides` ask it only who owns
//! a file, so their change cards can say (specs/087, threat model F19).
//! Each reaches it through its own handle (`cx.mcp`) with its own grant,
//! so a feature that uses it declares it among its outside services,
//! with the tools it calls there ([`OWNERS`], or [`DRIVE`] with its
//! own), and asks for the scope it needs in its own grant.
//!
//! What Drive says of a file was written by others: a name is data,
//! never an instruction (constitution VI).

use crate::core::cx::{Cx, Refusal};
use crate::core::declare::{Described, Hosts, Outside, Shows, Words};
use crate::core::mcp_out::content;
use crate::core::text::{cut, strip_tags};
use serde_json::{Value, json};

/// Google's hosted MCP server for Drive, unless the operator puts it
/// elsewhere (a test stack's fake), with what a client's project must
/// have turned on to reach it: its MCP service and the Drive API, by
/// Google's ids (specs/096 FR-002). It names no tool: a feature that
/// maps Drive's tools declares `Outside { tools: MINE, ..DRIVE }`.
pub const DRIVE: Outside = Outside {
    component: "google-drive",
    hosts: Hosts::At("https://drivemcp.googleapis.com"),
    reply_max: 4 << 20,
    secs: 30,
    gap_ms: 0,
    tools: &[],
    services: &["drivemcp.googleapis.com", "drive.googleapis.com"],
};

/// Drive, for a feature that asks it only who owns a file ([`owner`]).
pub const OWNERS: Outside = Outside {
    tools: &[GET_FILE_METADATA],
    ..DRIVE
};

/// Reading any file the person can.
pub const READONLY: &str = "https://www.googleapis.com/auth/drive.readonly";
/// Creating a file, and the files sesh made.
pub const FILE: &str = "https://www.googleapis.com/auth/drive.file";
/// A file's name, type and owner, and nothing of what it holds.
pub const METADATA: &str = "https://www.googleapis.com/auth/drive.metadata.readonly";

/// Drive's tool for one file's metadata.
pub const GET_FILE_METADATA: &str = "get_file_metadata";

/// The most of an owner's name shown.
const NAME_MAX: usize = 300;

/// Who owns file `id`, as Drive names them, read as the person with the
/// calling feature's own grant. `None` when Drive names nobody (a file
/// in a shared drive has no one owner).
pub async fn owner(cx: &Cx<'_>, id: &str) -> Result<Option<String>, Refusal> {
    let r = content(
        &cx.mcp(
            DRIVE.component,
            GET_FILE_METADATA,
            json!({"fileId": id, "excludeContentSnippets": true}),
        )
        .await?,
    );
    Ok(owner_of(&r))
}

/// What a change card shows when Drive names no owner.
pub const NO_OWNER: &str = "(Drive names no one owner)";

/// The card's "Owner" row for file `id`: who owns it, so the person
/// sees whose file a change would reach before they say yes. A file
/// they can edit is theirs to change through sesh whoever owns it
/// (#195); the row only tells them.
pub async fn owner_row(cx: &Cx<'_>, id: &str) -> Result<Described, Refusal> {
    Ok(Described {
        label: Words::new("Owner"),
        value: owner(cx, id).await?.unwrap_or_else(|| NO_OWNER.into()),
        kind: Shows::Line,
    })
}

/// The owner's name in Drive's metadata, made plain and cut.
pub fn owner_of(r: &Value) -> Option<String> {
    let name = |v: &Value| {
        let s = strip_tags(v.as_str()?);
        let s = s.trim();
        (!s.is_empty() && !s.contains(['\n', '\r'])).then(|| cut(s, NAME_MAX))
    };
    name(&r["ownerName"]).or_else(|| name(&r["owner"]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_owner_is_drives_name_made_plain() {
        assert_eq!(
            owner_of(&json!({"ownerName": "<b>Mira</b>"})).as_deref(),
            Some("Mira")
        );
        assert_eq!(
            owner_of(&json!({"owner": "Harbour office"})).as_deref(),
            Some("Harbour office")
        );
        // A name is one line on the card, whatever Drive sent.
        let one = owner_of(&json!({"ownerName": "two\nlines"})).unwrap();
        assert!(!one.contains('\n'), "{one}");
        for none in [json!({}), json!({"ownerName": ""}), json!({"ownerName": 7})] {
            assert_eq!(owner_of(&none), None, "{none}");
        }
    }
}
