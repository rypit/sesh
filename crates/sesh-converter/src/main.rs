//! The converter's server (specs/106, contracts/converter.md): `POST
//! /read` and `POST /strip` on port 8000, two requests at a time, each in
//! its own scratch directory under `SESH_CONVERTER_SCRATCH` (`/tmp`).
//! Only the gateway reaches it, on the internal `convert` network.

#![forbid(unsafe_code)]

use sesh_converter::{Ask, MAX_BODY, read, strip};
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use tiny_http::{Header, Method, Request, Response, Server};

/// Requests served at once: OCR is the CPU's.
const AT_ONCE: usize = 2;

struct Gate {
    busy: Mutex<usize>,
    free: Condvar,
}

impl Gate {
    fn enter(&self) {
        let mut n = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        while *n >= AT_ONCE {
            n = self.free.wait(n).unwrap_or_else(|e| e.into_inner());
        }
        *n += 1;
    }
    fn leave(&self) {
        let mut n = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        *n = n.saturating_sub(1);
        self.free.notify_one();
    }
}

fn query(url: &str) -> Vec<(String, String)> {
    let Some((_, q)) = url.split_once('?') else {
        return vec![];
    };
    q.split('&')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_string(), decode(v)))
        .collect()
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                match std::str::from_utf8(&b[i + 1..i + 3])
                    .ok()
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
                {
                    Some(v) => {
                        out.push(v);
                        i += 3;
                    }
                    None => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn body(req: &mut Request) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    req.as_reader()
        .take(MAX_BODY as u64 + 1)
        .read_to_end(&mut out)
        .ok()?;
    (out.len() <= MAX_BODY).then_some(out)
}

fn json(v: &serde_json::Value) -> Response<std::io::Cursor<Vec<u8>>> {
    let mut r = Response::from_data(serde_json::to_vec(v).unwrap_or_default());
    if let Ok(h) = Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..]) {
        r.add_header(h);
    }
    r
}

fn handle(mut req: Request, base: &std::path::Path) {
    let url = req.url().to_string();
    let path = url.split('?').next().unwrap_or("").to_string();
    let q = query(&url);
    let get = |k: &str| q.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    if *req.method() == Method::Get && path == "/health" {
        let _ = req.respond(Response::from_string("ok"));
        return;
    }
    if *req.method() != Method::Post {
        let _ = req.respond(Response::empty(405));
        return;
    }
    let Some(bytes) = body(&mut req) else {
        let _ = req.respond(json(&serde_json::json!({"refused": "too_large"})));
        return;
    };
    let kind = get("kind").unwrap_or_default();
    match path.as_str() {
        "/read" => {
            let num = |k: &str, d: u32| get(k).and_then(|v| v.parse().ok()).unwrap_or(d);
            let ask = Ask {
                kind: &kind,
                from: num("from", 1),
                pages: num("pages", 10),
                tools: true,
            };
            let v = read(&bytes, &ask, base);
            let _ = req.respond(json(&v));
        }
        "/strip" => match strip(&bytes, &kind, base) {
            Some(out) => {
                let _ = req.respond(Response::from_data(out));
            }
            None => {
                let _ = req.respond(Response::empty(422));
            }
        },
        _ => {
            let _ = req.respond(Response::empty(404));
        }
    }
}

fn main() {
    let addr = std::env::var("SESH_CONVERTER_ADDR").unwrap_or_else(|_| "0.0.0.0:8000".into());
    let base =
        PathBuf::from(std::env::var("SESH_CONVERTER_SCRATCH").unwrap_or_else(|_| "/tmp".into()));
    let server = match Server::http(&addr) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("sesh-converter: can't listen on {addr}: {e}");
            std::process::exit(1);
        }
    };
    eprintln!("sesh-converter: listening on {addr}");
    let gate = Arc::new(Gate {
        busy: Mutex::new(0),
        free: Condvar::new(),
    });
    for req in server.incoming_requests() {
        let gate = gate.clone();
        let base = base.clone();
        gate.enter();
        std::thread::spawn(move || {
            handle(req, &base);
            gate.leave();
        });
    }
}
