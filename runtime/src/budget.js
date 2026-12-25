// A turn within its model's context limit (specs/030). The operator says
// how many tokens the chat model takes (`sesh.toml`'s `[context]`, given
// here as SESH_CONTEXT_LIMIT); this plans what a turn sends against it.
// Pure functions. It is about a turn working, not about safety: no limit
// of the gateway's rests on it.

import { place } from "./context.js";

const encoder = new TextEncoder();

/** An estimate of a text's tokens: one for every three bytes of UTF-8,
 * as the gateway counts (specs/029). It over-counts for most languages. */
export function tokens(text) {
  return Math.floor(encoder.encode(String(text ?? "")).length / 3) + 1;
}

/** The limit as the environment gives it, or none. */
export function limitFrom(value) {
  const n = Number.parseInt(String(value ?? ""), 10);
  return Number.isFinite(n) && n >= 256 ? n : undefined;
}

/** Room kept for the model's reply: an eighth of the window. */
export function replyReserve(limit) {
  return Math.min(4096, Math.max(256, Math.floor(limit / 8)));
}

/** The most messages of a conversation sent, whatever the window. */
export const MESSAGES_MAX = 400;
/** The cut's bounds when no limit is known (specs/022 research R12). */
export const HISTORY_MESSAGES = 40;
export const HISTORY_CHARS = 24000;

export const TOO_LONG =
  "That message is too long for the model this agent runs on. Send it in smaller parts.";
export const CUT_LINE =
  "[The result was longer than this model can take and was cut here. Ask for less, or for a narrower part.]";
export const NO_ROOM =
  "[No room is left in this model's context for another tool result. Answer with what you have.]";

/** `text` cut to at most `room` tokens, at a character boundary. */
export function cutTo(text, room) {
  const s = String(text ?? "");
  if (tokens(s) <= room) return s;
  // Three bytes a token; step back to a whole character.
  let bytes = encoder.encode(s).slice(0, Math.max(0, (room - 1) * 3));
  let out = new TextDecoder("utf-8", { fatal: false }).decode(bytes);
  while (out.endsWith("�")) out = out.slice(0, -1);
  return out;
}

/**
 * The gateway's context block within `room` tokens (specs/030 FR-005):
 * its heading always, then its lines from the first, whole lines only;
 * what doesn't fit gives way from the end. "" when not even the heading
 * fits.
 */
export function fitContext(block, room) {
  const lines = String(block ?? "").split("\n");
  if (!block || tokens(lines[0]) > room) return "";
  let kept = [lines[0]];
  for (const line of lines.slice(1)) {
    const next = [...kept, line];
    if (tokens(next.join("\n")) > room) break;
    kept = next;
  }
  return kept.join("\n");
}

/**
 * The history the model is sent, cut at a point that holds still from one
 * turn to the next (specs/121 FR-003 to FR-005), so the model's server
 * reads a long chat once and keeps it. The runtime keeps nothing between
 * turns: the cut comes from the messages alone.
 *
 * The cut points sit at fixed places in the conversation: point k is the
 * first message at which the sizes of the messages before it reach k
 * steps (and, for the count, k halves of `max`), moved on to the next of
 * the person's messages. An earlier message's size never changes, so the
 * points never move as a chat grows. The first point whose kept part
 * fits `room` and `max` is taken: it moves only when the kept part would
 * no longer fit, and then by one step, leaving about `room - step`.
 *
 * A chat that fits is sent whole; the latest message is always kept,
 * alone when it is larger than the room.
 */
export function steadyCut(messages, { room, step, max = MESSAGES_MAX, size = (m) => tokens(m.content) }) {
  const n = messages.length;
  if (n === 0) return [];
  const sizes = messages.map(size);
  const before = [0];
  for (const s of sizes) before.push(before[before.length - 1] + s);
  const total = before[n];
  if (total <= room && n <= max) return messages.slice();
  // The next of the person's messages at or after `i`; `i` when none.
  const moved = (i) => {
    for (let j = i; j < n; j++) if (messages[j].role === "user") return j;
    return i;
  };
  const fitsSize = (c) => total - before[c] <= room;
  const fitsCount = (c) => n - c <= max;
  const last = n - 1;
  const first = (fits, at) => {
    if (fits(0)) return 0;
    for (let k = 1; ; k++) {
      const i = at(k);
      if (i === undefined || i >= last) return last;
      const c = Math.min(moved(i), last);
      if (fits(c)) return c;
    }
  };
  const unit = Math.max(1, Math.floor(step));
  const bySize = first(fitsSize, (k) => {
    let i = 1;
    while (i <= n && before[i] < k * unit) i++;
    return i <= n ? i : undefined;
  });
  const half = Math.max(1, Math.floor(max / 2));
  const byCount = first(fitsCount, (k) => (k * half <= n ? k * half : undefined));
  return messages.slice(Math.max(bySize, byCount));
}

/**
 * What a turn sends, within `limit` tokens (specs/030 FR-002, FR-003,
 * FR-006; specs/121; contracts/turn.md): the fixed parts and the latest
 * message always; the context, within a quarter of the window; the
 * history cut in steady steps within half of what is left, less the
 * context; the rest for tool results. The share and its step come from
 * the fixed parts alone, so the cut points don't move with memory; the
 * context opens the kept history and the opening (the time, the notices)
 * the latest message (`place`). `{tooLong: true}` when even the fixed
 * parts, the opening and the latest message can't fit with the reply's
 * reserve.
 */
export function plan({ limit, instructions, toolsText, messages, context = "", opening = "" }) {
  const fixed = tokens(instructions ?? "") + tokens(toolsText ?? "") + replyReserve(limit);
  const latest = messages.length ? tokens(messages[messages.length - 1].content) : 0;
  const open = opening ? tokens(opening) : 0;
  if (fixed + open + latest > limit) return { tooLong: true };
  const left = limit - fixed;
  const share = Math.floor(left / 2);
  const notes = context ? fitContext(context, Math.min(Math.floor(limit / 4), left - open - latest)) : "";
  const noted = notes ? tokens(notes) : 0;
  const sent = steadyCut(messages, { room: Math.max(latest, share - noted), step: Math.floor(share / 2) });
  const used = sent.reduce((n, m) => n + tokens(m.content), 0);
  return {
    messages: place(sent, { context: notes, opening }),
    toolRoom: Math.max(0, left - used - noted - open),
  };
}

/**
 * The room a turn's tool results share (FR-004). Each result takes at
 * most half of what is left, so a later one always has some; a result
 * that doesn't fit is cut and says so; with none left it is a note.
 */
export function toolRoom(room) {
  let left = Math.max(0, Math.floor(room));
  const least = tokens(CUT_LINE) + 64;
  return {
    left: () => left,
    /** Sets the room, once the turn's plan knows it. */
    give(tokensLeft) {
      left = Math.max(0, Math.floor(tokensLeft));
    },
    take(text) {
      const s = String(text ?? "");
      const share = Math.floor(left / 2);
      const need = tokens(s);
      if (need <= share) {
        left -= need;
        return s;
      }
      if (share < least) {
        left = Math.max(0, left - tokens(NO_ROOM));
        return NO_ROOM;
      }
      const out = `${cutTo(s, share - tokens(CUT_LINE))}\n${CUT_LINE}`;
      left -= tokens(out);
      return out;
    },
  };
}
