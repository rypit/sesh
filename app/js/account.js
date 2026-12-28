// account.js: how the person signs in, the theme, their sign-ins
// (specs/123-own-chat-app, user story 10, contracts/app-api.md §3).

import { del, get, post, seg } from "./api.js";
import { el } from "./markdown.js";
import { shortDate, usedWhen } from "./times.js";
import { attestationJSON, creationOptions, deviceName, handheld, passwordProblem } from "./signin.js";
import { icon } from "./chat.js";
import { ask } from "./list.js";
import * as whereabouts from "./whereabouts.js";

let A = null;
const $ = (id) => document.getElementById(id);
const d = () => document;
let editing = false;
let where = null;

function say(words) {
  $("account-err").textContent = words || "";
  $("account-err").hidden = !words;
}

async function fresh() {
  const yes = await ask({
    title: "Sign in again first",
    words: "Changing how you sign in needs a sign-in from the last 10 minutes. Sign in again, then come back to Account.",
    yes: "Sign in again",
    no: "Not now",
  });
  if (yes) A.signOut();
}

function when(iso, now) {
  return iso ? usedWhen(iso, now) : "";
}

function passwordForm(has) {
  const cur = has ? el(d(), "input", { class: "t", type: "password", autocomplete: "current-password" }) : null;
  const pw = el(d(), "input", { class: "t", type: "password", autocomplete: "new-password", placeholder: "At least 12 characters" });
  const err = el(d(), "p", { class: "err", role: "alert", hidden: true });
  const save = el(d(), "button", { class: "btn", type: "submit", text: "Save" });
  const cancel = el(d(), "button", { class: "btn alt", type: "button", text: "Cancel", on: { click: () => { editing = false; draw(); } } });
  const form = el(d(), "form", { class: "inline" },
    el(d(), "input", { class: "hide", autocomplete: "username", value: A.me?.user || "", readonly: true, tabindex: "-1", "aria-hidden": "true" }),
    cur ? el(d(), "label", { class: "f" }, el(d(), "span", { text: "Current password" }), cur) : null,
    el(d(), "label", { class: "f" }, el(d(), "span", { text: has ? "New password" : "Password" }), pw),
    err, el(d(), "div", { class: "acts" }, save, cancel));
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    const problem = passwordProblem(pw.value);
    const show = (w) => { err.textContent = w; err.hidden = !w; };
    if (problem) return show(problem);
    save.disabled = true;
    const body = { password: pw.value };
    if (cur) body.current = cur.value;
    const r = await post("/api/methods/password", body);
    save.disabled = false;
    if (r.ok) { editing = false; await show_(); say(""); $("others").textContent = "Your password is saved. Every other device was signed out."; return; }
    if (r.data?.error === "fresh") { show(""); return fresh(); }
    if (r.status === 401) return show("Your current password doesn't match.");
    if (r.status !== 403) show("That didn't save. Try again.");
  });
  setTimeout(() => (cur || pw).focus(), 0);
  return form;
}

async function removeMethod(m) {
  const yes = await ask({ title: `Remove the passkey on ${m.device || "this device"}?`, words: "You won't be able to sign in with it again.", yes: "Remove", danger: true, no: "Keep" });
  if (!yes) return;
  const r = await del(`/api/methods/${seg(m.id)}`);
  if (r.ok) return show_();
  if (r.status === 409) say("This is your only way to sign in. Add another before you remove it.");
  else if (r.data?.error === "fresh") fresh();
  else if (r.status !== 403) say("That didn't remove it. Try again.");
}

async function addPasskey() {
  say("");
  const begin = await post("/api/methods/passkey/begin");
  if (begin.data?.error === "fresh") return fresh();
  if (!begin.ok) { if (begin.status !== 403) say("A passkey can't be added right now. Try again."); return; }
  let c;
  try {
    c = await navigator.credentials.create({ publicKey: creationOptions(begin.data) });
  } catch (e) {
    if (e?.name !== "NotAllowedError" && e?.name !== "AbortError") say("This device couldn't make a passkey.");
    return;
  }
  if (!c) return;
  const r = await post("/api/methods/passkey/finish", { attestation: attestationJSON(c), device: deviceName(navigator.userAgent) });
  if (r.data?.error === "fresh") return fresh();
  if (!r.ok) { if (r.status !== 403) say("That passkey wasn't added. Try again."); return; }
  show_();
}

