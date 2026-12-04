//! A card's look (specs/034, ADR 0040): the one place that says how a
//! page sesh shows in a frame in the chat looks. Every card carries
//! `STYLE` (the frame rule, the base style and the buttons) and adds
//! only rules of its own after it; `pages::tests::
//! every_frame_in_the_chat_is_a_card` checks every framed page for it.
//!
//! Buttons: a plain `button` is the main action, `.alt` is secondary,
//! `.sm` is small, and `.danger`, then `.sure-go` on the second tap, mark
//! a thing that can't be undone (a frame can't ask with a dialog).

use super::*;

// The model is used by the cards as they move onto it (specs/035 Phase 7).
#[allow(dead_code)]
pub(crate) mod words;

/// The fragments, as literals, so `STYLE` is one constant and the frame
/// rule is written once.
macro_rules! frame {
    () => {
        "#card{border:1px solid #d4d4dc;border-radius:12px;padding:14px 16px}"
    };
}

macro_rules! base {
    () => {
        "body{font:14px system-ui;margin:2px}\
.who{font-size:13px;opacity:.7;margin:0 0 2px}h1{font-size:20px;margin:0 0 8px;overflow-wrap:anywhere}\
.note{font-size:13px;opacity:.8;margin:0 0 10px}bdi{unicode-bidi:isolate}\
details{font-size:13px;margin-top:10px}details>summary{opacity:.75;cursor:pointer}\
.row{display:flex;flex-wrap:wrap;gap:8px;align-items:center;margin:14px 0 2px}\
.item{display:flex;flex-wrap:wrap;align-items:center;gap:8px 10px;padding:9px 0;border-top:1px solid #8883}.item small{display:block;font-size:12px;opacity:.7}\
.item .sp,.item .sure{margin-left:auto;display:flex;flex-wrap:wrap;gap:6px;align-items:center}.item [hidden]{display:none}\
.exp{font-size:13px;opacity:.7;margin-left:auto}#result{font-size:14px;margin:8px 0 0}\
@media(prefers-color-scheme:dark){body{background:#111;color:#eee}}"
    };
}

macro_rules! buttons {
    () => {
        "button{display:inline-block;box-sizing:border-box;min-height:40px;border-radius:9px;padding:8px 18px;font-size:15px;font-weight:600;\
border:1px solid #1b1b1f;background:#1b1b1f;color:#fff;text-decoration:none;line-height:22px}\
button.alt{background:transparent;color:inherit;border-color:#9a9aa6;font-weight:400}\
button.sm{min-height:32px;padding:4px 12px;font-size:13px}button.danger{background:transparent;color:#a3261a;border-color:#d9a19b;font-weight:400}\
button.sure-go{background:#a3261a;border-color:#a3261a;color:#fff}\
@media(prefers-color-scheme:dark){button{background:#ececf1;color:#171717;border-color:#ececf1}\
button.alt{background:transparent;color:inherit;border-color:#777}button.danger{background:transparent;color:#ff9d92;border-color:#7a3a34}\
button.sure-go{background:#c0392b;border-color:#c0392b;color:#fff}}"
    };
}

/// The frame every card is drawn in: its border, corners and padding,
/// on `#card`. Pages carry it inside `STYLE`; the tests look for it.
#[cfg(test)]
pub(crate) const FRAME: &str = frame!();

/// The buttons alone, for a window a card opens (the live view's), so
/// it keeps the cards' buttons and colours.
pub(crate) const BUTTONS: &str = buttons!();

/// A card's whole shared style: the frame, the base (body, headings,
/// `.who`, `.note`, rows, `.item` rows, `details`, `#result`, `.exp`,
/// dark colours) and the buttons.
pub(crate) const STYLE: &str = concat!(frame!(), base!(), buttons!());

/// What every card's script starts with: one way to ask the gateway,
/// a line for what happened, and the frame's height. The card tells the
/// chat a number and nothing else, and acts on nothing the chat sends.
pub(super) const BASE_JS: &str = r#"async function post(url, body) {
  const r = await fetch(url, {method: "POST", headers: {"content-type": "application/json"}, body: JSON.stringify(body)});
  return [r.status, await r.json().catch(() => ({}))];
}
const tell = () => { if (parent !== window) parent.postMessage({type: "iframe:height", height: Math.ceil(document.body.getBoundingClientRect().height) + 16}, "*"); };
const say = (m) => { document.getElementById("result").textContent = m || ""; };
new ResizeObserver(tell).observe(document.body);"#;

/// A card whose script fills it: `#body` says "Loading…" until it does.
/// It holds nothing of the request: its script asks with the secret in
/// the frame's own address. No cookie, no stored state. `style` is the
/// card's own rules, after the shared ones.
pub(super) fn shell(title: &str, style: &str, script: &str) -> Response {
    page(title, style, "Loading…", script)
}

/// A card with `body` (the gateway's own HTML, escaped where it must
/// be) in `#body`, then `#result`, and `BASE_JS` before `script`.
pub(super) fn page(title: &str, style: &str, body: &str, script: &str) -> Response {
    let nonce = sesh_core::util::random_hex(16).unwrap_or_default();
    let html = format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'>\
<title>{title}</title><style>{STYLE}{style}</style>\
<div id=card><div id=body>{body}</div><p id=result></p></div><script nonce={nonce}>{BASE_JS}\n{script}</script>"
    );
    (super::my_schedules::headers(&nonce, true), Html(html)).into_response()
}
