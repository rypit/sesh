//! Where a file's bytes are (specs/028 FR-013): Open WebUI, asked always
//! as the file's owner, with the owner's own key. This is the only code
//! that knows; a store of sesh's own would replace these functions.

use super::Entry;
use crate::Gateway;
use crate::webui_chats::{Error, RemoteFile};

const NO_KEY: &str = "this person's files can't be reached: no chat key is set for them";

fn key(gw: &Gateway, owner: &str) -> Result<String, String> {
    gw.keys.chat(owner).ok_or_else(|| NO_KEY.to_string())
}

fn words(e: Error) -> String {
    match e {
        Error::Gone => "no such file".into(),
        other => other.to_string(),
    }
}

/// The files attached in one stored chat of the owner's.
pub async fn chat_files(
    gw: &Gateway,
    owner: &str,
    chat: &str,
) -> Result<Vec<(RemoteFile, bool)>, String> {
    gw.webui
        .chat_files(&key(gw, owner)?, chat)
        .await
        .map_err(words)
}

/// All the owner's files.
pub async fn listed(gw: &Gateway, owner: &str) -> Result<Vec<RemoteFile>, String> {
    gw.webui.files(&key(gw, owner)?).await.map_err(words)
}

/// One of the owner's files by Open WebUI's id, or none: gone, or not
/// theirs.
pub async fn record(gw: &Gateway, owner: &str, id: &str) -> Result<Option<RemoteFile>, String> {
    gw.webui.file(&key(gw, owner)?, id).await.map_err(words)
}

/// Adds a file to the owner's files, as the owner.
pub async fn upload(
    gw: &Gateway,
    owner: &str,
    name: &str,
    kind: &str,
    bytes: Vec<u8>,
    extract: bool,
) -> Result<RemoteFile, String> {
    gw.webui
        .upload(&key(gw, owner)?, name, kind, bytes, extract)
        .await
        .map_err(words)
}

/// Deletes the file from its owner's files, as the owner.
pub async fn delete(gw: &Gateway, e: &Entry) -> Result<(), String> {
    gw.webui
        .delete_file(&key(gw, &e.owner)?, &e.webui_id)
        .await
        .map_err(words)
}

/// Whether the owner still has this file.
pub async fn exists(gw: &Gateway, e: &Entry) -> Result<bool, String> {
    gw.webui
        .file(&key(gw, &e.owner)?, &e.webui_id)
        .await
        .map(|f| f.is_some())
        .map_err(words)
}

/// The file's bytes, at most `limit` of them.
pub async fn bytes(gw: &Gateway, e: &Entry, limit: usize) -> Result<Vec<u8>, Error> {
    let key = gw
        .keys
        .chat(&e.owner)
        .ok_or_else(|| Error::Unavailable("no key".into()))?;
    gw.webui.file_bytes(&key, &e.webui_id, limit).await
}

/// The text extracted from a document, or "".
pub async fn text(gw: &Gateway, e: &Entry) -> Result<String, Error> {
    let key = gw
        .keys
        .chat(&e.owner)
        .ok_or_else(|| Error::Unavailable("no key".into()))?;
    gw.webui.file_text(&key, &e.webui_id).await
}
