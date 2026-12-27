// frames.js: card frames (specs/123-own-chat-app, contracts/card-messages.md,
// research R8).
//
// A card is the gateway's own page on the approvals origin, framed with
// `sandbox="allow-scripts allow-forms allow-popups"` and never
// `allow-same-origin`, so it has no cookie and no origin of its own. The
// page takes a message only when `event.source` is the window of a frame
// it made, and only two: `{type: "sesh:height", height}` (a finite
// number; the frame's height, capped at the viewport's) and
// `{type: "sesh:answer", code}` (at most 64 of A-Z a-z 0-9 _ -; posted to
// /api/answers with the person's sign-in). Nothing is posted to a card;
// its colour scheme follows the page's theme through the frame element.

import { safeHref } from "./markdown.js";

export const SANDBOX = "allow-scripts allow-forms allow-popups";
const CODE = /^[A-Za-z0-9_-]{1,64}$/;

/** What a message asks of the page, or null to ignore it. */
export function accept(event, frames) {
  const source = event?.source;
  if (!source) return null;
  const frame = frames.find((f) => f.contentWindow === source);
  if (!frame) return null;
  const d = event.data;
  if (!d || typeof d !== "object" || Array.isArray(d)) return null;
  if (d.type === "sesh:height") {
    if (typeof d.height !== "number" || !Number.isFinite(d.height)) return null;
    return { kind: "height", frame, height: Math.max(0, d.height) };
  }
  if (d.type === "sesh:answer") {
    if (typeof d.code !== "string" || !CODE.test(d.code)) return null;
    return { kind: "answer", frame, code: d.code };
  }
  return null;
}

export class Frames {
  /**
   * @param doc the document frames are made in
   * @param win the window (its innerHeight caps a frame's height)
   * @param answer async (code) => {status}: posts an answer
   * @param onAnswer (frame, result) => void, after an answer is posted
   * @param onResize (frame) => void, after a frame's height is set
   */
  constructor({ doc, win, answer, onAnswer, onResize }) {
    this.doc = doc;
    this.win = win;
    this.answer = answer;
    this.onAnswer = onAnswer || (() => {});
    this.onResize = onResize || (() => {});
    this.frames = new Map(); // frame -> {id, address}
    this.theme = "";
  }

  /** A sandboxed frame for a card, or null when its address isn't http(s). */
  make(card) {
    const address = safeHref(card?.address) ? card.address : null;
    if (!address || typeof card.id !== "string") return null;
    const f = this.doc.createElement("iframe");
    f.className = "frame";
    f.setAttribute("sandbox", SANDBOX);
    f.setAttribute("referrerpolicy", "no-referrer");
    f.setAttribute("title", "Card");
    f.setAttribute("src", address);
    if (this.theme) f.style.setProperty("color-scheme", this.theme);
    this.frames.set(f, { id: card.id, address });
    return f;
  }

  list() {
    return [...this.frames.keys()];
  }

  /** Forgets frames that left the page. */
  prune() {
    for (const f of this.frames.keys()) if (f.isConnected === false) this.frames.delete(f);
  }

  /** Handles a window message; returns what it did. */
  async handle(event) {
    const a = accept(event, this.list());
    if (!a) return null;
    if (a.kind === "height") {
      const cap = Number.isFinite(this.win?.innerHeight) ? this.win.innerHeight : a.height;
      a.frame.style.setProperty("height", `${Math.round(Math.min(a.height, cap))}px`);
      this.onResize(a.frame);
      return a;
    }
    const result = await this.answer(a.code);
    this.onAnswer(a.frame, result);
    return a;
  }

  /**
   * Draws a card whose state changed again, in a new frame in each old
   * one's place: its address carries its secret after `#`, so set again
   * on the same frame it would only move to the fragment.
   */
  reload(id) {
    this.prune();
    for (const [f, c] of [...this.frames]) {
      if (c.id !== id) continue;
      const g = this.make(c);
      if (!g) continue;
      const height = f.style.getPropertyValue("height");
      if (height) g.style.setProperty("height", height);
      f.replaceWith(g);
      this.frames.delete(f);
    }
  }

  /** "light" or "dark": the scheme every frame shows its card in. */
  scheme(theme) {
    this.theme = theme;
    for (const f of this.frames.keys()) f.style.setProperty("color-scheme", theme);
  }
}
