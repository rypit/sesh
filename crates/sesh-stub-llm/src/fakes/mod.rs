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
//! content for everything else.
//!
//! | Module | The feature's service | Where |
//! | --- | --- | --- |
//! | `web` | SearXNG | `GET /search?format=json` |
//! | `wiki` | kiwix-serve | `GET /search?format=xml`, `GET /content/…` |
//! | `weather` | Open-Meteo | `GET /v1/forecast` |
//! | `places` | Nominatim | `GET /search?format=jsonv2` |
//! | `news` | Miniflux, and the feeds it reads | `/v1/me`, `/v1/users`, `/v1/categories`, `/v1/feeds…`; `GET /fake/news/<name>.xml` |
//! | `docs` | Paperless-ngx | `/api/…` |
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
//!
//! The eval reads what the fakes were asked to change (specs/092
//! FR-090): every change a fake accepts is noted in its [`Ledger`],
//! which `GET /fake/eval/ledger?since=<n>` lists and `sesh-stub-llm
//! ledger <n>` prints, so a task's check tests the work in the fakes'
//! state, not the model's word for it.

pub mod browser;
pub mod docs;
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
    pub docs: docs::Fake,
    pub browser: browser::Fake,
    pub webui: webui::Fake,
    pub ledger: Ledger,
}

/// Where the ledger is read.
pub const LEDGER: &str = "/fake/eval/ledger";

/// The most of a change's text the ledger keeps.
const LEDGER_TEXT: usize = 8000;

/// The tools of the fake MCP servers that change the person's things.
const MCP_CHANGES: [&str; 18] = [
    "create_file",
    "update_doc",
    "create_draft",
    "send_message",
    "label_thread",
    "unlabel_thread",
    "trash_thread",
    "create_event",
    "update_event",
    "delete_event",
    "respond_to_event",
    "update_values",
    "update_formulas",
    "append_values",
    "batch_clear_values",
    "insert_dimension",
    "update_spreadsheet",
    "update_presentation",
];

/// Every change the fakes accepted, in order: what it was (an MCP
/// tool's name, or the fake's own words) and what it carried (a tool's
/// arguments, or the request's body), cut to [`LEDGER_TEXT`]. The fakes'
/// content is invented, so the ledger holds nothing of anyone's.
#[derive(Default)]
pub struct Ledger {
    entries: Vec<serde_json::Value>,
}

impl Ledger {
    fn note(&mut self, op: &str, text: &str) {
        let mut text = text.to_string();
        if let Some((i, _)) = text.char_indices().nth(LEDGER_TEXT) {
            text.truncate(i);
        }
        let n = self.entries.len();
        self.entries
            .push(serde_json::json!({"n": n, "op": op, "text": text}));
    }

    /// The changes from the `since`th on, and the count to ask from next.
    pub fn since(&self, since: usize) -> serde_json::Value {
        let from = since.min(self.entries.len());
        serde_json::json!({"entries": self.entries[from..], "next": self.entries.len()})
    }
}

/// The change `r` asks of a fake, as the ledger names it, and the text
/// it carries; `None` for a read.
pub fn change_of(r: &Req) -> Option<(String, String)> {
    let path = r.path();
    if r.method == "POST" && path == "/mcp/v1" {
        let b: serde_json::Value = serde_json::from_slice(r.body).ok()?;
        let name = b["params"]["name"].as_str()?;
        if b["method"] != "tools/call" || !MCP_CHANGES.contains(&name) {
            return None;
        }
        return Some((name.to_string(), b["params"]["arguments"].to_string()));
    }
    let op = match (r.method, path) {
        ("POST", "/fake/webui/api/v1/files/" | "/fake/webui/api/v1/files") => "files upload",
        ("POST", "/api/documents/post_document/") => "docs upload",
        ("POST", "/v1/feeds") => "news feed",
        (m, p) if m != "GET" && p.starts_with("/v1/people") => "contacts change",
        _ => return None,
    };
    Some((op.to_string(), r.text()))
}

