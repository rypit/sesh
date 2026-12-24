//! `browser_chrome_stack`: the browser feature's seam against the real
//! Chromium of the `sesh-browser:dev` image (ADR 0043 d23; ledger
//! L-OTH-017, L-EGR-018, L-FIL-025, L-CRD-044, L-CNT-033, L-SEC-013): the
//! browser feature's own test, `crates/features/browser/tests/browser_chrome.rs`, run
//! with the image. It starts no stack. A missing image or Docker fails
//! it; it never passes by doing nothing. `SESH_TEST_CHROME` (a Chromium
//! on this machine) runs it without the image.

use super::*;

#[test]
#[ignore = "needs Docker and the sesh-browser:dev image; run with `make stack-test`"]
pub(crate) fn browser_chrome_stack() {
    let mut cmd = Command::new(env!("CARGO"));
    cmd.args([
        "test",
        "--locked",
        "-p",
        "sesh-feature-browser",
        "--test",
        "browser_chrome",
        "--",
        "--ignored",
        "--nocapture",
    ]);
    if std::env::var_os("SESH_TEST_CHROME").is_none() {
        let image = Command::new("docker")
            .args(["image", "inspect", "sesh-browser:dev"])
            .output()
            .expect("Docker runs");
        assert!(
            image.status.success(),
            "the browser image is needed: make images IMAGES=browser"
        );
        cmd.env("SESH_TEST_BROWSER_IMAGE", "sesh-browser:dev");
    }
    let status = cmd.status().expect("cargo runs");
    assert!(
        status.success(),
        "L-OTH-017, L-EGR-018, L-FIL-025, L-CRD-044, L-CNT-033, L-SEC-013: the real-browser test failed"
    );
}
