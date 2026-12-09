// A turn within its model's context limit (specs/030). The operator says
// how many tokens the chat model takes (`sesh.toml`'s `[context]`, given
// here as SESH_CONTEXT_LIMIT); this plans what a turn sends against it.
// Pure functions. It is about a turn working, not about safety: no limit
// of the gateway's rests on it.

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
 * The newest messages within `room` tokens and `max` messages. The
 * latest is always kept; a cut conversation starts at a user's message
 * when there is one, so the model never starts mid-answer.
 */
export function newest(messages, room, max = MESSAGES_MAX) {
  const kept = [];
  let used = 0;
  for (let i = messages.length - 1; i >= 0; i--) {
    const size = tokens(messages[i].content);
    if (kept.length > 0 && (kept.length >= max || used + size > room)) break;
    kept.unshift(messages[i]);
    used += size;
  }
  if (kept.length === messages.length) return kept;
  const first = kept.findIndex((m) => m.role === "user");
  return first > 0 ? kept.slice(first) : kept;
}

/**
 * What a turn sends, within `limit` tokens (FR-002, FR-003, FR-006):
 * the fixed parts and the latest message always, then the newest
 * conversation in half of what is left, and the rest for tool results.
 * `{tooLong: true}` when even the fixed parts and the latest message
 * can't fit with the reply's reserve.
 */
export function plan({ limit, instructions, toolsText, messages }) {
  const fixed = tokens(instructions ?? "") + tokens(toolsText ?? "") + replyReserve(limit);
  const latest = messages.length ? tokens(messages[messages.length - 1].content) : 0;
  if (fixed + latest > limit) return { tooLong: true };
  const left = limit - fixed;
  const sent = newest(messages, Math.max(latest, Math.floor(left / 2)));
  const used = sent.reduce((n, m) => n + tokens(m.content), 0);
  return { messages: sent, toolRoom: left - used };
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