impl Fakes {
    /// The answer of the fake `r` is for, or `None` when it is for none of
    /// them (the model's routes). A change the fake accepted is noted in
    /// the ledger; one the fake's own service still asks about is not.
    pub fn handle(&mut self, r: &Req) -> Option<Reply> {
        if r.method == "GET" && r.path() == LEDGER {
            let since = r.query("since").and_then(|s| s.parse().ok()).unwrap_or(0);
            return Some(Reply::json(200, &self.ledger.since(since)));
        }
        let reply = self.answer(r)?;
        if let Some((op, text)) = change_of(r)
            && reply.status < 300
            && !String::from_utf8_lossy(&reply.body).contains("input_required")
        {
            self.ledger.note(&op, &text);
        }
        Some(reply)
    }

    fn answer(&mut self, r: &Req) -> Option<Reply> {
        if let Some(a) = self.browser.handle(r) {
            return Some(a);
        }
        self.webui
            .handle(r)
            .or_else(|| self.news.handle(r))
            .or_else(|| self.docs.handle(r))
            .or_else(|| testcred::handle(r))
            .or_else(|| mcp_mismatch(r))
            .or_else(|| mcp_list(r))
            .or_else(|| google_calendar::handle(r))
            .or_else(|| google_docs::handle(r))
            .or_else(|| google_mail::handle(r))
            .or_else(|| google_sheets::handle(r))
            .or_else(|| google_slides::handle(r))
            .or_else(|| google_contacts::handle(r))
            .or_else(|| oauth::handle(r))
            .or_else(|| web::handle(r))
            .or_else(|| places::handle(r))
            .or_else(|| wiki::handle(r))
            .or_else(|| weather::handle(r))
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
    fn the_ledger_holds_each_change_a_fake_accepted_and_no_read() {
        // specs/092 FR-090: the eval reads the work in the fakes' state.
        let mut f = Fakes::default();
        let mcp = |name: &str, args: serde_json::Value| {
            serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": name, "arguments": args}})
            .to_string()
        };
        let mut post = |url: &str, body: &str, name: &str| {
            f.handle(&Req {
                method: "POST",
                body: body.as_bytes(),
                authorization: "Bearer stub-access",
                mcp_method: if url == "/mcp/v1" { "tools/call" } else { "" },
                mcp_name: name,
                ..get(url)
            })
            .unwrap()
            .status
        };
        let made = mcp(
            "create_file",
            serde_json::json!({"title": "Winter quays", "textContent": "Vestkai 09:30"}),
        );
        assert_eq!(post("/mcp/v1", &made, "create_file"), 200);
        let read = mcp("search_files", serde_json::json!({"query": "boiler"}));
        assert_eq!(post("/mcp/v1", &read, "search_files"), 200);
        // Google's own question isn't a change made.
        let asked = mcp(
            "update_doc",
            serde_json::json!({"documentId": google_docs::ASKS_EDIT, "requests": []}),
        );
        assert_eq!(post("/mcp/v1", &asked, "update_doc"), 200);
        let upload = "--b\r\nContent-Disposition: form-data; name=\"file\"; filename=\"islands.md\"\r\n\r\nFjelloy: Bakkevik\r\n--b--";
        assert_eq!(
            post("/fake/webui/api/v1/files/?process=true", upload, ""),
            200
        );
        let all = f.handle(&get("/fake/eval/ledger")).unwrap().text();
        let all: serde_json::Value = serde_json::from_str(&all).unwrap();
        let ops: Vec<&str> = all["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["op"].as_str().unwrap())
            .collect();
        assert_eq!(ops, ["create_file", "files upload"]);
        assert!(
            all["entries"][0]["text"]
                .as_str()
                .unwrap()
                .contains("Vestkai 09:30")
        );
        assert!(
            all["entries"][1]["text"]
                .as_str()
                .unwrap()
                .contains("Bakkevik")
        );
        assert_eq!(all["next"], 2);
        // From a count on: only what came after it.
        let later = f.handle(&get("/fake/eval/ledger?since=1")).unwrap().text();
        let later: serde_json::Value = serde_json::from_str(&later).unwrap();
        assert_eq!(later["entries"].as_array().unwrap().len(), 1);
        assert_eq!(later["entries"][0]["n"], 1);
        let none = f.handle(&get("/fake/eval/ledger?since=9")).unwrap().text();
        assert!(none.contains("\"entries\":[]"), "{none}");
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
