//! A software passkey for the tests (specs/123 T017): a P-256 key that
//! answers creation and request options as a platform authenticator and
//! the page (`app/js/signin.js`'s `attestationJSON`, `assertionJSON`)
//! would, with its flags, origin, relying party and counter set by the
//! test. Its CBOR is written here by hand: only what a passkey sends.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use p256_signer::ecdsa::signature::Signer;
use p256_signer::ecdsa::{Signature, SigningKey};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const UP: u8 = 0x01;
const UV: u8 = 0x04;
const AT: u8 = 0x40;

pub(crate) struct Passkey {
    key: SigningKey,
    /// The credential's id.
    pub id: Vec<u8>,
    /// The user handle the creation options gave it.
    pub user: Vec<u8>,
    /// The origin its client data names.
    pub origin: String,
    /// The relying party it signs for; `None` for the options' own.
    pub rp: Option<String>,
    /// Whether it says the user was verified.
    pub verified: bool,
    /// Its sign counter, moved on before each use; `None` keeps none.
    pub counter: Option<u32>,
}

fn b64(b: &[u8]) -> String {
    B64.encode(b)
}

fn head(major: u8, n: usize) -> Vec<u8> {
    let m = major << 5;
    match n {
        0..=23 => vec![m | n as u8],
        24..=0xff => vec![m | 24, n as u8],
        _ => {
            let mut v = vec![m | 25];
            v.extend_from_slice(&(n as u16).to_be_bytes());
            v
        }
    }
}

fn text(s: &str) -> Vec<u8> {
    let mut v = head(3, s.len());
    v.extend_from_slice(s.as_bytes());
    v
}

fn bytes(b: &[u8]) -> Vec<u8> {
    let mut v = head(2, b.len());
    v.extend_from_slice(b);
    v
}

/// A small integer, as CBOR writes it: 0..=23 or -1..=-24.
fn int(i: i8) -> Vec<u8> {
    if i >= 0 {
        head(0, i as usize)
    } else {
        head(1, (-1 - i) as usize)
    }
}

impl Passkey {
    /// A new passkey answering from `origin`.
    pub fn new(origin: &str) -> Passkey {
        let secret = sesh_core::util::random_bytes(32).unwrap();
        Passkey {
            key: SigningKey::from_slice(&secret).unwrap(),
            id: sesh_core::util::random_bytes(32).unwrap(),
            user: vec![],
            origin: origin.into(),
            rp: None,
            verified: true,
            counter: None,
        }
    }

    fn rp_of(&self, options: &Value, key: &str) -> String {
        self.rp.clone().unwrap_or_else(|| {
            let v = if key == "rp" {
                &options["rp"]["id"]
            } else {
                &options[key]
            };
            v.as_str().unwrap().to_string()
        })
    }

    fn flags(&self, more: u8) -> u8 {
        UP | more | if self.verified { UV } else { 0 }
    }

    fn count(&mut self) -> u32 {
        match &mut self.counter {
            Some(c) => {
                *c += 1;
                *c
            }
            None => 0,
        }
    }

    fn client_data(&self, kind: &str, options: &Value) -> Vec<u8> {
        json!({
            "type": kind,
            "challenge": options["challenge"],
            "origin": self.origin,
            "crossOrigin": false,
        })
        .to_string()
        .into_bytes()
    }

    /// The COSE key of its public half.
    fn cose(&self) -> Vec<u8> {
        let p = self.key.verifying_key().to_encoded_point(false);
        let mut v = head(5, 5);
        v.extend(int(1));
        v.extend(int(2)); // kty: EC2
        v.extend(int(3));
        v.extend(int(-7)); // alg: ES256
        v.extend(int(-1));
        v.extend(int(1)); // crv: P-256
        v.extend(int(-2));
        v.extend(bytes(p.x().unwrap()));
        v.extend(int(-3));
        v.extend(bytes(p.y().unwrap()));
        v
    }

    /// The browser's answer to creation `options`, as the page sends it.
    pub fn create(&mut self, options: &Value) -> Value {
        self.user = B64.decode(options["user"]["id"].as_str().unwrap()).unwrap();
        let rp = self.rp_of(options, "rp");
        let mut auth = Sha256::digest(rp.as_bytes()).to_vec();
        auth.push(self.flags(AT));
        auth.extend_from_slice(&self.count().to_be_bytes());
        auth.extend_from_slice(&[0u8; 16]); // aaguid
        auth.extend_from_slice(&(self.id.len() as u16).to_be_bytes());
        auth.extend_from_slice(&self.id);
        auth.extend(self.cose());
        let mut att = head(5, 3);
        att.extend(text("fmt"));
        att.extend(text("none"));
        att.extend(text("attStmt"));
        att.extend(head(5, 0));
        att.extend(text("authData"));
        att.extend(bytes(&auth));
        json!({
            "id": b64(&self.id),
            "rawId": b64(&self.id),
            "type": "public-key",
            "response": {
                "attestationObject": b64(&att),
                "clientDataJSON": b64(&self.client_data("webauthn.create", options)),
                "transports": ["internal", "hybrid"],
            },
            "extensions": {},
        })
    }

    /// The browser's answer to request `options`, as the page sends it.
    pub fn get(&mut self, options: &Value) -> Value {
        let rp = self.rp_of(options, "rpId");
        let mut auth = Sha256::digest(rp.as_bytes()).to_vec();
        auth.push(self.flags(0));
        auth.extend_from_slice(&self.count().to_be_bytes());
        let client = self.client_data("webauthn.get", options);
        let mut signed = auth.clone();
        signed.extend_from_slice(&Sha256::digest(&client));
        let sig: Signature = self.key.sign(&signed);
        json!({
            "id": b64(&self.id),
            "rawId": b64(&self.id),
            "type": "public-key",
            "response": {
                "authenticatorData": b64(&auth),
                "clientDataJSON": b64(&client),
                "signature": b64(sig.to_der().as_bytes()),
                "userHandle": b64(&self.user),
            },
            "extensions": {},
        })
    }
}
