// chat.js: a chat's messages, the composer, a reply as it streams, files
// (specs/123-own-chat-app, user stories 1, 5, 6, 7, 8).
//
// The page sends only the new message and its files; the gateway keeps the
// chat. Every word a person or an agent wrote is drawn as text (an agent's
// through markdown.js, which builds nodes, never markup).

import { del, fileBlob, get, patch, post, seg, stream, upload } from "./api.js";
import { draw, el } from "./markdown.js";
import { start, step } from "./stream.js";
import { attachSwipe, clock, dayKey, dayName } from "./times.js";

/** The most a file may be, unless the server says otherwise. */
export const FILE_LIMIT = 25 * 1024 * 1024;

let A = null;
const $ = (id) => document.getElementById(id);
const doc = () => document;

const S = {
  chat: null, // {id, agent, name, main}
  lastN: 0,
  lastKey: "",
  seq: 0,
  reply: null, // stream.js state
  replyChat: null,
  live: null, // the live reply's nodes
  ctrl: null,
  tick: 0,
  frame: 0,
  stale: false,
  pending: [], // attachments: {file, chip, state, data}
  stick: true, // the chat was at its end when last scrolled
  drafts: new Map(), // what was typed in each chat, kept in memory only
  waiting: 0, // the highest message number told of while a reply ran
};

// ---------- small parts ----------

export function icon(name, cls = "i") {
  const NS = "http://www.w3.org/2000/svg";
  const s = document.createElementNS(NS, "svg");
  s.setAttribute("class", cls);
  s.setAttribute("aria-hidden", "true");
  const u = document.createElementNS(NS, "use");
  u.setAttribute("href", `#i-${name}`);
  s.appendChild(u);
  return s;
}

export function size(n) {
  if (!Number.isFinite(n) || n < 0) return "";
  if (n < 1000) return `${n} B`;
  if (n < 1000 * 1000) return `${Math.round(n / 1000)} KB`;
  return `${(n / 1000 / 1000).toFixed(n < 10e6 ? 1 : 0)} MB`;
}

const isPerson = (m) => /^(person|you)$/i.test(String(m.who || ""));
const agentName = () => A.agentName(S.chat?.agent);

function note(words, bad = false) {
  const n = $("compose-note");
  n.textContent = words || "";
  n.hidden = !words;
  n.classList.toggle("bad", bad);
}

/** Keeps the chat at its end while a frame grows, if it was there. */
export function resized() {
  if (S.stick) down();
}

function nearBottom() {
  const f = $("feed");
  return f.scrollHeight - f.scrollTop - f.clientHeight < 120;
}

function down() {
  const f = $("feed");
  f.scrollTop = f.scrollHeight;
}

async function openFile(f) {
  const view = /^(image\/|application\/pdf$)/.test(f.type || "");
  const w = view ? window.open("about:blank", "_blank") : null;
  const blob = await fileBlob(f.id);
  if (!blob) {
    w?.close();
    note("That file can't be opened.", true);
    return;
  }
  const url = URL.createObjectURL(blob);
  if (w) w.location.href = url;
  else {
    const a = el(doc(), "a", { href: url, download: f.name || "file" });
    document.body.appendChild(a);
    a.click();
    a.remove();
  }
  setTimeout(() => URL.revokeObjectURL(url), 60000);
}

function fileChip(f) {
  return el(doc(), "button", { class: "chip", type: "button", title: `Open ${f.name}`, on: { click: () => openFile(f) } },
    icon("doc"), el(doc(), "span", { text: f.name }), el(doc(), "small", { text: size(f.size) }));
}

function files(list) {
  const fs = Array.isArray(list) ? list.filter((f) => f && typeof f.id === "string") : [];
  return fs.length ? el(doc(), "div", { class: "files" }, fs.map(fileChip)) : null;
}

function frames(cards) {
  return (Array.isArray(cards) ? cards : []).map((c) => A.frames.make(c)).filter(Boolean);
}

const ts = (at) => el(doc(), "time", { class: "ts", datetime: at, text: clock(at) });

function youNode(m) {
  return el(doc(), "div", { class: "you", "data-n": m.n }, ts(m.at),
    el(doc(), "div", { class: "bubble" }, el(doc(), "span", { text: m.text || "" }), files(m.files)));
}

