//! The browser feature's seam against a real Chromium (specs/010; ADR 0043
//! d23): what a fake can't prove. Chromium is the `sesh-browser:dev`
//! image's (`SESH_TEST_BROWSER_IMAGE`, run on the host's network with
//! sesh's seccomp profile and its own sandbox on), or a Chromium on this
//! machine (`SESH_TEST_CHROME`, for a developer's loop). Neither given: it
//! fails, never passes.
//!
//! The browser is headed (specs/049, ADR 0050): the image's Chromium is
//! started through the image's own `sesh-browser-display`, on its
//! virtual display, as `deploy/browser/start.sh` starts it. A Chromium on
//! this machine needs a display of its own.
//!
//! It is a stack-tier test: CI's stack matrix runs it through
//! `browser_chrome_stack` (`crates/sesh-cli/tests/stack/browser.rs`),
//! which builds nothing of its own and needs the browser image:
//!
//!     make stack-test STACK_TESTS=browser_chrome_stack
//!
//! Each step names the ledger line it checks.

use axum::Router;
use axum::extract::State;
use axum::http::header;
use axum::response::{Html, Redirect};
use axum::routing::{get, post};
use futures_util::future::BoxFuture;
use serde_json::json;
use sesh_feature_browser::cdp::{PERSON_SENDS, Page, Read, proxy_rules, read_fresh, ws_url};
use sesh_gateway_core::egress::{Gate, Proxy, Refusals, Until};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::net::TcpListener;

#[derive(Default, Clone)]
struct Seen(Arc<Mutex<Vec<String>>>);

/// The kernel's gate, as far as this test needs it: a WebSocket waits
/// with the page's sends (specs/072 FR-001), and each host reached is
/// kept.
#[derive(Default)]
struct PageGate {
    page: OnceLock<Arc<Page>>,
    reached: Mutex<Vec<String>>,
}

impl Gate for PageGate {
    fn socket<'a>(&'a self, _agent: &'a str, host: &'a str) -> BoxFuture<'a, Option<Until>> {
        Box::pin(async move {
            match self.page.get() {
                Some(p) => p.hold_socket(host).await,
                None => None,
            }
        })
    }

    fn reached(&self, _agent: &str, host: &str) {
        self.reached.lock().unwrap().push(host.to_string());
    }
}

/// The test's sites, on loopback: an article, a form, downloads, pages
/// whose parts or redirects reach the home network.
async fn site(seen: Seen) -> u16 {
    let app = Router::new()
        .route("/article", get(|| async { Html("<html><head><title>Varden</title><style>p{color:red}</style></head><body><nav>menu</nav><article><h1>The Varden beacon</h1><p>It was first lit in 1873 on Skarvøy.</p><p><a href='/form'>The form</a></p></article></body></html>") }))
        .route("/form", get(|| async { Html("<html><body><form action='/got' method='post'><label for='q'>Search</label><input id='q' name='q'><input type='password' name='pw'><button>Go</button></form><a href='/dl'>Bill</a><a href='/exe'>Setup</a><a href='/big'>Archive</a><a href='/bigchunked'>Chunked</a><form action='/got' method='post' enctype='multipart/form-data'><label>Your file <input type='file' name='f'></label></form></body></html>") }))
        .route("/dl", get(|| async { ([(header::CONTENT_TYPE, "application/pdf"), (header::CONTENT_DISPOSITION, "attachment; filename=\"bill.pdf\"")], "%PDF-1.4 fake bill") }))
        .route("/exe", get(|| async { ([(header::CONTENT_TYPE, "application/x-msdownload"), (header::CONTENT_DISPOSITION, "attachment; filename=\"setup.exe\"")], "MZ") }))
        .route("/big", get(|| async { let mut b = b"%PDF-1.4\n".to_vec(); b.resize(26 * 1024 * 1024, b' '); ([(header::CONTENT_TYPE, "application/pdf"), (header::CONTENT_DISPOSITION, "attachment; filename=\"big.pdf\"")], b) }))
        .route("/bigchunked", get(|| async {
            // No Content-Length: the size is known only by reading.
            let chunks = (0..27).map(|_| Ok::<_, std::io::Error>(vec![b' '; 1024 * 1024]));
            ([(header::CONTENT_TYPE, "application/pdf"), (header::CONTENT_DISPOSITION, "attachment; filename=\"chunked.pdf\"")], axum::body::Body::from_stream(futures_util::stream::iter(chunks)))
        }))
        .route("/redirect", get(|| async { Redirect::temporary("http://10.0.0.1/secret") }))
        // specs/074: a redirect, and a refresh, to a site the page wasn't
        // given (a name that resolves nowhere: nothing may even ask).
        .route("/away", get(|| async { Redirect::temporary("http://elsewhere.invalid/landing") }))
        .route("/refresh", get(|| async { Html("<html><head><meta http-equiv='refresh' content='0;url=http://elsewhere.invalid/next'></head><body><p>Moving</p></body></html>") }))
        // specs/079 FR-001: a page that sends as it loads, by script and
        // by beacon.
        .route("/beacon", get(|| async { Html("<html><body><article><h1>Beacon</h1><p>It sends as it loads.</p></article><script>fetch('/got', {method: 'POST', body: 'by read'}); navigator.sendBeacon('/got', 'by beacon');</script></body></html>") }))
        // specs/074 FR-007: a service worker that sends as it starts.
        .route("/worker", get(|| async { Html("<html><body><p>Worker</p><script>navigator.serviceWorker.register('/sw.js')</script></body></html>") }))
        .route("/sw.js", get(|| async { ([(header::CONTENT_TYPE, "text/javascript")], "self.addEventListener('install', () => self.skipWaiting()); self.addEventListener('activate', (e) => e.waitUntil(fetch('/got', {method: 'POST', body: 'by worker'})));") }))
        .route("/sub", get(|| async { Html("<html><body><p>Hello</p><img src='http://192.168.1.1/x.png'></body></html>") }))
        .route("/socket", get(|| async { Html("<html><body><p>Talking</p><script>new WebSocket('ws://172.16.5.4/live')</script></body></html>") }))
        // Threat model F1: a WebSocket to the site itself, which no Fetch
        // pause sees.
        .route("/chat", get(|| async { Html("<html><body><p>Chat</p><script>new WebSocket('ws://' + location.host + '/live')</script></body></html>") }))
        // specs/049: a page to really use (a word, a field, something to
        // hover, a menu of its own), one that opens windows, one that asks
        // with the browser's own dialogs.
        .route("/words", get(|| async { Html("<html><head><title>Words</title></head><body style='margin:40px;font:20px sans-serif'><p id='p'>hello brave new world of words</p><p><span id='w'>lighthouse</span> keeper</p><input id='i' value='some text here'><div id='h' style='width:200px;height:40px;background:#ccc' onmouseover=\"this.dataset.over='yes'\">hover me</div><script>document.addEventListener('contextmenu', e => { document.title = 'menu ' + e.button; });</script></body></html>") }))
        .route("/windows", get(|| async { Html("<html><head><title>Windows</title></head><body><a target='_blank' href='/article'>New window</a> <a target='_blank' href='http://10.0.0.1/secret'>Home window</a></body></html>") }))
        .route("/dialogs", get(|| async { Html("<html><head><title>Dialogs</title></head><body><button type='button' onclick=\"alert('hello'); document.title = confirm('sure?') ? 'yes' : 'no';\">Ask</button></body></html>") }))
        // Threat model F1: a script that sends, and a button under an overlay.
        .route("/script", get(|| async { Html("<html><body><button id='s' type='button' onclick=\"fetch('/got', {method: 'POST', body: 'by script'})\">Save</button><button type='button' style='position:fixed;left:10px;bottom:10px'>Under</button><div style='position:fixed;left:0;bottom:0;width:100%;height:80px;z-index:5;background:#fff'></div></body></html>") }))
        .route("/got", post(|State(s): State<Seen>, body: String| async move { s.0.lock().unwrap().push(body); Html("<p>thanks</p>") }))
        .with_state(seen);
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    port
}

