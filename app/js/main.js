// main.js: boots the page and moves between its screens (specs/123-own-chat-app).
//
// Screens: sign-in, first sign-in (/first#<token>), the https notice, the
// chat (#chat=<id>) and Account (#account). The page keeps nothing but the
// theme choice in localStorage; everything else is asked of /api.

import { bus, call, get, post } from "./api.js";
import { Frames } from "./frames.js";
import { readEvents, toPersonEvent } from "./stream.js";
import { mountSignin, resetSignin, startFirst } from "./signin.js";
import * as chat from "./chat.js";
import * as list from "./list.js";
import * as account from "./account.js";
import * as whereabouts from "./whereabouts.js";

const SCREENS = ["signin", "first", "https", "app", "account"];
const THEME = "sesh-theme";
const dark = matchMedia("(prefers-color-scheme: dark)");

const app = {
  me: null,
  agent: null,
  chats: [],
  open: null,
  unread: new Set(),
  signedIn: false,
  frames: new Frames({
    doc: document,
    win: window,
    answer: (code) => post("/api/answers", { code }),
    onAnswer: (frame, r) => chat.answered(frame, r),
    onResize: () => chat.resized(),
  }),

  show(name) {
    for (const s of SCREENS) document.getElementById(s).hidden = s !== name;
    document.body.dataset.s = name;
    if (name !== "app") document.body.classList.remove("drawer");
  },

  agentName(id = app.agent) {
    const a = (app.me?.agents || []).find((x) => x.id === id);
    return a?.name || id || "";
  },

  theme() {
    try {
      const v = localStorage.getItem(THEME);
      return v === "light" || v === "dark" ? v : "system";
    } catch {
      return "system";
    }
  },

  setTheme(v) {
    try {
      if (v === "light" || v === "dark") localStorage.setItem(THEME, v);
      else localStorage.removeItem(THEME);
    } catch {
      /* a browser that keeps nothing still follows the device */
    }
    applyTheme();
  },

  openChat: (id) => chat.enter(id),
  refreshList: () => list.refresh(),
  drawList: () => list.draw(),

  async signOut() {
    await post("/api/signout");
    signedOut();
  },
};

function applyTheme() {
  const v = app.theme();
  const root = document.documentElement;
  if (v === "system") delete root.dataset.theme;
  else root.dataset.theme = v;
  app.frames.scheme(v === "dark" || (v === "system" && dark.matches) ? "dark" : "light");
}

function signedOut() {
  app.signedIn = false;
  app.me = null;
  app.chats = [];
  app.open = null;
  app.unread.clear();
  events?.abort();
  whereabouts.stop();
  chat.reset();
  resetSignin();
  if (location.hash) history.replaceState(null, "", location.pathname === "/first" ? "/" : location.pathname);
  app.show("signin");
}

async function enter() {
  const r = await get("/api/me");
  if (!r.ok) {
    if (r.status !== 403) app.show("signin");
    return;
  }
  app.me = r.data;
  app.signedIn = true;
  await route();
  listen();
  // Where they are, unless they turned it off (specs/124 §4).
  const w = await get("/api/whereabouts");
  if (w.ok) whereabouts.start(w.data);
}

async function route() {
  if (!app.signedIn) return;
  if (location.hash === "#account") {
    app.show("account");
    account.show(app);
    return;
  }
  app.show("app");
  const m = /^#chat=([A-Za-z0-9_-]{1,64})$/.exec(location.hash);
  await chat.enter(m ? m[1] : app.open);
}

// The person's own events (§6): a message, a chat's change, a card's change.
let events = null;
async function listen() {
  if (events) return;
  let delay = 1000;
  let again = false;
  while (app.signedIn) {
    events = new AbortController();
    let r;
    try {
      r = await call("GET", "/api/events", undefined, { raw: true, signal: events.signal });
    } catch {
      break;
    }
    if (r.ok) {
      if (again) refresh();
      again = true;
      delay = 1000;
      try {
        await readEvents(r.res.body, onEvent, toPersonEvent);
      } catch {
        /* dropped: connect again */
      }
    } else if (r.status === 403) {
      break;
    }
    if (!app.signedIn) break;
    again = true;
    await new Promise((res) => setTimeout(res, delay));
    delay = Math.min(delay * 2, 30000);
  }
  events = null;
}

function refresh() {
  if (!app.signedIn) return;
  list.refresh();
  chat.reload();
}

function onEvent(e) {
  if (e.type === "message") {
    if (e.chat === app.open && document.body.dataset.s === "app") chat.pull(e);
    else {
      app.unread.add(e.chat);
      list.refresh();
    }
  } else if (e.type === "chat") {
    list.refresh();
    if (e.id === app.open) {
      if (e.change === "deleted") chat.enter(null);
      else chat.retitle();
    }
  } else if (e.type === "card") {
    app.frames.reload(e.id);
  }
}

function boot() {
  applyTheme();
  dark.addEventListener("change", applyTheme);
  bus.addEventListener("signin", () => { if (app.signedIn || document.body.dataset.s !== "signin") signedOut(); });
  bus.addEventListener("https", () => { app.signedIn = false; events?.abort(); app.show("https"); });
  addEventListener("message", (e) => { app.frames.handle(e); });
  addEventListener("hashchange", () => {
    if (location.pathname === "/first" && location.hash.length > 1) location.reload(); // a second link in this tab
    else route();
  });
  addEventListener("online", () => { if (app.signedIn) refresh(); });
  mountSignin(() => enter());
  list.mount(app);
  chat.mount(app);
  account.mount(app);
  if (location.pathname === "/first") startFirst(() => enter(), app.show);
  else enter();
}

boot();
