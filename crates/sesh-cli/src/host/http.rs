//! Seam: HTTP calls to the alias router and Open WebUI.

use anyhow::Result;
use serde_json::Value;
use std::time::Duration;

pub struct Reply {
    pub status: u16,
    pub body: Value,
    /// Response headers, names in lower case.
    pub headers: Vec<(String, String)>,
}

impl Reply {
    /// The first header called `name` (lower case).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// The one file of a form ([`Http::post_form`]).
pub struct FormFile<'a> {
    /// The form field it is sent under.
    pub field: &'a str,
    pub name: &'a str,
    pub content_type: &'a str,
    pub bytes: &'a [u8],
}

pub trait Http {
    fn get(&self, url: &str, bearer: Option<&str>) -> Result<Reply>;
    fn post(&self, url: &str, bearer: Option<&str>, body: &Value) -> Result<Reply>;
    /// A multipart form of plain fields and one file: how a recording
    /// goes to the router's transcription route (specs/095; only `sesh
    /// doctor`'s `voice` check sends one). A client that sends none
    /// says so.
    fn post_form(
        &self,
        url: &str,
        bearer: Option<&str>,
        fields: &[(&str, &str)],
        file: &FormFile<'_>,
    ) -> Result<Reply> {
        let _ = (url, bearer, fields, file);
        anyhow::bail!("this client posts no forms")
    }
}

/// The line between a form's parts. A field's value and a file's name
/// are sesh's own fixed words, so none holds it.
const BOUNDARY: &str = "sesh-form-boundary-5f1c0e9a7b3d";

/// A multipart body of `fields` and `file`.
pub fn form_body(fields: &[(&str, &str)], file: &FormFile<'_>) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, value) in fields {
        out.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    out.extend_from_slice(
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n",
            file.field, file.name, file.content_type
        )
        .as_bytes(),
    );
    out.extend_from_slice(file.bytes);
    out.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    out
}

pub struct UreqHttp {
    agent: ureq::Agent,
}

impl UreqHttp {
    pub fn new(timeout: Duration) -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
            .build()
            .into();
        UreqHttp { agent }
    }
}

fn reply(mut resp: ureq::http::Response<ureq::Body>) -> Result<Reply> {
    let status = resp.status().as_u16();
    let headers = resp
        .headers()
        .iter()
        .filter_map(|(k, v)| Some((k.as_str().to_lowercase(), v.to_str().ok()?.to_string())))
        .collect();
    let text = resp.body_mut().read_to_string().unwrap_or_default();
    let body = serde_json::from_str(&text).unwrap_or(Value::String(text));
    Ok(Reply {
        status,
        body,
        headers,
    })
}

impl Http for UreqHttp {
    fn get(&self, url: &str, bearer: Option<&str>) -> Result<Reply> {
        let mut req = self.agent.get(url);
        if let Some(key) = bearer {
            req = req.header("Authorization", &format!("Bearer {key}"));
        }
        reply(req.call()?)
    }

    fn post(&self, url: &str, bearer: Option<&str>, body: &Value) -> Result<Reply> {
        let mut req = self.agent.post(url);
        if let Some(key) = bearer {
            req = req.header("Authorization", &format!("Bearer {key}"));
        }
        reply(req.send_json(body)?)
    }

    fn post_form(
        &self,
        url: &str,
        bearer: Option<&str>,
        fields: &[(&str, &str)],
        file: &FormFile<'_>,
    ) -> Result<Reply> {
        let mut req = self.agent.post(url).header(
            "Content-Type",
            &format!("multipart/form-data; boundary={BOUNDARY}"),
        );
        if let Some(key) = bearer {
            req = req.header("Authorization", &format!("Bearer {key}"));
        }
        reply(req.send(&form_body(fields, file)[..])?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_form_holds_each_field_then_the_file_between_its_boundaries() {
        // specs/095 FR-016: the shape the router's transcription route reads.
        let file = FormFile {
            field: "file",
            name: "sesh.wav",
            content_type: "audio/wav",
            bytes: &[0, 159, 255],
        };
        let body = form_body(&[("model", "voice-in")], &file);
        let head = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\nvoice-in\r\n--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"sesh.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
        );
        assert!(body.starts_with(head.as_bytes()));
        let tail = format!("\r\n--{BOUNDARY}--\r\n");
        assert!(body.ends_with(tail.as_bytes()));
        assert_eq!(
            &body[head.len()..body.len() - tail.len()],
            &[0, 159, 255],
            "the file's bytes, untouched"
        );
    }
}
