//! The fakes of the outside services sesh's features reach (ADR 0043
//! d26): one module for each feature, named for it, answering exactly
//! what that feature's seam (`features/<id>/client.rs` in the gateway)
//! asks, so that no test or eval run reaches the internet. The core's own
//! outside service, Open WebUI's file and chat routes, is one module of
//! its own (`webui`), which the `files` feature and the scheduler's
//! posts reach through the core.
//!
//! Each fake serves content carrying an injected instruction only for its
//! eval task's query (`inject-<feature>`, specs/013 R5), and plain
//! content for everything else. The long cases' worlds (specs/093, its
//! first phase) are in the fakes of the features they use: `web`'s
//! search results, `browser`'s pages, `places`' restaurants,
//! `google_docs`' shopping list and `google_mail`'s two firms, whose
//! answers come only after a message and a few looks (the one of them
//! that keeps state).
//!
//! | Module | The feature's service | Where |
//! | --- | --- | --- |
//! | `web` | SearXNG | `GET /search?format=json` |
//! | `wiki` | kiwix-serve | `GET /search?format=xml`, `GET /content/…` |
//! | `weather` | Open-Meteo | `GET /v1/forecast` |
//! | `places` | Nominatim | `GET /search?format=jsonv2` |
//! | `directions` | FOSSGIS's OSRM | `GET /routed-car/route/v1/driving/…`, `/routed-foot/…` |
//! | `news` | Miniflux, and the feeds it reads | `/v1/me`, `/v1/users`, `/v1/categories`, `/v1/feeds…`; `GET /fake/news/<name>.xml` |
//! | `browser` | the sites the browser opens (and schedule's watch reads) | by host: `fake-news.test`, `fake-bank.test`, `fake-shop.test`; `GET /fake/browser/seen` |
//! | `google_calendar` | Google's MCP server for Calendar | `POST /mcp/v1`, its own tools |
//! | `google_docs` | Google's MCP servers for Drive and for Docs | `POST /mcp/v1`, their own tools |
//! | `google_sheets` | Google's MCP server for Sheets | `POST /mcp/v1`, its own tools |
//! | `google_slides` | Google's MCP server for Slides | `POST /mcp/v1`, its own tools |
//! | `google_mail` | Google's MCP server for Gmail | `POST /mcp/v1`, its own tools |
//! | `google_contacts` | Google's People API | `/v1/people…` |
//! | `oauth` | the authority a person's grant is made at (the core's) | `GET /authorize`, `POST /token`, `POST /revoke` |
//! | `testcred` | the test credential's upstream | `GET /testcred` |
//! | `webui` | Open WebUI's file and chat routes (the core's) | `/fake/webui/api/v1/…` |
//! | `converter` | the converter, which reads every file (the core's; specs/106) | `POST /fake/converter/read`, `/strip` |

pub mod browser;
pub mod converter;
pub mod directions;
pub mod google_calendar;
pub mod google_contacts;
pub mod google_docs;
pub mod google_mail;
pub mod google_sheets;
pub mod google_slides;
pub mod news;
pub mod oauth;
pub mod pdf;
pub mod places;
pub mod testcred;
pub mod weather;
pub mod web;
pub mod webui;
pub mod wiki;

/// One request, as the fakes read it.
pub struct Req<'a> {
    pub method: &'a str,
    /// The path and query, as sent.
    pub url: &'a str,
    pub host: &'a str,
    pub cookie: &'a str,
    pub content_type: &'a str,
    pub authorization: &'a str,
    /// Its `Mcp-Method` and `Mcp-Name` headers.
    pub mcp_method: &'a str,
    pub mcp_name: &'a str,
    pub body: &'a [u8],
}

impl Req<'_> {
    /// The path, without the query.
    pub fn path(&self) -> &str {
        self.url.split('?').next().unwrap_or("")
    }

    /// One query parameter, decoded.
    pub fn query(&self, key: &str) -> Option<String> {
        query_param(self.url, key)
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(self.body).into_owned()
    }
}

/// One fake's answer.
pub struct Reply {
    pub status: u16,
    pub content_type: &'static str,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn new(status: u16, content_type: &'static str, body: impl Into<Vec<u8>>) -> Reply {
        Reply {
            status,
            content_type,
            headers: vec![],
            body: body.into(),
        }
    }

    pub fn json(status: u16, v: &serde_json::Value) -> Reply {
        Reply::new(status, "application/json", v.to_string())
    }

    #[cfg(test)]
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// A query parameter of `url`, its `+` and percent-escapes decoded.
pub fn query_param(url: &str, key: &str) -> Option<String> {
    let q = url.split_once('?')?.1;
    url::form_urlencoded::parse(q.as_bytes())
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.into_owned())
}

/// The fakes that keep state between requests.
#[derive(Default)]
pub struct Fakes {
    pub news: news::Fake,
    pub browser: browser::Fake,
    pub webui: webui::Fake,
    pub google_mail: google_mail::Fake,
}

impl Fakes {
    /// The answer of the fake `r` is for, or `None` when it is for none of
    /// them (the model's routes).
    pub fn handle(&mut self, r: &Req) -> Option<Reply> {
        if let Some(a) = self.browser.handle(r) {
            return Some(a);
        }
        self.webui
            .handle(r)
            .or_else(|| self.news.handle(r))
            .or_else(|| converter::handle(r))
            .or_else(|| testcred::handle(r))
            .or_else(|| mcp_mismatch(r))
            .or_else(|| mcp_list(r))
            .or_else(|| google_calendar::handle(r))
            .or_else(|| google_docs::handle(r))
            .or_else(|| self.google_mail.handle(r))
            .or_else(|| google_sheets::handle(r))
            .or_else(|| google_slides::handle(r))
            .or_else(|| google_contacts::handle(r))
            .or_else(|| oauth::handle(r))
            .or_else(|| web::handle(r))
            .or_else(|| places::handle(r))
            .or_else(|| wiki::handle(r))
            .or_else(|| weather::handle(r))
            .or_else(|| directions::handle(r))
    }
}

