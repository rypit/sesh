// list.js: the chat list (specs/123-own-chat-app, user story 4): the agent
// picker, the main chat pinned first, the rest by day, search, rename and
// delete; a drawer on a phone, beside the chat on a computer.

import { get, post } from "./api.js";
import { el } from "./markdown.js";
import { group } from "./times.js";
import * as chat from "./chat.js";

let A = null;
let q = "";
let wait = 0;
let seq = 0;
const $ = (id) => document.getElementById(id);
const d = () => document;
const phone = matchMedia("(max-width: 767px)");

const initial = (s) => ([...String(s || "?").trim()][0] || "?").toUpperCase();

export function drawer(open) {
  document.body.classList.toggle("drawer", open);
  if (open) $("search").blur();
}

function menus(except) {
  for (const [m, b] of [["agents", "agent"], ["chat-menu", "title"]]) {
    if (m === except) continue;
    $(m).hidden = true;
    $(b).setAttribute("aria-expanded", "false");
  }
}

function toggle(m, b) {
  const open = $(m).hidden;
  menus(m);
  $(m).hidden = !open;
  $(b).setAttribute("aria-expanded", String(open));
  if (open) $(m).querySelector("button")?.focus();
}

/** Reads the list for the current agent (and the search, if any). */
export async function refresh() {
  if (!A?.signedIn || !A.agent) return draw();
  const mine = ++seq;
  const r = await get(`/api/chats?agent=${encodeURIComponent(A.agent)}${q ? `&q=${encodeURIComponent(q)}` : ""}`);
  if (mine !== seq) return;
  if (r.ok && Array.isArray(r.data)) A.chats = r.data.filter((c) => c && typeof c.id === "string");
  draw();
}

function row(c) {
  return el(d(), "button", { class: `c${c.id === A.open ? " on" : ""}`, type: "button", "aria-current": c.id === A.open ? "page" : null,
    on: { click: () => { if (phone.matches) drawer(false); A.openChat(c.id); } } },
  c.main ? chat.icon("pin", "i pin") : null,
  el(d(), "span", { text: c.name || (c.main ? "Main chat" : "New chat") }),
  A.unread.has(c.id) ? el(d(), "i", { class: "dot", title: "New result" }) : null);
}

/** Draws the list, the agent and the person from what the page holds. */
export function draw() {
  if (!A) return;
  const agents = A.me?.agents || [];
  $("agent-name").textContent = agents.length ? A.agentName() : "No agent";
  $("agent-av").textContent = initial(A.agentName());
  $("me-name").textContent = A.me?.user || "";
  $("me-av").textContent = initial(A.me?.user);
  $("new-chat").disabled = $("new-chat-2").disabled = !agents.length;
  const list = $("list");
  const out = [];
  const chats = agents.length ? A.chats.filter((c) => !A.agent || !c.agent || c.agent === A.agent) : [];
  if (!agents.length) out.push(el(d(), "p", { class: "empty", text: "Ask whoever runs sesh to add an agent for you." }));
  else if (!chats.length) out.push(el(d(), "p", { class: "empty", text: q ? `No chats match “${q}”.` : "No chats yet." }));
  const pinned = chats.filter((c) => c.main);
  const rest = chats.filter((c) => !c.main);
  for (const c of pinned) out.push(row(c));
  let last = null;
  const now = new Date();
  for (const c of rest) {
    const g = group(c.last || c.began, now) || "Earlier";
    if (g !== last) out.push(el(d(), "h3", { text: g }));
    last = g;
    out.push(row(c));
  }
  list.replaceChildren(...out);
  const m = $("agents");
  m.replaceChildren(...agents.map((a) => el(d(), "button", { type: "button", class: a.id === A.agent ? "on" : null,
    on: { click: () => { menus(); A.agent = a.id; A.chats = []; q = ""; $("search").value = ""; if (phone.matches) drawer(false); A.openChat(null); } } },
  el(d(), "span", { class: "av", text: initial(a.name || a.id) }), el(d(), "span", { text: a.name || a.id }))));
}

async function newChat() {
  if (!A.agent) return;
  const r = await post("/api/chats", { agent: A.agent });
  if (!r.ok || typeof r.data?.id !== "string") return;
  q = "";
  $("search").value = "";
  if (phone.matches) drawer(false);
  await A.openChat(r.data.id);
  refresh();
  $("text").focus();
}

// ---------- questions in the page ----------

export function ask({ title, words, input, yes, danger, no = "Cancel" }) {
  const dlg = $("dialog");
  return new Promise((done) => {
    const field = input ? el(d(), "input", { class: "t", maxlength: input.max, "aria-label": title, autocomplete: "off" }) : null;
    if (field) field.value = input.value || "";
    const err = el(d(), "p", { class: "err", role: "alert", hidden: true });
    const ok = el(d(), "button", { class: `btn${danger ? " danger" : ""}`, type: "submit", text: yes });
    const cancel = el(d(), "button", { class: "btn alt", type: "button", text: no, on: { click: () => dlg.close("") } });
    const form = el(d(), "form", { method: "dialog" }, el(d(), "h3", { text: title }), words ? el(d(), "p", { text: words }) : null,
      field ? el(d(), "label", { class: "f" }, field) : null, err, el(d(), "div", { class: "acts" }, cancel, ok));
    form.addEventListener("submit", (e) => {
      e.preventDefault();
      dlg.close(field ? field.value : "yes");
    });
    dlg.replaceChildren(form);
    dlg.addEventListener("close", () => done(dlg.returnValue || null), { once: true });
    dlg.returnValue = "";
    dlg.showModal();
    (field || ok).focus();
    if (field) field.select();
  });
}

async function renameChat() {
  menus();
  const c = chat.current();
  if (!c) return;
  const name = await ask({ title: "Rename chat", input: { value: c.name || "", max: 60 }, yes: "Save" });
  const v = (name || "").trim().slice(0, 60);
  if (!v || v === c.name) return;
  await chat.rename(v);
}

async function deleteChat() {
  menus();
  const c = chat.current();
  if (!c || c.main) return;
  const yes = await ask({ title: `Delete “${c.name || "this chat"}”?`, words: "Its messages leave your folder. This can't be undone.", yes: "Delete", danger: true, no: "Keep" });
  if (!yes) return;
  const r = await chat.remove();
  if (r.status === 409) await ask({ title: "The main chat stays", words: "Your main chat with an agent can't be deleted.", yes: "OK", no: "Close" });
  refresh();
}

export function mount(app) {
  A = app;
  $("search").addEventListener("input", () => {
    clearTimeout(wait);
    wait = setTimeout(() => { q = $("search").value.trim(); refresh(); }, 250);
  });
  $("new-chat").addEventListener("click", newChat);
  $("new-chat-2").addEventListener("click", newChat);
  $("agent").addEventListener("click", (e) => { e.stopPropagation(); toggle("agents", "agent"); });
  $("title").addEventListener("click", (e) => { e.stopPropagation(); toggle("chat-menu", "title"); });
  $("rename").addEventListener("click", renameChat);
  $("delete").addEventListener("click", deleteChat);
  $("open-list").addEventListener("click", () => drawer(true));
  $("scrim").addEventListener("click", () => drawer(false));
  $("to-account").addEventListener("click", () => { location.hash = "#account"; });
  document.addEventListener("click", (e) => { if (!e.target.closest?.(".menu")) menus(); });
  document.addEventListener("keydown", (e) => { if (e.key === "Escape") { menus(); drawer(false); } });
}
