// Screenshots of the chat app's screens (specs/123-own-chat-app T054),
// run by `make screenshots` in the pinned Playwright image, beside the
// cards' (shoot.mjs):
//
//   node app.mjs <app dir> <theme.css> <card page> <out dir>
//
// The page is served from <app dir> as it is, on an address of its own
// (https://sesh.test, a secure context, as the chat app is behind https),
// and every /api request is answered here with fixed JSON in the shapes
// of contracts/app-api.md: no gateway runs. The one card frame shows
// <card page>, a page the card gallery wrote, on an approvals address of
// its own (https://cards.sesh.test), with one line added that tells the
// page its height, as a card does (contracts/card-messages.md). Any
// other request is refused, so nothing reaches the network.
//
// Each screen becomes `<out>/<screen>-<phone|computer>-<light|dark>.png`,
// a shot of the whole window; any other file under <out> is removed.
// Everything that could vary is fixed, as for the cards: widths, scale,
// scheme, locale, time zone, clock and motion.

import { chromium } from "playwright";
import { readdir, readFile, mkdir, writeFile, rm } from "node:fs/promises";
import { join, resolve, extname, normalize, sep } from "node:path";

// The fixtures' "now", as the cards' (`card::fixtures::NOW`).
const NOW = new Date("2026-01-15T09:00:00Z");
const SIZES = { phone: { width: 390, height: 844 }, computer: { width: 1280, height: 800 } };
const SCHEMES = ["light", "dark"];
const ORIGIN = "https://sesh.test";
const CARDS = "https://cards.sesh.test";
const TOKEN = "Fx3kQp9TzL2mVb7RwN4c";

const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".mjs": "text/javascript; charset=utf-8",
  ".png": "image/png",
  ".svg": "image/svg+xml",
  ".webmanifest": "application/manifest+json",
};

// ---------- what /api answers (contracts/app-api.md) ----------

const ME = {
  user: "sam",
  agents: [
    { id: "ada", name: "Ada" },
    { id: "work", name: "Work" },
  ],
  methods: [
    { id: "m1", kind: "passkey", device: "iPhone", added_at: "2026-01-02T18:20:00Z", used_at: "2026-01-15T08:31:00Z" },
    { id: "m2", kind: "passkey", device: "Mac", added_at: "2026-01-03T09:05:00Z", used_at: "2026-01-14T21:10:00Z" },
    { id: "m3", kind: "password", device: null, added_at: "2026-01-02T18:18:00Z", used_at: null },
  ],
  signins: [
    { current: true, device: "iPhone", used_at: "2026-01-15T08:58:00Z" },
    { current: false, device: "Mac", used_at: "2026-01-14T21:10:00Z" },
  ],
  https_origin: ORIGIN,
};

const CHATS = [
  { id: "c-main", agent: "ada", name: "", main: true, began: "2026-01-02T18:25:00Z", last: "2026-01-15T08:43:00Z" },
  { id: "c-trip", agent: "ada", name: "Weekend in the Lakes", main: false, began: "2026-01-15T07:50:00Z", last: "2026-01-15T08:10:00Z" },
  { id: "c-gift", agent: "ada", name: "Birthday present for Jo", main: false, began: "2026-01-14T19:02:00Z", last: "2026-01-14T19:30:00Z" },
  { id: "c-boiler", agent: "ada", name: "Boiler service quotes", main: false, began: "2026-01-12T10:00:00Z", last: "2026-01-12T10:40:00Z" },
  { id: "c-recipes", agent: "ada", name: "Recipes for the week", main: false, began: "2026-01-04T16:00:00Z", last: "2026-01-04T16:20:00Z" },
];

const CHAT = {
  id: "c-main",
  agent: "ada",
  name: "",
  main: true,
  messages: [
    {
      n: 1,
      who: "agent",
      at: "2026-01-15T07:00:00Z",
      text: "Good morning. Two things today:\n\n- **Bin day** — the green bin goes out tonight.\n- Jo's birthday is on Saturday; you said you'd look for a present this week.",
      cards: [],
      files: [],
    },
    {
      n: 2,
      who: "person",
      at: "2026-01-15T08:41:00Z",
      text: "What's the weather like for the walk tomorrow?",
      cards: [],
      files: [],
    },
    {
      n: 3,
      who: "agent",
      at: "2026-01-15T08:41:00Z",
      text: "Dry and bright until mid-afternoon, then cloud comes in. Set off early and you'll have the best of it.",
      cards: [{ id: "card-weather", address: `${CARDS}/card` }],
      files: [],
    },
  ],
};

function api(method, path) {
  const url = new URL(path, ORIGIN);
  const p = url.pathname;
  if (method === "GET" && p === "/api/me") return ME;
  if (method === "GET" && p === "/api/chats") {
    const agent = url.searchParams.get("agent");
    return CHATS.filter((c) => c.agent === agent);
  }
  if (method === "GET" && p === `/api/chats/${CHAT.id}`) return CHAT;
  if (method === "POST" && p === "/api/first/check") return { user: "sam" };
  return null;
}

// ---------- serving ----------