function agentNode(m) {
  const from = m.from ?? m.called;
  const words = el(doc(), "div", { class: "words" });
  words.appendChild(draw(m.text || "", doc()));
  return el(doc(), "div", { class: "msg", "data-n": m.n }, ts(m.at),
    typeof from === "string" && from
      ? el(doc(), "div", { class: "from" }, icon("clock"), el(doc(), "b", { text: A.agentName(m.agent || S.chat?.agent) }), ` · from ${from}`)
      : null,
    m.text ? words : null, frames(m.cards), files(m.files));
}

function dayLine(at) {
  const k = dayKey(at);
  if (!k || k === S.lastKey) return null;
  S.lastKey = k;
  return el(doc(), "div", { class: "day", text: `${dayName(at, new Date())} ${clock(at)}` });
}

function add(node, at) {
  const col = $("col");
  col.querySelector(".empty-chat")?.remove();
  const before = S.live && S.live.node.parentNode === col ? S.live.node : null;
  const d = dayLine(at);
  if (d) col.insertBefore(d, before);
  col.insertBefore(node, before);
}

function addMessage(m) {
  add(isPerson(m) ? youNode(m) : agentNode(m), m.at);
  if (Number.isFinite(m.n)) S.lastN = Math.max(S.lastN, m.n);
}

function emptyChat(title, words) {
  return el(doc(), "div", { class: "empty-chat" }, el(doc(), "b", { text: title }), words);
}

// ---------- a chat ----------

function header() {
  const name = S.chat ? S.chat.name || (S.chat.main ? "Main chat" : "New chat") : "sesh";
  $("chat-name").textContent = name;
  $("chat-agent").textContent = S.chat ? agentName() : "";
  $("chat-agent").hidden = !S.chat;
  $("title").disabled = !S.chat;
  $("delete").hidden = !!S.chat?.main;
  document.title = S.chat ? `${name} · sesh` : "sesh";
  $("text").placeholder = S.chat ? `Message ${agentName()}` : "Message";
  $("hint").textContent = S.chat ? `${agentName()} can make mistakes. Anything that sends, pays or deletes waits for your yes on a card.` : "";
  $("compose").hidden = !S.chat;
}

function render(c) {
  const col = $("col");
  col.replaceChildren();
  S.lastKey = "";
  S.lastN = 0;
  const msgs = Array.isArray(c.messages) ? c.messages : [];
  if (!msgs.length) col.appendChild(emptyChat(S.chat.main ? `Your main chat with ${agentName()}` : "A new chat", `Nothing here yet. Write to ${agentName()} below.`));
  for (const m of msgs) addMessage(m);
  if (S.reply && S.replyChat === c.id && S.live) col.appendChild(S.live.node);
  A.frames.prune();
}

/** Opens a chat by id: false when it can't be read. */
async function load(id) {
  const seq = ++S.seq;
  const r = await get(`/api/chats/${seg(id)}`);
  if (seq !== S.seq) return true;
  if (!r.ok || !r.data || typeof r.data.id !== "string") return false;
  const c = r.data;
  const same = S.chat?.id === c.id;
  const keep = same && !nearBottom() ? $("feed").scrollTop : null;
  if (!same) {
    if (S.chat) S.drafts.set(S.chat.id, $("text").value);
    $("text").value = S.drafts.get(c.id) || "";
    S.drafts.delete(c.id);
    note("");
  }
  S.chat = { id: c.id, agent: c.agent, name: c.name, main: !!c.main };
  A.open = c.id;
  A.agent = c.agent;
  A.unread.delete(c.id);
  if (location.hash !== `#chat=${c.id}`) history.replaceState(null, "", `#chat=${c.id}`);
  header();
  render(c);
  grow();
  A.drawList();
  if (keep === null) down();
  else $("feed").scrollTop = keep;
  return true;
}

function noAgent() {
  S.chat = null;
  A.open = null;
  header();
  $("col").replaceChildren(emptyChat("No agent yet", "Ask whoever runs sesh to add an agent for you."));
  A.drawList();
}

/** Opens a chat, or the current agent's main chat. */
export async function enter(id) {
  const agents = A.me?.agents || [];
  if (!agents.length) return noAgent();
  if (id && (await load(id))) { A.refreshList(); return; }
  if (!agents.some((a) => a.id === A.agent)) A.agent = agents[0].id;
  const r = await get(`/api/chats?agent=${encodeURIComponent(A.agent)}`);
  const chats = r.ok && Array.isArray(r.data) ? r.data : [];
  const main = chats.find((c) => c.main && c.agent === A.agent) || chats.find((c) => c.agent === A.agent);
  A.refreshList();
  if (main && (await load(main.id))) return;
  S.chat = null;
  A.open = null;
  header();
  $("compose").hidden = true;
  $("col").replaceChildren(emptyChat("No chats yet", el(doc(), "span", { text: "Start one with the new chat button." })));
}