function draw() {
  const me = A.me || {};
  const now = new Date();
  const methods = Array.isArray(me.methods) ? me.methods : [];
  const rows = [];
  for (const m of methods.filter((x) => x.kind === "passkey")) {
    const used = when(m.used_at, now);
    rows.push(el(d(), "div", { class: "rowi" }, el(d(), "span", { class: "tile" }, icon("face")),
      el(d(), "div", { class: "grow", text: `Passkey on ${m.device || "a device"}` },
        el(d(), "small", { text: [m.added_at ? `Added ${shortDate(m.added_at)}` : "", used ? `used ${used}` : "not used yet"].filter(Boolean).join(" · ") })),
      el(d(), "button", { class: "sm", type: "button", text: "Remove", on: { click: () => removeMethod(m) } })));
  }
  const pw = methods.find((x) => x.kind === "password");
  rows.push(el(d(), "div", { class: "rowi" }, el(d(), "span", { class: "tile" }, icon("lock")),
    el(d(), "div", { class: "grow", text: "Password" }, el(d(), "small", { text: pw ? (pw.added_at ? `Set ${shortDate(pw.added_at)}` : "Set") : "Not set" })),
    editing ? null : el(d(), "button", { class: "sm", type: "button", text: pw ? "Change" : "Set", on: { click: () => { editing = true; draw(); } } })));
  if (editing) rows.push(passwordForm(!!pw));
  $("methods").replaceChildren(...rows);
  $("add-passkey").closest(".rowi").hidden = !globalThis.PublicKeyCredential;

  for (const b of $("theme").querySelectorAll("button")) b.setAttribute("aria-checked", String(b.dataset.theme === A.theme()));
  $("zone").textContent = zoneWords(me);
  drawWhere(now);

  const signins = Array.isArray(me.signins) ? me.signins : [];
  $("signins").replaceChildren(...signins.map((s) => el(d(), "div", { class: "rowi" }, el(d(), "span", { class: "tile" }, icon(handheld(s.device) ? "phone" : "device")),
    el(d(), "div", { class: "grow", text: `${s.device || "A browser"}${s.current ? " · this device" : ""}` },
      el(d(), "small", { text: s.used_at ? `Used ${when(s.used_at, now)}` : "" })))));
  const cur = signins.find((s) => s.current);
  $("this-device").textContent = cur?.device ? `Signed in here on ${cur.device}` : "Signed in on this device";
  const others = signins.filter((s) => !s.current).length;
  $("others").textContent = others ? `${others} other device${others === 1 ? "" : "s"}` : "No other devices";
  $("signout-others").disabled = !others;
}

/** The zone sesh uses for them, and where it came from (specs/124 §3). */
export function zoneWords(me) {
  if (!me?.zone_given) return "None given yet, so sesh uses UTC.";
  const from = me.zone_from === "operator" ? "set by whoever runs sesh" : "from this browser";
  return `${me.zone}, ${from}.`;
}

/** The kept location as Account says it (FR-032): one of four states. */
export function whereWords(w, refused, now) {
  switch (whereabouts.stateOf(w, refused)) {
    case "off": return "Off. sesh keeps no location.";
    case "refused": return "This browser said no. Allow location for this site to use it.";
    case "none": return "On. No location taken yet.";
    default: {
      const l = w.location;
      const parts = [l.town ? `Near ${l.town}` : "Kept"];
      const age = when(l.taken, now);
      if (age) parts.push(age);
      if (l.accuracy_m) parts.push(`within ${l.accuracy_m} m`);
      return parts.join(" · ");
    }
  }
}

function drawWhere(now) {
  const refused = whereabouts.browserRefused();
  $("where").textContent = where ? whereWords(where, refused, now) : "";
  const on = where?.location_on !== false;
  for (const b of $("where-on").querySelectorAll("button")) b.setAttribute("aria-checked", String((b.dataset.on === "true") === on));
  $("where-clear").hidden = !where?.location;
}

async function readWhere() {
  const r = await get("/api/whereabouts");
  if (r.ok) where = r.data;
  drawWhere(new Date());
}

async function show_() {
  const r = await get("/api/me");
  if (!r.ok) { if (r.status !== 403) say("Account can't be read right now."); return; }
  A.me = r.data;
  draw();
  readWhere();
}

/** Shows Account with what /api/me says now. */
export function show(app) {
  A = app;
  say("");
  editing = false;
  if (A.me) draw();
  show_();
}

export function mount(app) {
  A = app;
  $("account-back").addEventListener("click", () => { location.hash = A.open ? `#chat=${A.open}` : ""; });
  $("add-passkey").addEventListener("click", addPasskey);
  for (const b of $("theme").querySelectorAll("button")) b.addEventListener("click", () => { A.setTheme(b.dataset.theme); draw(); });
  $("signout").addEventListener("click", () => A.signOut());
  for (const b of $("where-on").querySelectorAll("button")) b.addEventListener("click", async () => {
    const on = b.dataset.on === "true";
    const r = await whereabouts.turn(on);
    if (!r.ok) { if (r.status !== 403) say("That didn't change. Try again."); return; }
    await readWhere();
    if (on) whereabouts.start(where);
  });
  $("where-clear").addEventListener("click", async () => {
    const r = await whereabouts.clear();
    if (!r.ok && r.status !== 403) say("That didn't clear. Try again.");
    await readWhere();
  });
  $("signout-others").addEventListener("click", async () => {
    const r = await post("/api/signout/others");
    if (r.ok) { await show_(); $("others").textContent = "Every other device was signed out."; }
    else if (r.status !== 403) say("That didn't sign the others out. Try again.");
  });
}
