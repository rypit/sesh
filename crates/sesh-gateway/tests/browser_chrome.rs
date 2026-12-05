//! The browser feature's seam against a real Chromium (specs/010; ADR 0043
//! d23): what a fake can't prove. Chromium is the `sesh-browser:dev`
//! image's (`SESH_TEST_BROWSER_IMAGE`, run on the host's network with
//! sesh's seccomp profile and its own sandbox on), or a Chromium on this
//! machine (`SESH_TEST_CHROME`, for a developer's loop). Neither given: it
//! fails, never passes.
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
use serde_json::json;
use sesh_gateway::core::egress::{Proxy, Refusals};
use sesh_gateway::features::browser::cdp::{Page, read_fresh, ws_url};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;

#[derive(Default, Clone)]
struct Seen(Arc<Mutex<Vec<String>>>);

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
        .route("/sub", get(|| async { Html("<html><body><p>Hello</p><img src='http://192.168.1.1/x.png'></body></html>") }))
        .route("/socket", get(|| async { Html("<html><body><p>Talking</p><script>new WebSocket('ws://172.16.5.4/live')</script></body></html>") }))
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
        "--headless=new",
        &format!("--remote-debugging-port={cdp}"),
        "--remote-allow-origins=*",
        &format!("--user-data-dir={profile}"),
        &format!("--proxy-server={proxy}"),
        "--proxy-bypass-list=<-loopback>",
        "--disable-background-networking",
        "--disable-component-update",
        "--no-first-run",
        "--no-default-browser-check",
        "--force-webrtc-ip-handling-policy=disable_non_proxied_udp",
        "--window-size=1280,800",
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
        "/../../deploy/browser/seccomp.json"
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
        "--entrypoint",
        "chromium",
        &image,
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
    tokio::spawn(
        Proxy {
            agent: "a".into(),
            allow: vec!["localhost".into()],
            refusals: refusals.clone(),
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
    let t = Duration::from_secs(15);
    let base = format!("http://localhost:{port}");

    // L-OTH-017: a read is the article's main text as Markdown, in a fresh
    // context, through the egress port.
    let page = read_fresh(&p.cdp, &proxy, &format!("{base}/article"), 50_000, t)
        .await
        .unwrap();
    let md = page["markdown"].as_str().unwrap();
    assert!(
        md.contains("# The Varden beacon") && md.contains("1873"),
        "{md}"
    );
    assert!(!md.contains("menu") && !md.contains("color:red"), "{md}");

    // L-EGR-018: a redirect to the home network is refused by the port.
    refusals.take("a");
    let _ = read_fresh(&p.cdp, &proxy, &format!("{base}/redirect"), 50_000, t).await;
    let r = refusals.take("a");
    assert!(!r.is_empty() && r.iter().all(|h| h == "10.0.0.1"), "{r:?}");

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
        "/../../deploy/browser/seccomp.json"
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