/** Reads the open chat again (after a reconnect, a rename, another device). */
export async function reload() {
  if (!S.chat) return;
  if (S.reply && S.replyChat === S.chat.id) { S.stale = true; return; }
  const r = await get(`/api/chats/${seg(S.chat.id)}`);
  if (r.status === 0) return; // still away: the next reconnect reads it again
  if (!(await load(S.chat.id))) return enter(null);
  if (S.dropped) { S.dropped = false; note(""); }
}

/** The open chat's name changed (here or on another device). */
export async function retitle() {
  if (!S.chat) return;
  const id = S.chat.id;
  const r = await get(`/api/chats/${seg(id)}`);
  if (r.ok && S.chat?.id === id) { S.chat.name = r.data.name; header(); }
}

/** A message was added to the open chat: shows what's new, keeps what's typed. */
export async function pull(e) {
  if (!S.chat) return;
  const n = Number.isFinite(e?.n) ? e.n : Infinity;
  if (S.reply && S.replyChat === S.chat.id) { S.waiting = Math.max(S.waiting, n); return; }
  if (n <= S.lastN) return;
  const id = S.chat.id;
  const r = await get(`/api/chats/${seg(id)}`);
  if (!r.ok || S.chat?.id !== id || (S.reply && S.replyChat === id)) return;
  const stay = nearBottom();
  const fresh = (r.data.messages || []).filter((m) => Number.isFinite(m.n) && m.n > S.lastN);
  for (const m of fresh) addMessage(m);
  if (stay) down();
}

/** A card's answer was posted: says so only when it didn't count. */
export function answered(frame, r) {
  if (!r || r.ok || r.status === 403) return;
  const words = r.status === 410 ? "That answer has ended. The card shows where it stands." : r.status === 0 ? "sesh can't be reached. The answer wasn't sent." : "That answer didn't count. Try again.";
  frame.parentNode?.querySelector?.(".gone")?.remove();
  frame.after(el(doc(), "p", { class: "gone", text: words }));
}

export function reset() {
  S.seq++;
  S.ctrl?.abort();
  finish();
  S.chat = null;
  S.pending = [];
  S.drafts.clear();
  $("att").replaceChildren();
  $("att").hidden = true;
  $("text").value = "";
  $("col").replaceChildren();
  note("");
}

// ---------- a reply ----------

function liveNode() {
  const think = el(doc(), "details", { class: "think", hidden: true },
    el(doc(), "summary", {}, el(doc(), "span", { class: "mini" }, el(doc(), "i"), el(doc(), "i"), el(doc(), "i")),
      el(doc(), "b", { class: "tl", text: "Thinking" }), el(doc(), "span", { class: "tt", text: "" }), icon("down", "i chev")),
    el(doc(), "div", { class: "stream" }));
  think.addEventListener("toggle", () => { if (think.open) think.lastChild.scrollTop = think.lastChild.scrollHeight; });
  const typing = el(doc(), "div", { class: "typing-b", role: "status", "aria-label": `${agentName()} is typing` },
    el(doc(), "span", { class: "dots" }, el(doc(), "i"), el(doc(), "i"), el(doc(), "i")));
  const at = new Date().toISOString();
  const words = el(doc(), "div", { class: "words", "aria-live": "polite" });
  const cards = el(doc(), "div", { class: "cards" });
  const fs = el(doc(), "div", { class: "files" });
  const node = el(doc(), "div", { class: "msg live" }, ts(at), typing, think, words, cards, fs);
  return { node, typing, think, words, cards, files: fs, shown: new Set(), filesShown: new Set() };
}

function caret(words) {
  let t = words.lastElementChild;
  if (t && (t.tagName === "UL" || t.tagName === "OL")) t = t.lastElementChild;
  if (t && t.tagName === "PRE") t = t.firstElementChild;
  (t || words).appendChild(el(doc(), "span", { class: "caret" }));
}

function secs(from) {
  return Math.max(1, Math.round((Date.now() - from) / 1000));
}

