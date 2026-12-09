//! testcred's fake: the test credential's upstream (specs/004 research.md
//! R7), `GET /testcred`, as `features/testcred` sends it. 200 only for the
//! credential whose SHA-256 the test expects (`STUB_TESTCRED_SHA256`); the
//! value itself is never stored or logged here.

use super::{Reply, Req};

pub fn ok(bearer: &str, want_sha256: &str) -> bool {
    use sha2::{Digest, Sha256};
    let got: String = Sha256::digest(bearer.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    !bearer.is_empty() && !want_sha256.is_empty() && got == want_sha256
}

pub fn handle(r: &Req) -> Option<Reply> {
    if r.method != "GET" || r.path() != "/testcred" {
        return None;
    }
    let bearer = r.authorization.strip_prefix("Bearer ").unwrap_or("");
    let want = std::env::var("STUB_TESTCRED_SHA256").unwrap_or_default();
    Some(if ok(bearer, &want) {
        Reply::new(200, "text/plain", "ok")
    } else {
        Reply::new(401, "text/plain", "no")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_accepts_only_the_expected_hash() {
        // sha256("abc")
        let want = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(ok("abc", want));
        assert!(!ok("abd", want) && !ok("", want) && !ok("abc", ""));
    }
}