async function serve(context, { appDir, theme, card, signedIn }) {
  const cardPage = (await readFile(card, "utf8")).replace(
    /<\/body>|$/i,
    (end) =>
      `<script>addEventListener("load",()=>document.fonts.ready.then(()=>parent.postMessage({type:"sesh:height",height:Math.ceil(document.documentElement.getBoundingClientRect().height)},"*")))</script>${end}`,
  );
  await context.route("**/*", async (route) => {
    const req = route.request();
    const url = new URL(req.url());
    if (url.origin === CARDS && url.pathname === "/card") {
      return route.fulfill({ status: 200, contentType: TYPES[".html"], body: cardPage });
    }
    if (url.origin !== ORIGIN) return route.abort("blockedbyclient");
    const p = url.pathname;
    if (p.startsWith("/api/")) {
      if (p === "/api/events") return; // held open, as a quiet stream is: nothing arrives
      if (!signedIn && p !== "/api/first/check") {
        return route.fulfill({ status: 403, contentType: "application/json", body: '{"error":"signin"}' });
      }
      const data = api(req.method(), url.pathname + url.search);
      if (data === null) return route.fulfill({ status: 404, contentType: "application/json", body: '{"error":"none"}' });
      return route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(data) });
    }
    if (p === "/theme.css") return route.fulfill({ status: 200, contentType: TYPES[".css"], body: await readFile(theme) });
    const rel = p === "/" || p === "/first" ? "index.html" : normalize(decodeURIComponent(p.slice(1)));
    const file = resolve(appDir, rel);
    if (!file.startsWith(appDir + sep)) return route.abort("blockedbyclient");
    let body;
    try {
      body = await readFile(file);
    } catch {
      return route.fulfill({ status: 404, body: "" });
    }
    return route.fulfill({ status: 200, contentType: TYPES[extname(file)] || "application/octet-stream", body });
  });
}

// ---------- the screens ----------

const SCREENS = [
  {
    name: "signin",
    signedIn: false,
    path: "/",
    ready: (page) => page.locator("#signin:not([hidden])").waitFor(),
  },
  {
    name: "first",
    signedIn: false,
    path: `/first#${TOKEN}`,
    ready: (page) => page.locator("#first-open:not([hidden]) #first-title", { hasText: "Welcome, sam" }).waitFor(),
  },
  {
    name: "chat",
    signedIn: true,
    path: `/#chat=${CHAT.id}`,
    ready: frames,
  },
  {
    // On a phone the list is a drawer over the chat; on a computer it is
    // beside it, shown here with the agent picker open.
    name: "chats",
    signedIn: true,
    path: `/#chat=${CHAT.id}`,
    ready: async (page, size) => {
      await frames(page);
      if (size === "phone") await page.locator("#open-list").click();
      else await page.locator("#agent").click();
      await page.mouse.move(0, 0);
      await (size === "phone" ? page.locator("body.drawer") : page.locator("#agents:not([hidden])")).waitFor();
      await page.locator("#search").blur();
      await page.evaluate(() => document.activeElement?.blur());
    },
  },
  {
    name: "account",
    signedIn: true,
    path: "/#account",
    ready: (page) => page.locator("#signins .rowi").nth(1).waitFor(),
  },
];

// The chat with its reply's card frame, at the height its card gave.
async function frames(page) {
  await page.locator("#col .msg iframe.frame").first().waitFor();
  await page.waitForFunction(() => {
    const fs = [...document.querySelectorAll("iframe.frame")];
    return fs.length > 0 && fs.every((f) => f.style.height);
  });
  const feed = page.locator("#feed");
  await feed.evaluate((f) => { f.scrollTop = f.scrollHeight; });
}

async function main() {
  const [appArg, themeArg, cardArg, outArg] = process.argv.slice(2);
  if (!appArg || !themeArg || !cardArg || !outArg) {
    console.error("usage: node app.mjs <app dir> <theme.css> <card page> <out dir>");
    process.exit(2);
  }
  const appDir = resolve(appArg);
  const out = resolve(outArg);
  const wanted = new Set();
  await mkdir(out, { recursive: true });

  const browser = await chromium.launch();
  try {
    for (const [size, viewport] of Object.entries(SIZES)) {
      for (const scheme of SCHEMES) {
        for (const screen of SCREENS) {
          const context = await browser.newContext({
            viewport,
            deviceScaleFactor: 2,
            colorScheme: scheme,
            locale: "en-GB",
            timezoneId: "UTC",
            reducedMotion: "reduce",
            offline: true,
            serviceWorkers: "block",
          });
          await context.clock.setFixedTime(NOW);
          await serve(context, { appDir, theme: resolve(themeArg), card: resolve(cardArg), signedIn: screen.signedIn });
          const page = await context.newPage();
          await page.goto(ORIGIN + screen.path, { waitUntil: "load" });
          await screen.ready(page, size);
          await page.evaluate(() => document.fonts.ready);
          for (const f of page.frames()) await f.evaluate(() => document.fonts.ready).catch(() => {});
          const target = join(out, `${screen.name}-${size}-${scheme}.png`);
          wanted.add(target);
          const png = await page.screenshot({ animations: "disabled", caret: "hide", scale: "device" });
          await writeFile(target, png);
          await context.close();
        }
      }
    }
  } finally {
    await browser.close();
  }

  // The folder holds exactly these files.
  let removed = 0;
  for (const e of await readdir(out, { withFileTypes: true })) {
    const f = join(out, e.name);
    if (!wanted.has(f)) {
      await rm(f, { recursive: true });
      removed++;
    }
  }
  console.log(`app: ${wanted.size} screenshots of ${SCREENS.length} screens, ${removed} old files removed`);
}

await main();