function drawLive() {
  const s = S.reply;
  const L = S.live;
  if (!s || !L) return;
  const stay = nearBottom();
  L.typing.hidden = s.phase !== "typing";
  if (s.thinkFrom !== null) {
    L.think.hidden = false;
    const done = s.thinkFor !== null;
    L.think.classList.toggle("done", done);
    L.think.querySelector(".tl").textContent = done ? `Thought for ${s.thinkFor}s` : "Thinking";
    L.think.querySelector(".tt").textContent = done ? "" : `${secs(s.thinkFrom)}s`;
    const box = L.think.lastChild;
    const follow = box.scrollHeight - box.scrollTop - box.clientHeight < 40;
    box.replaceChildren(...s.thinking.split(/\n{2,}/).filter((p) => p.trim()).map((p) => el(doc(), "p", { text: p })));
    if (!done && s.phase !== "ended") caret(box);
    if (follow) box.scrollTop = box.scrollHeight;
  }
  L.words.replaceChildren(draw(s.text, doc()));
  L.words.hidden = !s.text;
  if (s.text && s.phase === "answering") caret(L.words);
  for (const c of s.cards) {
    if (L.shown.has(c.id)) continue;
    L.shown.add(c.id);
    const f = A.frames.make(c);
    if (f) L.cards.appendChild(f);
  }
  for (const f of s.files) {
    if (L.filesShown.has(f.id)) continue;
    L.filesShown.add(f.id);
    L.files.appendChild(fileChip(f));
  }
  if (s.phase === "ended" && s.how !== "done") {
    if (!L.node.querySelector(".ended")) L.node.appendChild(el(doc(), "p", { class: "ended", text: s.how === "stopped" ? "Stopped." : "The reply didn't finish." }));
  }
  if (stay) down();
}

function schedule() {
  if (S.frame) return;
  S.frame = requestAnimationFrame(() => { S.frame = 0; drawLive(); });
}

function running(on) {
  $("send").hidden = on;
  $("stop").hidden = !on;
}

function finish() {
  clearInterval(S.tick);
  if (S.frame) cancelAnimationFrame(S.frame);
  S.frame = 0;
  S.tick = 0;
  if (S.reply && S.live) drawLive();
  S.live?.node.classList.remove("live");
  S.reply = null;
  S.replyChat = null;
  S.live = null;
  S.ctrl = null;
  running(false);
  syncSend();
  const waiting = S.waiting;
  S.waiting = 0;
  if (S.stale) { S.stale = false; reload(); }
  else if (waiting > S.lastN) pull();
}

async function send() {
  if (!S.chat) return;
  if (S.reply) {
    note(`${agentName()} is still answering. Send once the reply ends, or stop it.`);
    return;
  }
  if (S.pending.some((p) => p.state === "up")) { note("Wait for your files to finish sending."); return; }
  const ta = $("text");
  const text = ta.value.trim();
  const ready = S.pending.filter((p) => p.state === "ok");
  if (!text && !ready.length) return;
  note("");
  const chatId = S.chat.id;
  const at = new Date().toISOString();
  const you = youNode({ who: "person", text, at, files: ready.map((p) => p.data) });
  you.classList.add("sending");
  add(you, at);
  const kept = { text: ta.value, pending: S.pending };
  ta.value = "";
  grow();
  S.pending = [];
  $("att").replaceChildren();
  $("att").hidden = true;

  S.reply = start(Date.now());
  S.replyChat = chatId;
  S.live = liveNode();
  $("col").appendChild(S.live.node);
  running(true);
  down();
  S.tick = setInterval(() => { if (S.reply?.phase === "thinking") schedule(); }, 1000);
  const ctrl = (S.ctrl = new AbortController());
  let r;
  try {
    r = await stream("POST", `/api/chats/${seg(chatId)}/messages`, { text, files: ready.map((p) => p.data.id) },
      (e) => { if (S.ctrl === ctrl) { you.classList.remove("sending"); S.reply = step(S.reply, e, Date.now()); if (Number.isFinite(e.n)) S.lastN = Math.max(S.lastN, e.n); schedule(); } },
      { signal: ctrl.signal });
  } catch {
    return; // signed out or the page moved on
  }
  if (S.ctrl !== ctrl) return;
  if (!r.ok) {
    you.remove();
    S.live?.node.remove();
    S.live = null;
    if (!$("text").value) { $("text").value = kept.text; grow(); S.pending = kept.pending; for (const p of S.pending) $("att").appendChild(p.chip); $("att").hidden = !S.pending.length; }
    if (r.status === 409) note(`${agentName()} is still answering. Send once the reply ends, or stop it.`);
    else if (r.status === 404) { note("This chat is gone."); enter(null); }
    else if (r.status === 0) note("sesh can't be reached. Your message wasn't sent.", true);
    else if (r.status !== 403) note("That didn't send. Try again.", true);
    finish();
    return;
  }
  you.classList.remove("sending");
  if (r.dropped || S.reply.phase !== "ended") {
    S.stale = true;
    S.dropped = true;
    note("The connection dropped. The whole reply shows once sesh is back.");
  }
  finish();
}

