// stream.js: a reply's server-sent events (specs/123-own-chat-app,
// contracts/app-api.md §5 and §6, research R6).
//
// `Events` reads the event stream from bytes as they arrive, split
// anywhere (inside a line, a CRLF or a UTF-8 sequence); `readEvents`
// feeds it from a fetch body; `toEvent` keeps only the events the
// contract names, with the shapes it names; `start` and `step` follow a
// reply from the typing bubble to its end, as pure state the chat draws.

import { safeHref } from "./markdown.js";

/** Reads text/event-stream from bytes: push(chunk) gives whole events. */
export class Events {
  constructor() {
    this.decoder = new TextDecoder("utf-8");
    this.line = "";
    this.cr = false;
    this.type = "";
    this.data = [];
  }

  push(bytes) {
    return this.text(this.decoder.decode(bytes, { stream: true }));
  }

  end() {
    return this.text(this.decoder.decode());
  }

  text(s) {
    const out = [];
    for (let i = 0; i < s.length; i++) {
      const c = s[i];
      if (this.cr && c === "\n") { this.cr = false; continue; }
      this.cr = false;
      if (c === "\r" || c === "\n") {
        this.cr = c === "\r";
        const e = this.field(this.line);
        this.line = "";
        if (e) out.push(e);
      } else {
        this.line += c;
      }
    }
    return out;
  }

  field(line) {
    if (line === "") {
      const e = this.data.length ? { event: this.type || "message", data: this.data.join("\n") } : null;
      this.type = "";
      this.data = [];
      return e;
    }
    if (line[0] === ":") return null;
    const at = line.indexOf(":");
    const name = at === -1 ? line : line.slice(0, at);
    let value = at === -1 ? "" : line.slice(at + 1);
    if (value[0] === " ") value = value.slice(1);
    if (name === "event") this.type = value;
    else if (name === "data") this.data.push(value);
    return null;
  }
}

/** Reads a fetch body to its end, calling `on` with each known event. */
export async function readEvents(body, on, known = toEvent) {
  const reader = body.getReader();
  const p = new Events();
  try {
    for (;;) {
      const { value, done } = await reader.read();
      const raw = done ? p.end() : p.push(value);
      for (const r of raw) {
        const e = known(r);
        if (e) on(e);
      }
      if (done) return;
    }
  } finally {
    reader.releaseLock?.();
  }
}

const str = (v) => typeof v === "string";
const num = (v) => typeof v === "number" && Number.isFinite(v);

function json(data) {
  try {
    const v = JSON.parse(data);
    return v && typeof v === "object" && !Array.isArray(v) ? v : null;
  } catch {
    return null;
  }
}

/** A reply's event (§5), checked; null for anything else. */
export function toEvent({ event, data }) {
  const d = json(data);
  if (!d) return null;
  switch (event) {
    case "started": return { type: "started" };
    case "thinking": case "text": return str(d.text) ? { type: event, text: d.text } : null;
    case "card": return str(d.id) && safeHref(d.address) ? { type: "card", id: d.id, address: d.address } : null;
    case "file":
      return str(d.id) && str(d.name) ? { type: "file", id: d.id, name: d.name, mime: str(d.type) ? d.type : "", size: num(d.size) ? d.size : 0 } : null;
    case "ended":
      return { type: "ended", how: ["done", "stopped", "failed"].includes(d.how) ? d.how : "failed", n: num(d.n) ? d.n : null };
    default: return null;
  }
}

/** The person's own events (§6), checked; null for anything else. */
export function toPersonEvent({ event, data }) {
  const d = json(data);
  if (!d) return null;
  if (event === "message" && str(d.chat)) return { type: "message", chat: d.chat, n: num(d.n) ? d.n : null };
  if (event === "chat" && str(d.id) && ["made", "renamed", "deleted"].includes(d.change)) return { type: "chat", id: d.id, change: d.change };
  if (event === "card" && str(d.id)) return { type: "card", id: d.id };
  return null;
}

/** A reply just asked for: the typing bubble. */
export function start(now) {
  return { phase: "typing", since: now, thinking: "", thinkFrom: null, thinkFor: null, text: "", cards: [], files: [], how: null, n: null };
}

const seconds = (from, to) => Math.max(1, Math.round((to - from) / 1000));

/** The reply after one event, at `now` (ms). */
export function step(s, e, now) {
  const t = { ...s };
  const stopThinking = () => {
    if (t.thinkFrom !== null && t.thinkFor === null) t.thinkFor = seconds(t.thinkFrom, now);
  };
  switch (e.type) {
    case "thinking":
      if (t.phase === "ended") break;
      if (t.thinkFrom === null) t.thinkFrom = now;
      t.thinking += e.text;
      if (t.phase === "typing") t.phase = "thinking";
      break;
    case "text":
      if (t.phase === "ended") break;
      stopThinking();
      t.text += e.text;
      t.phase = "answering";
      break;
    case "card":
      if (!t.cards.some((c) => c.id === e.id)) t.cards = [...t.cards, { id: e.id, address: e.address }];
      if (t.phase !== "ended") { stopThinking(); t.phase = "answering"; }
      break;
    case "file":
      if (!t.files.some((f) => f.id === e.id)) t.files = [...t.files, { id: e.id, name: e.name, type: e.mime, size: e.size }];
      if (t.phase !== "ended") { stopThinking(); t.phase = "answering"; }
      break;
    case "ended":
      stopThinking();
      t.phase = "ended";
      t.how = e.how;
      t.n = e.n;
      break;
    default:
      break;
  }
  return t;
}
