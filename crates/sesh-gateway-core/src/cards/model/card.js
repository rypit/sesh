// sesh's one card script (specs/035 research R4, contracts/card-page.md).
// It asks the gateway with the secret in the frame's own fragment, puts
// the card the gateway drew in place, and wires it by its data
// attributes. It tells the chat the card's height and nothing else, and
// acts on nothing the chat sends. Every word it shows is the gateway's.
"use strict";
const secret = location.hash.slice(1);
// The schedules card's older address (`/frame/`) is only a shell: it
// asks and acts at the card's own.
const base = location.pathname.replace(/\/+$/, "").replace(/^\/frame\//, "/schedules-card/");
const kept = new Map();
let last = null, digest = null, timer = null;
// Where the card asks, and with which secret: its own address, until an
// answer hands it on to the card it shows (`at`: a task's login card
// shows a site login card made for it).
let here = base, key = secret;

// The chat app's light or dark reaches the frame as its colour scheme
// (its page sets it on the frame); a class on the page lets an operator's
// theme rules for `.dark` apply.
const scheme = matchMedia("(prefers-color-scheme: dark)");
const paint = () => {
  document.documentElement.classList.toggle("dark", scheme.matches);
  document.documentElement.classList.toggle("light", !scheme.matches);
};
paint();
scheme.addEventListener("change", paint);

const tell = () => {
  if (parent !== window) parent.postMessage({type: "sesh:height", height: Math.ceil(document.body.getBoundingClientRect().height) + 16}, "*");
};
new ResizeObserver(tell).observe(document.body);
const say = (m) => {
  const r = document.getElementById("result");
  if (r) r.textContent = m || "";
  tell();
};

async function post(path, body) {
  try {
    const r = await fetch(path, {method: "POST", headers: {"content-type": "application/json"},
      body: JSON.stringify(Object.assign({secret: key}, body))});
    return [r.status, await r.json().catch(() => ({}))];
  } catch (e) {
    return [0, {}];
  }
}

// A time the gateway drew in UTC because it doesn't know the person's
// zone (`data-at`): said again in the browser's own zone, in words, as
// the gateway says one it knows ("today at 10:00", "in 15 minutes").
// Every other time is already in the person's own.
function times(card) {
  const rel = new Intl.RelativeTimeFormat(undefined, {numeric: "auto"});
  const midnight = (x) => { const y = new Date(x); y.setHours(0, 0, 0, 0); return y; };
  for (const t of card.querySelectorAll("time[data-at]")) {
    const d = new Date(t.dataset.at);
    if (isNaN(d)) continue;
    const n = Math.round((midnight(d) - midnight(Date.now())) / 86400000);
    const year = d.getFullYear() === new Date().getFullYear() ? undefined : "numeric";
    const clock = d.toLocaleTimeString(undefined, {hour: "2-digit", minute: "2-digit"});
    const full = d.toLocaleDateString(undefined, {day: "numeric", month: "long", year: "numeric"});
    const day = Math.abs(n) <= 1 ? rel.format(n, "day")
      : n > 1 && n < 7 ? d.toLocaleDateString(undefined, {weekday: "long"})
      : d.toLocaleDateString(undefined, {day: "numeric", month: "long", year});
    const style = t.dataset.style;
    if (style === "relative") {
      const m = Math.round((d - Date.now()) / 60000), a = Math.abs(m);
      t.textContent = a < 60 ? rel.format(m, "minute") : a < 2880 ? rel.format(Math.round(m / 60), "hour") : rel.format(Math.round(m / 1440), "day");
    } else if (style === "date") {
      t.textContent = Math.abs(n) <= 1 ? day : full;
    } else if (style === "time") {
      t.textContent = clock;
    } else if (style === "day") {
      t.textContent = Math.abs(n) <= 1 ? day.charAt(0).toUpperCase() + day.slice(1)
        : d.toLocaleDateString(undefined, {weekday: "long", day: "numeric", month: "long", year});
    } else {
      t.textContent = day + " at " + clock;
    }
  }
}

function draw(s, t, said) {
  const old = document.getElementById("card");
  if (s === 200 && typeof t.html === "string" && t.html !== last) {
    // The gateway's own drawing of the card, outside text escaped there.
    old.outerHTML = t.html;
    last = t.html;
    const card = document.getElementById("card");
    for (const d of card.querySelectorAll("details[data-k]")) {
      if (kept.has(d.dataset.k)) d.open = kept.get(d.dataset.k);
      d.addEventListener("toggle", () => { kept.set(d.dataset.k, d.open); tell(); });
    }
    for (const b of card.querySelectorAll("button[data-act]")) b.addEventListener("click", () => act(b, b));
    // A long list of steps scrolls to where the job stands: its first
    // step not yet done, or its end (specs/101).
    for (const l of card.querySelectorAll(".track.long")) {
      const at = l.querySelector("li:not(.proven):not(.skipped)");
      l.scrollTop = at ? at.offsetTop : l.scrollHeight;
    }
    times(card);
  }
  if (s === 200 && typeof t.digest === "string") digest = t.digest;
  if (s === 200 && t.at && typeof t.at.path === "string" && typeof t.at.secret === "string"
      && /^\/[a-z]/.test(t.at.path)) {
    here = t.at.path.replace(/\/+$/, "");
    key = t.at.secret;
  }
  for (const b of document.querySelectorAll("#card button")) b.disabled = false;
  say(said || t.message || (s === 200 ? "" : s ? "Error " + s : "The gateway can't be reached."));
  clearTimeout(timer);
  const n = Number(document.getElementById("card").dataset.poll);
  if (s === 200 && n > 0) timer = setTimeout(() => load(), n * 1000);
}

async function load(said) {
  // The address's query (a note's counts, a card's focus) goes along to
  // the card's own address: the gateway shows it as a hint, never trusts it.
  const q = here === base ? location.search : "";
  const [s, t] = await post(here + "/state" + q, {});
  draw(s, t, said);
}

// A thing that can't be undone asks first, in place: a frame can't ask
// with a dialog.
function ask(b) {
  const box = document.createElement("span"), q = document.createElement("span");
  const go = document.createElement("button"), keep = document.createElement("button");
  box.className = "acts";
  q.className = "ask";
  q.textContent = b.dataset.ask || "";
  go.type = keep.type = "button";
  go.className = "go";
  go.textContent = b.dataset.go || b.textContent;
  keep.className = "keep";
  keep.textContent = b.dataset.keep || "Keep";
  go.addEventListener("click", () => run(b, box));
  keep.addEventListener("click", () => { box.replaceWith(b); b.focus(); tell(); });
  box.append(q, go, keep);
  b.replaceWith(box);
  go.focus();
  tell();
}

function act(b, at) {
  if (b.hasAttribute("data-danger")) return ask(b);
  return run(b, at);
}

// What a field holds, as its handler reads it: the one in the button's
// own row or group first (a memory's editor), else the card's.
function value(card, scope, name) {
  const named = (el) => [...el.querySelectorAll("input, textarea")].filter(e => e.name === name);
  let els = scope ? named(scope) : [];
  if (!els.length) els = named(card);
  if (!els.length) return undefined;
  const e = els[0];
  if (e.type === "radio") { const c = els.find(x => x.checked); return c ? c.value : null; }
  // Many boxes of one name (a list's rows): the values of those ticked.
  if (e.type === "checkbox" && e.hasAttribute("value")) return els.filter(x => x.checked).map(x => x.value);
  if (e.type === "checkbox") return e.checked;
  if (e.type === "number") return Number(e.value);
  return e.value;
}

function replace(prefix, address) {
  let u;
  try { u = new URL(address, location.href); } catch (e) { return false; }
  if (u.host !== location.host || !u.pathname.startsWith(prefix)) return false;
  location.replace(u.pathname + u.search + u.hash);
  return true;
}

// A window of the gateway's own (a consent's first address): never
// another host's, never outside the button's prefix, never with a
// query or a fragment of the answer's.
function leave(prefix, address) {
  let u;
  try { u = new URL(address, location.href); } catch (e) { return; }
  if (u.host !== location.host || !u.pathname.startsWith(prefix)) return;
  window.open(u.pathname, "_blank", "noopener");
}

// An outside address the person chose to open (an outside link's
// page): a web one only, whole, with no referrer; in a tab of its own
// when the card is framed, or when the button says the page is worked
// in beside the card (a connect card's steps).
function out(address, beside) {
  let u;
  try { u = new URL(address); } catch (e) { return; }
  if (u.protocol !== "https:" && u.protocol !== "http:") return;
  if (parent === window && !beside) location.assign(u.href);
  else window.open(u.href, "_blank", "noopener,noreferrer");
}

async function run(b, at) {
  const card = document.getElementById("card"), path = b.dataset.path || "";
  const row = at.closest("[data-id]");
  if (b.hasAttribute("data-toggle")) {
    // The group's other face, in place: nothing is asked or sent.
    const g = b.closest(".group");
    if (g) for (const f of g.querySelectorAll(":scope > .view, :scope > .edit")) f.hidden = !f.hidden;
    const field = g && g.querySelector(".edit:not([hidden]) textarea");
    if (field) field.focus();
    tell();
    return;
  }
  if (b.hasAttribute("data-replace") && !path) {
    // Another card with the same grant, and the row's id after it (a
    // task's login card): nothing to ask.
    const grant = location.pathname.split("/")[2] || "";
    const id = row ? "/" + encodeURIComponent(row.dataset.id) : "";
    location.replace(b.dataset.replace + grant + id + location.hash);
    return;
  }
  const body = {action: b.dataset.act};
  if (row) body.id = row.dataset.id;
  if (digest) body.digest = digest;
  for (const name of (b.dataset.collect || "").split(" ").filter(Boolean)) body[name] = value(card, row, name);
  for (const x of card.querySelectorAll("button")) x.disabled = true;
  say("Working…");
  const [s, t] = await post(path ? here + "/" + path : here, body);
  if (b.hasAttribute("data-replace") && s === 200 && t.replace && typeof t.replace.address === "string"
      && replace(b.dataset.replace, t.replace.address)) return;
  if (b.hasAttribute("data-leave") && s === 200 && t.leave && typeof t.leave.address === "string")
    leave(b.dataset.leave, t.leave.address);
  if (b.hasAttribute("data-out") && s === 200 && t.out && typeof t.out.address === "string")
    out(t.out.address, b.dataset.out === "beside");
  // An answer counts only once the person's signed-in page sends its
  // code back (specs/123 contracts/card-messages.md). Only the chat app
  // may frame a card, so only it hears this.
  if (s === 200 && typeof t.answer === "string") {
    if (parent === window) t.message = "Open this card in your chat to answer it.";
    else parent.postMessage({type: "sesh:answer", code: t.answer}, "*");
  }
  if (s === 200 && typeof t.html === "string") draw(s, t, t.message);
  else await load(t.message || (s ? "Error " + s : "The gateway can't be reached."));
}

for (const d of document.querySelectorAll("details")) d.addEventListener("toggle", tell);
load();

// A count of ticked boxes on a button (a list's, specs/100): kept as the
// boxes change, from the boxes alone.
function ticked() {
  for (const n of document.querySelectorAll("[data-ticked]")) {
    const boxes = [...document.querySelectorAll("input[type=checkbox]")].filter(b => b.name === n.dataset.ticked);
    n.textContent = String(boxes.filter(b => b.checked).length);
  }
}
document.addEventListener("change", e => { if (e.target && e.target.type === "checkbox") ticked(); });