async function stop() {
  if (!S.reply) return;
  const r = await post(`/api/chats/${seg(S.replyChat)}/stop`);
  if (!r.ok && r.status !== 403 && r.status !== 404) note("That didn't stop the reply. Try again.", true);
}

// ---------- the composer and its files ----------

function grow() {
  const ta = $("text");
  ta.style.setProperty("height", "auto");
  ta.style.setProperty("height", `${Math.min(ta.scrollHeight, Math.round(innerHeight * 0.4))}px`);
  syncSend();
}

function syncSend() {
  $("send").disabled = S.pending.some((p) => p.state === "up");
}

function chip(p) {
  const x = el(doc(), "button", { class: "x", type: "button", title: `Remove ${p.file.name}`, "aria-label": `Remove ${p.file.name}`,
    on: { click: () => { S.pending = S.pending.filter((q) => q !== p); p.chip.remove(); $("att").hidden = !S.pending.length; syncSend(); } } }, icon("x"));
  p.label = el(doc(), "small", { text: "Sending…" });
  return el(doc(), "div", { class: "chip" }, icon("doc"), el(doc(), "span", { text: p.file.name }), p.label, x);
}

async function attach(file) {
  if (file.size > FILE_LIMIT) {
    note(`${file.name} is over 25 MB, the most sesh takes.`, true);
    return;
  }
  const p = { file, state: "up", data: null };
  p.chip = chip(p);
  S.pending.push(p);
  $("att").appendChild(p.chip);
  $("att").hidden = false;
  syncSend();
  const r = await upload(file);
  if (!S.pending.includes(p)) return;
  if (r.ok && typeof r.data?.id === "string") {
    p.state = "ok";
    p.data = { id: r.data.id, name: r.data.name || file.name, type: r.data.type || file.type, size: Number.isFinite(r.data.size) ? r.data.size : file.size };
    p.label.textContent = size(p.data.size);
  } else {
    S.pending = S.pending.filter((q) => q !== p);
    p.chip.remove();
    $("att").hidden = !S.pending.length;
    if (r.status === 413) note(`${file.name} is larger than sesh takes.`, true);
    else if (r.status === 415) note(`sesh doesn't take this kind of file: ${file.name}.`, true);
    else if (r.status !== 403) note(`${file.name} didn't send. Try again.`, true);
  }
  syncSend();
}

// ---------- rename and delete ----------

export async function rename(name) {
  if (!S.chat) return { ok: false };
  const r = await patch(`/api/chats/${seg(S.chat.id)}`, { name });
  if (r.ok) { S.chat.name = name; header(); A.refreshList(); }
  return r;
}

export async function remove() {
  if (!S.chat) return { ok: false };
  const id = S.chat.id;
  const r = await del(`/api/chats/${seg(id)}`);
  if (r.ok) { A.unread.delete(id); await enter(null); }
  return r;
}

export const current = () => S.chat;

export function mount(app) {
  A = app;
  attachSwipe($("feed"), $("col"));
  $("feed").addEventListener("scroll", () => { S.stick = nearBottom(); }, { passive: true });
  const ta = $("text");
  ta.addEventListener("input", grow);
  ta.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing && !matchMedia("(pointer: coarse)").matches) {
      e.preventDefault();
      send();
    }
  });
  $("composer").addEventListener("submit", (e) => { e.preventDefault(); send(); });
  $("stop").addEventListener("click", stop);
  $("attach").addEventListener("click", () => $("file").click());
  $("file").addEventListener("change", () => {
    for (const f of $("file").files) attach(f);
    $("file").value = "";
  });
  syncSend();
}