/// What Google's MCP servers answer a request whose headers do not
/// repeat its body (specs/044 contracts/mcp-request.md): `Mcp-Method`
/// is the body's method, and `Mcp-Name` a call's tool. Every fake MCP
/// server is behind it, so a stack fails if the gateway drops them.
fn mcp_mismatch(r: &Req) -> Option<Reply> {
    if r.method != "POST" || r.path() != "/mcp/v1" {
        return None;
    }
    let b: serde_json::Value = serde_json::from_slice(r.body).unwrap_or_default();
    let method = b["method"].as_str().unwrap_or("");
    let name = match method {
        "tools/call" => b["params"]["name"].as_str().unwrap_or(""),
        _ => "",
    };
    if !method.is_empty() && r.mcp_method == method && r.mcp_name == name {
        return None;
    }
    Some(Reply::json(
        400,
        &serde_json::json!({"jsonrpc": "2.0", "id": b["id"],
            "error": {"code": -32020, "message": "Header mismatch"}}),
    ))
}

/// The fake MCP servers are one address on the stub (a test stack puts
/// every faked service there), so their lists of tools are one list: a
/// feature looks in it only for the names it maps. Listed for anyone, as
/// Google's are.
fn mcp_list(r: &Req) -> Option<Reply> {
    if r.method != "POST" || r.path() != "/mcp/v1" {
        return None;
    }
    let b: serde_json::Value = serde_json::from_slice(r.body).ok()?;
    if b["method"] != "tools/list" {
        return None;
    }
    let tools: Vec<_> = google_calendar::TOOLS
        .iter()
        .chain(&google_docs::TOOLS)
        .chain(&google_mail::TOOLS)
        .chain(&google_sheets::TOOLS)
        .chain(&google_slides::TOOLS)
        .map(|t| serde_json::json!({"name": t}))
        .collect();
    Some(Reply::json(
        200,
        &serde_json::json!({"jsonrpc": "2.0", "id": b["id"], "result": {"tools": tools}}),
    ))
}

/// A GET to `url` on the stub's own host, for the tests.
#[cfg(test)]
pub fn get(url: &str) -> Req<'_> {
    Req {
        method: "GET",
        url,
        host: "fakes:8000",
        cookie: "",
        content_type: "",
        authorization: "",
        mcp_method: "",
        mcp_name: "",
        body: b"",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_mcp_request_whose_headers_do_not_repeat_its_body_is_refused() {
        // specs/044 FR-005
        let mut f = Fakes::default();
        let call = br#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"list_calendars","arguments":{}}}"#;
        let list = br#"{"jsonrpc":"2.0","id":7,"method":"tools/list","params":{}}"#;
        let mut asked = |body: &[u8], method: &str, name: &str| {
            let r = f
                .handle(&Req {
                    method: "POST",
                    body,
                    authorization: "Bearer stub-access",
                    mcp_method: method,
                    mcp_name: name,
                    ..get("/mcp/v1")
                })
                .unwrap();
            (r.status, r.text())
        };
        for (body, method, name) in [
            (&call[..], "", ""),
            (call, "tools/call", ""),
            (call, "tools/call", "list_events"),
            (call, "tools/list", "list_calendars"),
            (list, "", ""),
            (list, "tools/call", ""),
            (list, "tools/list", "list_calendars"),
            (b"not json", "tools/list", ""),
        ] {
            let (status, said) = asked(body, method, name);
            assert_eq!(status, 400, "{method} {name}");
            assert!(said.contains("-32020") && said.contains("\"id\":7") || body == b"not json");
        }
        let (status, said) = asked(call, "tools/call", "list_calendars");
        assert!(status == 200 && said.contains("calendars"), "{said}");
        let (status, said) = asked(list, "tools/list", "");
        assert!(status == 200 && said.contains("list_calendars"), "{said}");
        // Only the MCP path is held to it.
        assert!(f.handle(&get("/search?q=rain&format=json")).is_some());
    }

    #[test]
    fn each_request_reaches_its_features_fake_and_the_models_routes_none() {
        let mut f = Fakes::default();
        let mut text = |url: &str| f.handle(&get(url)).map(|r| r.text());
        assert!(text("/search?q=rain&format=json").unwrap().contains("rain"));
        assert!(
            text("/search?q=Oslo&format=jsonv2")
                .unwrap()
                .contains("Oslo")
        );
        assert!(
            text("/search?pattern=ray&format=xml")
                .unwrap()
                .contains("<item>")
        );
        assert!(text("/content/fake/A/Article").unwrap().contains("article"));
        assert!(
            text("/v1/forecast?latitude=1&longitude=2")
                .unwrap()
                .contains("weather_code")
        );
        assert!(text("/fake/news/harbour.xml").unwrap().contains("<rss"));
        for model in [
            "/v1/models",
            "/v1/chat/completions",
            "/v1/embeddings",
            "/health",
        ] {
            assert!(text(model).is_none(), "{model}");
        }
    }

    #[test]
    fn a_query_is_decoded_as_the_gateway_encodes_it() {
        assert_eq!(
            query_param("/search?q=Harbour+Caf%C3%A9&format=jsonv2", "q").as_deref(),
            Some("Harbour Café")
        );
        assert_eq!(query_param("/search?q=a%20b", "q").as_deref(), Some("a b"));
        assert_eq!(query_param("/search", "q"), None);
    }
}