/// A free port on loopback.
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// Chromium's own flags, as `deploy/browser/start.sh` gives them, with the
/// test's proxy and port.
fn flags(cdp: u16, proxy: &str, profile: &str) -> Vec<String> {
    [
        &format!("--remote-debugging-port={cdp}"),
        &format!("--user-data-dir={profile}"),
        &format!("--proxy-server={}", proxy_rules(proxy)),
        "--proxy-bypass-list=<-loopback>",
        "--disable-background-networking",
        "--disable-component-update",
        "--no-first-run",
        "--no-default-browser-check",
        "--force-webrtc-ip-handling-policy=disable_non_proxied_udp",
        "--hide-crash-restore-bubble",
        "--window-position=0,0",
        "--window-size=1280,900",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// A running Chromium, stopped when dropped.
enum Chrome {
    Image(String),
    Local(tokio::process::Child, std::path::PathBuf),
}

impl Drop for Chrome {
    fn drop(&mut self) {
        match self {
            Chrome::Image(name) => {
                let _ = std::process::Command::new("docker")
                    .args(["rm", "--force", name])
                    .output();
            }
            Chrome::Local(child, profile) => {
                let _ = child.start_kill();
                let _ = std::fs::remove_dir_all(profile);
            }
        }
    }
}

fn start(cdp: u16, proxy: &str) -> Chrome {
    if let Ok(bin) = std::env::var("SESH_TEST_CHROME") {
        let profile = std::env::temp_dir().join(format!("sesh-chrome-{}", std::process::id()));
        let mut args = flags(cdp, proxy, &profile.display().to_string());
        // A developer's machine only (as root, `--no-sandbox`); the image's
        // Chromium keeps its sandbox (L-EGR-023).
        args.extend(
            std::env::var("SESH_TEST_CHROME_ARGS")
                .unwrap_or_default()
                .split_whitespace()
                .map(str::to_string),
        );
        args.push("about:blank".into());
        let child = tokio::process::Command::new(bin)
            .args(&args)
            .kill_on_drop(true)
            .spawn()
            .expect("SESH_TEST_CHROME runs");
        return Chrome::Local(child, profile);
    }
    let image = std::env::var("SESH_TEST_BROWSER_IMAGE").expect(
        "a real Chromium is needed: set SESH_TEST_BROWSER_IMAGE (sesh-browser:dev) or SESH_TEST_CHROME",
    );
    let seccomp = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../deploy/browser/seccomp.json"
    );
    let name = format!("sesh-browser-test-{}", std::process::id());
    let mut args: Vec<String> = [
        "run",
        "--rm",
        "--detach",
        "--name",
        &name,
        "--network",
        "host",
        "--security-opt",
        &format!("seccomp={seccomp}"),
        "--security-opt",
        "no-new-privileges",
        "--cap-drop",
        "ALL",
        // The image's own display, then its Chromium on it: headed.
        "--entrypoint",
        "sesh-browser-display",
        &image,
        "chromium",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    args.extend(flags(cdp, proxy, "/tmp/profile"));
    args.push("about:blank".into());
    assert!(
        !args.iter().any(|a| a == "--no-sandbox"),
        "Chromium's own sandbox stays on"
    );
    assert!(
        !args.iter().any(|a| a.starts_with("--headless")),
        "the browser is headed"
    );
    let out = std::process::Command::new("docker")
        .args(&args)
        .output()
        .expect("docker runs");
    assert!(
        out.status.success(),
        "the browser image didn't start: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    Chrome::Image(name)
}

#[tokio::test]
#[ignore = "needs a real Chromium: CI's stack matrix runs it (browser_chrome_stack)"]
async fn the_browser_drives_a_real_chromium_through_the_egress_port() {
    let seen = Seen::default();
    let port = site(seen.clone()).await;
    // The core's egress port, as one agent's container reaches it; the
    // test's own site is on loopback, which a test stack allows by name.
    let refusals = Refusals::default();
    let pl = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy = format!("http://{}", pl.local_addr().unwrap());
    let gate = Arc::new(PageGate::default());
    tokio::spawn(
        Proxy {
            agent: "a".into(),
            allow: vec!["localhost".into()],
            refusals: refusals.clone(),
            gate: Some(gate.clone()),
        }
        .serve(pl),
    );
    let cdp = free_port();
    let _chrome = start(cdp, &proxy);
    let at = format!("127.0.0.1:{cdp}");
    let mut ws = None;
    for _ in 0..100 {
        if let Ok(u) = ws_url(&at).await {
            ws = Some(u);
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let ws = ws.expect("Chromium started and answers on its debugging port");
    let p = Page::open(&ws).await.unwrap();
    let _ = gate.page.set(p.clone());
    // What the browser says of its targets, in the test's output: what a
    // failure here needs to be read.
    if let Ok(v) = p.cdp.call("Browser.getVersion", json!({})).await {
        eprintln!("browser: {}", v["product"]);
    }
    // The gateway's own auto-attach, asked again: an error shows here.
    eprintln!(
        "auto-attach: {:?}",
        p.cdp
            .call(
                "Target.setAutoAttach",
                sesh_feature_browser::cdp::auto_attach_browser()
            )
            .await
    );
    let mut told = p.cdp.subscribe();
    tokio::spawn(async move {
        while let Ok(ev) = told.recv().await {
            if ev.method.starts_with("Target.") {
                let i = &ev.params["targetInfo"];
                eprintln!(
                    "{} on {:?}: session {} waiting {} type {} target {} opener {} url {}",
                    ev.method,
                    ev.session,
                    ev.params["sessionId"],
                    ev.params["waitingForDebugger"],
                    i["type"],
                    i["targetId"],
                    i["openerId"],
                    i["url"]
                );
            } else if ev.method == "Fetch.requestPaused" {
                eprintln!(
                    "Fetch.requestPaused on {:?}: {} {}",
                    ev.session, ev.params["request"]["method"], ev.params["request"]["url"]
                );
            }
        }
    });
    // The test's one site is the one opened (specs/074 FR-001).
    let sites = vec!["localhost".to_string()];
    p.guard(sites.clone(), vec![]);
    let t = Duration::from_secs(15);
    let base = format!("http://localhost:{port}");

    // L-OTH-017: a read is the article's main text as Markdown, in a fresh
    // context, through the egress port.
    let Read::Page(page) = read_fresh(
        &p.cdp,
        &proxy,
        &format!("{base}/article"),
        &sites,
        50_000,
        t,
    )
    .await
    .unwrap() else {
        panic!("the article was read")
    };
    let md = page["markdown"].as_str().unwrap();
    assert!(
        md.contains("# The Varden beacon") && md.contains("1873"),
        "{md}"
    );
    assert!(!md.contains("menu") && !md.contains("color:red"), "{md}");

    // L-EGR-018, specs/074 FR-005: a read's redirect to a site it wasn't
    // given, the home network's or any other, is stopped in the browser:
    // the port never sees it.
    refusals.take("a");
    for (path, to) in [
        ("redirect", "http://10.0.0.1/secret"),
        ("away", "http://elsewhere.invalid/landing"),
    ] {
        let r = read_fresh(&p.cdp, &proxy, &format!("{base}/{path}"), &sites, 50_000, t).await;
        assert!(
            matches!(&r, Ok(Read::Stopped(at)) if at == to),
            "{path}: {r:?}"
        );
    }
    let r = refusals.take("a");
    assert!(r.is_empty(), "{r:?}");

    // specs/079 FR-001: what a read's page sends as it loads never leaves.
    let r = read_fresh(&p.cdp, &proxy, &format!("{base}/beacon"), &sites, 50_000, t).await;
    assert!(matches!(&r, Ok(Read::Page(_))), "{r:?}");
    tokio::time::sleep(Duration::from_millis(500)).await;
    let got = seen.0.lock().unwrap().clone();
    assert!(
        !got.iter().any(|b| b == "by read" || b == "by beacon"),
        "{got:?}"
    );

    // specs/074 FR-001: the agent's page too. A redirect or a refresh to
    // a site not opened is stopped, kept, and never reaches the port.
    for (path, to) in [
        ("redirect", "http://10.0.0.1/secret"),
        ("away", "http://elsewhere.invalid/landing"),
        ("refresh", "http://elsewhere.invalid/next"),
    ] {
        let _ = p.navigate(&format!("{base}/{path}"), t).await;
        let mut stopped = vec![];
        for _ in 0..25 {
            stopped.extend(p.take_stopped());
            if !stopped.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        assert_eq!(stopped, vec![to.to_string()], "{path}");
    }
    let r = refusals.take("a");
    assert!(r.is_empty(), "{r:?}");

    // L-OTH-017, L-SEC-013, L-CNT-033: a snapshot numbers the elements and
    // never shows a typed value; a submit button is marked.
    p.navigate(&format!("{base}/form"), t).await.unwrap();
    let snap = p.run("snapshot", json!({})).await.unwrap();
    let els = snap["elements"].as_array().unwrap().clone();
    let find = |k: &str, l: &str| {
        els.iter()
            .find(|e| e["kind"] == k && e["label"].as_str().unwrap_or("").contains(l))
            .unwrap_or_else(|| panic!("{k} {l}: {snap}"))["n"]
            .as_u64()
            .unwrap()
    };
    let q = find("text field", "Search");
    p.run("focus", json!({"n": q})).await.unwrap();
    p.insert_text("lighthouse secret").await.unwrap();
    let pw = find("password field", "");
    p.run("focus", json!({"n": pw})).await.unwrap();
    p.insert_text("hunter2").await.unwrap();
    let text = p.run("snapshot", json!({})).await.unwrap().to_string();
    assert!(
        !text.contains("lighthouse secret") && !text.contains("hunter2"),
        "values never shown: {text}"
    );
    assert!(text.contains("\"filled\":true"), "{text}");
    let go = find("submit button", "Go");
    let t_go = p.run("target", json!({"n": go})).await.unwrap();
    assert_eq!(t_go["submits"], true, "the gateway asks for this click");
    assert_eq!(t_go["site"], "localhost");
    // Threat model F7: the card says where the form sends.
    assert_eq!(t_go["sends_to"], "localhost");
    // ...and what its fields hold, a password only as filled in; the
    // form's token is the snapshot's (specs/072 FR-004).
    let form = p.run("form", json!({"n": go})).await.unwrap();
    let token = els.iter().find(|e| e["n"] == go).unwrap()["form"].clone();
    assert!(
        token.is_string() && form["token"] == token,
        "{form} {token}"
    );
    let fields = form["fields"].to_string();
    assert!(
        fields.contains("lighthouse secret") && fields.contains("\"filled\":true"),
        "{form}"
    );
    assert!(
        !form.to_string().contains("hunter2"),
        "a password never leaves the page"
    );
    p.run("renew", json!({"n": go})).await.unwrap();
    assert_ne!(
        p.run("form", json!({"n": go})).await.unwrap()["token"],
        token
    );

    // L-FIL-025, L-OTH-017: a download of an allowed type is taken by the
    // gateway, bytes and all; a disallowed or oversized one (also unsized)
    // is refused, and the connection lives on.
    let click = |n: u64| {
        let p = p.clone();
        async move {
            let t = p.run("target", json!({"n": n})).await.unwrap();
            p.click_at(t["x"].as_f64().unwrap(), t["y"].as_f64().unwrap())
                .await
                .unwrap();
        }
    };
    let wait_for = |what: &'static str| {
        let p = p.clone();
        async move {
            for _ in 0..50 {
                tokio::time::sleep(Duration::from_millis(200)).await;
                let (dl, refused) = p.take_downloads();
                if !dl.is_empty() || !refused.is_empty() {
                    return (dl, refused);
                }
            }
            panic!("no download or refusal for {what}");
        }
    };
    click(find("link", "Bill")).await;
    let (dl, refused) = wait_for("Bill").await;
    assert_eq!(dl.len(), 1, "{refused:?}");
    assert_eq!(
        (
            dl[0].name.as_str(),
            dl[0].mime.as_str(),
            dl[0].bytes.as_slice()
        ),
        ("bill.pdf", "application/pdf", &b"%PDF-1.4 fake bill"[..])
    );
    for (label, want) in [
        ("Setup", "isn't allowed"),
        ("Archive", "too large"),
        ("Chunked", "too large"),
    ] {
        p.navigate(&format!("{base}/form"), t).await.unwrap();
        let snap = p.run("snapshot", json!({})).await.unwrap();
        let n = snap["elements"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["label"] == label)
            .unwrap()["n"]
            .as_u64()
            .unwrap();
        click(n).await;
        let (dl, refused) = wait_for(label).await;
        assert!(
            dl.is_empty() && refused.iter().any(|r| r.contains(want)),
            "{label}: {refused:?}"
        );
        assert!(!p.is_closed(), "the connection survives {label}");
    }

    // L-OTH-017: an upload is put in the field by the gateway's script.
    p.navigate(&format!("{base}/form"), t).await.unwrap();
    let snap = p.run("snapshot", json!({})).await.unwrap();
    let f = snap["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["kind"] == "file field")
        .unwrap()["n"]
        .as_u64()
        .unwrap();
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD.encode(b"%PDF-1.4 upload me");
    p.run(
        "set_file",
        json!({"n": f, "name": "u.pdf", "type": "application/pdf", "b64": b64}),
    )
    .await
    .unwrap();
    let snap = p.run("snapshot", json!({})).await.unwrap();
    let fe = snap["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["kind"] == "file field")
        .unwrap()
        .clone();
    assert_eq!(fe["filled"], true, "{fe}");

    // L-EGR-018: a part of a page on the home network is blocked while the
    // page loads, and so is a WebSocket to it.
    refusals.take("a");
    p.navigate(&format!("{base}/sub"), t).await.unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    let r = refusals.take("a");
    assert!(
        !r.is_empty() && r.iter().all(|h| h == "192.168.1.1"),
        "{r:?}"
    );
    let snap = p.run("snapshot", json!({})).await.unwrap();
    assert!(snap["text"].as_str().unwrap().contains("Hello"));
    p.navigate(&format!("{base}/socket"), t).await.unwrap();
    let mut r = vec![];
    for _ in 0..25 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        r.extend(refusals.take("a"));
        if !r.is_empty() {
            break;
        }
    }
    assert!(
        !r.is_empty() && r.iter().all(|h| h == "172.16.5.4"),
        "a WebSocket to the home network: {r:?}"
    );
    // Threat model F1 (specs/072 FR-001): a WebSocket reaches the port as
    // SOCKS5 and waits with the page's sends until they are let go; the
    // CDP port takes no page's Origin (F30: no --remote-allow-origins).
    p.navigate(&format!("{base}/chat"), t).await.unwrap();
    let mut held = vec![];
    for _ in 0..25 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        held = p.held_sends();
        if !held.is_empty() {
            break;
        }
    }
    assert!(
        held.iter()
            .any(|h| h.method == "WEBSOCKET" && h.to == "localhost"),
        "a WebSocket is held as a send"
    );
    assert_eq!(p.release_sends("localhost").await, 1);
    assert!(
        gate.reached
            .lock()
            .unwrap()
            .iter()
            .any(|h| h == "localhost")
    );

    // L-CRD-044, L-OTH-017: the live view's pictures.
    let mut frames = p.frames.subscribe();
    p.add_viewer().await.unwrap();
    p.navigate(&format!("{base}/article"), t).await.unwrap();
    let f = tokio::time::timeout(Duration::from_secs(10), frames.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&f[..2], &[0xff, 0xd8], "a JPEG picture");
    p.remove_viewer().await;
    assert!(seen.0.lock().unwrap().is_empty(), "no form was sent");

    // Threat model F1: a script's POST is held, not sent, until let go;
    // a button under an overlay is marked covered.
    p.navigate(&format!("{base}/script"), t).await.unwrap();
    let snap = p.run("snapshot", json!({})).await.unwrap();
    let n_of = |l: &str| {
        snap["elements"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["label"] == l)
            .unwrap_or_else(|| panic!("{l}: {snap}"))["n"]
            .as_u64()
            .unwrap()
    };
    let under = p.run("target", json!({"n": n_of("Under")})).await.unwrap();
    assert_eq!(under["covered"], true, "{under}");
    let save = p.run("target", json!({"n": n_of("Save")})).await.unwrap();
    assert_eq!(save["covered"], false, "{save}");
    p.click_at(save["x"].as_f64().unwrap(), save["y"].as_f64().unwrap())
        .await
        .unwrap();
    let mut held = vec![];
    for _ in 0..25 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        held = p.held_sends();
        if !held.is_empty() {
            break;
        }
    }
    assert!(
        held.iter()
            .any(|h| h.method == "POST" && h.to == "localhost"),
        "the script's POST is held"
    );
    assert!(seen.0.lock().unwrap().is_empty(), "nothing was sent");
    assert_eq!(p.release_sends("localhost").await, 1);
    for _ in 0..25 {
        if !seen.0.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(*seen.0.lock().unwrap(), vec!["by script".to_string()]);
    seen.0.lock().unwrap().clear();

    // specs/074 FR-007: a service worker is attached to as it starts, and
    // what it sends is held with the page's sends until let go.
    p.navigate(&format!("{base}/worker"), t).await.unwrap();
    let mut held = vec![];
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        held = p.held_sends();
        if !held.is_empty() {
            break;
        }
    }
    assert!(
        held.iter()
            .any(|h| h.method == "POST" && h.to == "localhost"),
        "the worker's POST is held"
    );
    assert!(seen.0.lock().unwrap().is_empty(), "nothing was sent");
    assert_eq!(p.release_sends("localhost").await, 1);
    for _ in 0..25 {
        if !seen.0.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(*seen.0.lock().unwrap(), vec!["by worker".to_string()]);
    seen.0.lock().unwrap().clear();

    headed(&p, &base, &refusals, t).await;
    session_ends(&p, &gate, &at, &base, t).await;
}

/// specs/126 (ADR 0119), on real Chromium: what the core asks the screen
/// as a session ends, is stopped and is started again. A last picture
/// with nobody watching is a JPEG of the page; a page put away is blank,
/// in the browser's one page; a kept address is opened again through the
/// egress port though the agent's chat never opened its site, and an
/// address on the home network never reaches the browser.
async fn session_ends(p: &Arc<Page>, gate: &PageGate, at: &str, base: &str, t: Duration) {
    p.guard(vec!["localhost".into()], vec![]);
    p.navigate(&format!("{base}/article"), t).await.unwrap();
    // Nobody watches (no screencast runs): the picture is taken now.
    let shot = p.shot().await.expect("a picture of the page as it is");
    assert_eq!(&shot[..3], &[0xff, 0xd8, 0xff], "a JPEG picture");
    assert!(
        shot.len() > 2000 && shot.len() < sesh_gateway_core::sessions::PICTURE_MAX,
        "a page's picture, within what the core keeps: {} bytes",
        shot.len()
    );
    assert!(p.place().ends_with("/article"), "{}", p.place());

    // Put away: the blank page, in the same one page.
    let before = pages(&p.cdp.call("Target.getTargets", json!({})).await.unwrap());
    p.blank().await;
    for _ in 0..25 {
        if p.place() == "about:blank" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(p.place(), "about:blank");
    let after = pages(&p.cdp.call("Target.getTargets", json!({})).await.unwrap());
    assert_eq!(before, after, "the browser keeps its one page");
    assert!(!p.is_closed());

    // Started again at a kept address whose site this chat never opened:
    // it loads, through the egress port.
    p.guard(vec!["elsewhere.example".into()], vec![]);
    let kept = url::Url::parse(&format!("{base}/article")).unwrap();
    assert!(!p.may_go(kept.as_str()), "not a site this chat opened");
    gate.reached.lock().unwrap().clear();
    p.again(&kept);
    for _ in 0..50 {
        if p.place().ends_with("/article") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(p.place().ends_with("/article"), "{}", p.place());
    assert!(
        gate.reached
            .lock()
            .unwrap()
            .iter()
            .any(|h| h == "localhost"),
        "the load left through the egress port: {:?}",
        gate.reached.lock().unwrap()
    );
    // The agent's next call ends that leave.
    p.guard(vec!["elsewhere.example".into()], vec![]);
    assert!(!p.may_go(kept.as_str()));

    // An address on the home network is refused in the browser's words,
    // before any browser is asked: the page stays where it is.
    let screen = sesh_feature_browser::BROWSER
        .reaches
        .session
        .unwrap()
        .screen;
    for private in [
        "http://192.168.1.1/admin",
        "http://10.0.0.1/",
        "http://127.0.0.1:7002/",
    ] {
        let refused = screen.again(at, private).await.unwrap_err();
        assert!(
            refused.text().contains("home network"),
            "{private}: {}",
            refused.text()
        );
    }
    assert!(p.place().ends_with("/article"), "{}", p.place());
}

/// The test's own look into the page: a second CDP session on the page's
/// target, which only this test evaluates in. The gateway's code never
/// does: its one script is `page.js`.
struct Probe {
    cdp: sesh_feature_browser::cdp::Cdp,
    session: String,
}

impl Probe {
    async fn attach(p: &Page) -> Probe {
        let targets = p.cdp.call("Target.getTargets", json!({})).await.unwrap();
        let target = pages(&targets)[0].clone();
        let session = p
            .cdp
            .call(
                "Target.attachToTarget",
                json!({"targetId": target, "flatten": true}),
            )
            .await
            .unwrap()["sessionId"]
            .as_str()
            .unwrap()
            .to_string();
        Probe {
            cdp: p.cdp.clone(),
            session,
        }
    }

    async fn eval(&self, expr: &str) -> serde_json::Value {
        self.cdp
            .call_in(
                Some(&self.session),
                "Runtime.evaluate",
                json!({"expression": expr, "returnByValue": true}),
                Duration::from_secs(10),
            )
            .await
            .unwrap()["result"]["value"]
            .clone()
    }

    /// Waits until `expr` is `want`.
    async fn until(&self, expr: &str, want: serde_json::Value) {
        let mut got = serde_json::Value::Null;
        for _ in 0..50 {
            got = self.eval(expr).await;
            if got == want {
                return;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        panic!("{expr} was {got}, never {want}");
    }

    /// The middle of element `id`, as a fraction of the page.
    async fn middle(&self, id: &str) -> (f64, f64) {
        let r = self
            .eval(&format!(
                "(() => {{ const r = document.getElementById('{id}').getBoundingClientRect(); \
                 return [(r.left + r.width / 2) / innerWidth, (r.top + r.height / 2) / innerHeight, \
                 r.left / innerWidth, r.right / innerWidth]; }})()"
            ))
            .await;
        (r[0].as_f64().unwrap(), r[1].as_f64().unwrap())
    }
}

/// The ids of the browser's pages (tabs), from `Target.getTargets`.
fn pages(targets: &serde_json::Value) -> Vec<String> {
    targets["targetInfos"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["type"] == "page")
        .map(|t| t["targetId"].as_str().unwrap().to_string())
        .collect()
}

/// specs/049 (ADR 0050), on real Chromium: the browser is an ordinary,
/// headed one, kept to its one page at its size; the person's input does
/// in the page what it says; the live view is told where the pointer is.
async fn headed(p: &Arc<Page>, base: &str, refusals: &Refusals, t: Duration) {
    use sesh_feature_browser::cdp::{HEIGHT, WIDTH};
    use sesh_gateway_core::sessions::{Button, Edit, Key, Mark, Mods};
    let none = Mods::default();
    let probe = Probe::attach(p).await;
    p.navigate(&format!("{base}/words"), t).await.unwrap();

    // FR-001, FR-005: not a headless browser; a focused page of 1280 by
    // 800, whatever the browser's own bars take. (Nothing is asserted of
    // `navigator.webdriver` or any other mark: they are Chromium's own.)
    let agent = probe.eval("navigator.userAgent").await;
    assert!(
        !agent.as_str().unwrap().contains("Headless"),
        "a headed browser: {agent}"
    );
    probe
        .until(
            "[innerWidth, innerHeight]",
            json!([WIDTH as i64, HEIGHT as i64]),
        )
        .await;
    probe.until("document.hasFocus()", json!(true)).await;
    assert_eq!(probe.eval("document.visibilityState").await, "visible");
    assert!(
        probe.eval("outerHeight > innerHeight").await == true,
        "a window with the browser's own bars around the page"
    );
    assert!(p.place().ends_with("/words"), "{}", p.place());

    // FR-011, FR-015: the pointer. A hover, a drag that selects, a
    // double-click that selects a word, a right-click the page hears; the
    // live view is told each press, the page is told nothing of that.
    let mut marks = p.marks.subscribe();
    let (hx, hy) = probe.middle("h").await;
    p.move_to(hx, hy).await.unwrap();
    probe
        .until("document.getElementById('h').dataset.over", json!("yes"))
        .await;
    let (_, py) = probe.middle("p").await;
    let left = probe
        .eval("document.getElementById('p').getBoundingClientRect().left / innerWidth")
        .await
        .as_f64()
        .unwrap();
    p.press((left + 0.002, py), Button::Left, 1, none)
        .await
        .unwrap();
    // A little way along the line: some of its words, not all.
    let px = left + 0.06;
    p.move_to(px, py).await.unwrap();
    p.release((px, py), Button::Left, 1, none).await.unwrap();
    let selected = probe.eval("String(getSelection())").await;
    let selected = selected.as_str().unwrap();
    assert!(
        selected.starts_with("hel") && selected.len() < "hello brave new world of words".len(),
        "a drag selects what it passed over: {selected:?}"
    );
    let (wx, wy) = probe.middle("w").await;
    for count in [1, 2] {
        p.press((wx, wy), Button::Left, count, none).await.unwrap();
        p.release((wx, wy), Button::Left, count, none)
            .await
            .unwrap();
    }
    assert_eq!(
        probe.eval("String(getSelection()).trim()").await,
        "lighthouse"
    );
    p.press((wx, wy), Button::Right, 1, none).await.unwrap();
    p.release((wx, wy), Button::Right, 1, none).await.unwrap();
    probe.until("document.title", json!("menu 2")).await;
    let mut seen = vec![];
    while let Ok(Ok(m)) = tokio::time::timeout(Duration::from_millis(200), marks.recv()).await {
        seen.push(m);
    }
    assert!(
        seen.contains(&Mark::Pointer {
            fx: wx,
            fy: wy,
            click: true
        }),
        "{seen:?}"
    );
    assert_eq!(
        probe
            .eval("document.querySelectorAll('body *').length")
            .await,
        // p, p, span, input, div, script: what the page itself holds.
        6,
        "nothing was added to the page"
    );

    // FR-011: the keyboard. A click in the field, then select all and
    // cut empty it, undo brings it back, and Shift with an arrow selects.
    // (After the right-click: the browser's own menu, which no picture
    // shows, holds nothing up.)
    let (ix, iy) = probe.middle("i").await;
    p.press((ix, iy), Button::Left, 1, none).await.unwrap();
    p.release((ix, iy), Button::Left, 1, none).await.unwrap();
    probe.until("document.activeElement.id", json!("i")).await;
    let value = "document.getElementById('i').value";
    p.edit(Edit::SelectAll).await.unwrap();
    p.edit(Edit::Cut).await.unwrap();
    probe.until(value, json!("")).await;
    p.edit(Edit::Undo).await.unwrap();
    probe.until(value, json!("some text here")).await;
    p.edit(Edit::Redo).await.unwrap();
    probe.until(value, json!("")).await;
    p.insert_text("typed").await.unwrap();
    let shift = Mods {
        shift: true,
        ..none
    };
    p.key(Key::ArrowLeft, shift).await.unwrap();
    p.key(Key::ArrowLeft, shift).await.unwrap();
    probe
        .until(
            "(() => { const i = document.getElementById('i'); return [i.selectionStart, i.selectionEnd]; })()",
            json!([3, 5]),
        )
        .await;
    p.key(Key::Backspace, none).await.unwrap();
    probe.until(value, json!("typ")).await;

    // FR-008, FR-010: back and forward through the page's history.
    p.navigate(&format!("{base}/windows"), t).await.unwrap();
    let (back, was) = p.history(-1).await.unwrap().expect("an entry before");
    assert!(was.ends_with("/words"), "{was}");
    assert!(
        p.history(1).await.unwrap().is_none(),
        "nothing after the last"
    );
    p.to_entry(back).await.unwrap();
    probe.until("location.pathname", json!("/words")).await;
    let (forward, next) = p.history(1).await.unwrap().expect("an entry after");
    assert!(next.ends_with("/windows"), "{next}");
    p.to_entry(forward).await.unwrap();
    probe.until("location.pathname", json!("/windows")).await;
    for _ in 0..25 {
        if p.place().ends_with("/windows") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(p.place().ends_with("/windows"), "{}", p.place());

    // FR-006: a window a page opens is closed, and its address opened in
    // the one page; one to the home network is closed and opened nowhere.
    // The one page stays the visible, focused one.
    let click = |label: &'static str| {
        let p = p.clone();
        async move {
            let snap = p.run("snapshot", json!({})).await.unwrap();
            let n = snap["elements"]
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["label"] == label)
                .unwrap_or_else(|| panic!("{label}: {snap}"))["n"]
                .as_u64()
                .unwrap();
            let at = p.run("target", json!({"n": n})).await.unwrap();
            p.click_at(at["x"].as_f64().unwrap(), at["y"].as_f64().unwrap())
                .await
                .unwrap();
        }
    };
    let one_page = || {
        let p = p.clone();
        async move {
            let mut all = json!({});
            for _ in 0..50 {
                all = p.cdp.call("Target.getTargets", json!({})).await.unwrap();
                if pages(&all).len() == 1 {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            panic!("a window a page opened stayed open: {all}");
        }
    };
    // specs/074 FR-004: the window to the home network is caught before
    // it loads: the port never sees it, and its address is kept.
    refusals.take("a");
    p.take_stopped();
    click("Home window").await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    one_page().await;
    assert_eq!(probe.eval("location.pathname").await, "/windows");
    assert!(refusals.take("a").is_empty(), "the window loaded nothing");
    assert_eq!(p.take_stopped(), vec!["http://10.0.0.1/secret".to_string()]);
    click("New window").await;
    probe.until("location.pathname", json!("/article")).await;
    one_page().await;
    probe
        .until("document.visibilityState", json!("visible"))
        .await;
    probe.until("document.hasFocus()", json!(true)).await;

    // FR-007: a page's own dialogs, which no picture shows, hold nothing
    // up: the alert is closed and the question answered "no".
    p.navigate(&format!("{base}/dialogs"), t).await.unwrap();
    click("Ask").await;
    probe.until("document.title", json!("no")).await;

    // FR-009 (the egress port's half): where the person goes leaves
    // through the same port, which refuses the home network.
    refusals.take("a");
    p.open_sends(None, PERSON_SENDS);
    p.go("http://10.0.0.1/admin");
    let mut r = vec![];
    for _ in 0..25 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        r.extend(refusals.take("a"));
        if !r.is_empty() {
            break;
        }
    }
    assert!(
        !r.is_empty() && r.iter().all(|h| h == "10.0.0.1"),
        "the person's navigation to the home network: {r:?}"
    );
}

/// The image's own start: a profile locked by an earlier container (a
/// restored backup, a crash) still starts Chromium. A profile is one
/// agent's container's alone, and a lock naming another host would
/// otherwise stop Chromium for good (found by `lifecycle_stack`, T033;
/// ledger L-OPS-021: a restored install works). Needs the image.
#[test]
#[ignore = "needs the browser image: CI's stack matrix runs it (browser_chrome_stack)"]
fn a_profile_an_earlier_container_locked_still_starts() {
    let image = std::env::var("SESH_TEST_BROWSER_IMAGE")
        .expect("the browser image's start script is tested: set SESH_TEST_BROWSER_IMAGE");
    let profile = std::env::temp_dir().join(format!("sesh-profile-{}", std::process::id()));
    std::fs::create_dir_all(&profile).unwrap();
    std::os::unix::fs::symlink("an-earlier-container-1", profile.join("SingletonLock")).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&profile, std::fs::Permissions::from_mode(0o777)).unwrap();
    }
    let seccomp = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../deploy/browser/seccomp.json"
    );
    let name = format!("sesh-browser-lock-{}", std::process::id());
    let _gone = Chrome::Image(name.clone());
    let out = std::process::Command::new("docker")
        .args(["run", "--detach", "--name", &name, "--security-opt"])
        .arg(format!("seccomp={seccomp}"))
        .args([
            "--cap-drop",
            "ALL",
            "-e",
            "SESH_PROXY=http://127.0.0.1:9",
            "-v",
        ])
        .arg(format!("{}:/profile", profile.display()))
        .arg(&image)
        .output()
        .expect("docker runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let started = std::time::Instant::now();
    let answers = loop {
        let probe = std::process::Command::new("docker")
            .args([
                "exec",
                &name,
                "bash",
                "-c",
                "exec 3<>/dev/tcp/127.0.0.1/9223",
            ])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if probe || started.elapsed() > Duration::from_secs(30) {
            break probe;
        }
        std::thread::sleep(Duration::from_millis(500));
    };
    let logs = std::process::Command::new("docker")
        .args(["logs", &name])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stderr).into_owned())
        .unwrap_or_default();
    let _ = std::fs::remove_dir_all(&profile);
    assert!(
        answers,
        "Chromium didn't start on a profile locked by an earlier container: {logs}"
    );
}
