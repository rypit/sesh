// The OpenAI-style chat format the relay speaks (contracts/runtime.md),
// to and from the AI SDK's. Pure functions, tested on their own.

/** The text of a message's content: a string, or an array of text parts. */
function text(content) {
  if (typeof content === "string") return content;
  if (Array.isArray(content)) {
    return content
      .filter((p) => p && p.type === "text" && typeof p.text === "string")
      .map((p) => p.text)
      .join("\n");
  }
  return "";
}

/**
 * The conversation as the AI SDK's messages: system, user and assistant
 * text only. Tool messages, images and anything else are dropped: the
 * runtime's tools are the gateway's, called within one turn.
 */
export function toModelMessages(messages) {
  if (!Array.isArray(messages)) return [];
  const out = [];
  for (const m of messages) {
    if (!m || !["system", "user", "assistant"].includes(m.role)) continue;
    const t = text(m.content);
    if (t) out.push({ role: m.role, content: t });
  }
  return out;
}

/**
 * The prompt as the AI SDK takes it (specs/019): system text as
 * `instructions` (the SDK refuses system messages among `messages`), and
 * the user and assistant turns as `messages`, the latest user turn
 * opening with `extra` (the gateway's context block: notes under their
 * untrusted heading, never instructions; specs/071).
 */
export function toPrompt(conversation, extra = []) {
  const { instructions, messages } = parts(conversation, extra);
  return { instructions, messages: budget(messages) };
}

/**
 * The instructions and the whole conversation, uncut: what a turn's plan
 * (specs/030, `budget.js`) works from when the model's limit is known.
 */
export function parts(conversation, extra = []) {
  const all = toModelMessages(conversation);
  const instructions = all
    .filter((m) => m.role === "system")
    .map((m) => m.content)
    .filter(Boolean)
    .join("\n\n");
  const notes = extra.filter(Boolean).join("\n\n");
  return {
    instructions: instructions || undefined,
    messages: withNotes(
      all.filter((m) => m.role !== "system"),
      notes,
    ),
  };
}

/**
 * The gateway's context block where the model reads data, not orders
 * (specs/071, threat model F8): before the text of the latest user turn,
 * so it is kept whenever that turn is; with no user turn, a turn of its
 * own.
 */
export function withNotes(messages, notes) {
  if (!notes) return messages;
  const at = messages.findLastIndex((m) => m.role === "user");
  if (at < 0) return [...messages, { role: "user", content: notes }];
  const out = messages.slice();
  out[at] = { role: "user", content: `${notes}\n\n${out[at].content}` };
  return out;
}

/** The most of a conversation the model is sent (specs/022 research R12). */
export const HISTORY_MESSAGES = 40;
export const HISTORY_CHARS = 24000;

/**
 * The newest messages of a conversation, within a budget: a chat that
 * collects a schedule's results for months would otherwise cost the local
 * model its whole context on every reply. The latest message is always
 * kept, and a cut chat starts at a user's message when there is one, so
 * the model never starts mid-answer. This is about quality, not
 * safety: the gateway's limits don't rest on it.
 */
export function budget(messages, maxMessages = HISTORY_MESSAGES, maxChars = HISTORY_CHARS) {
  const kept = [];
  let chars = 0;
  for (let i = messages.length - 1; i >= 0; i--) {
    const size = messages[i].content.length;
    if (kept.length > 0 && (kept.length >= maxMessages || chars + size > maxChars)) break;
    kept.unshift(messages[i]);
    chars += size;
  }
  // A chat sent whole keeps its first message, even a posted result:
  // the reply is about it. Only a cut chat is moved on to a user's turn.
  if (kept.length === messages.length) return kept;
  const first = kept.findIndex((m) => m.role === "user");
  return first > 0 ? kept.slice(first) : kept;
}

/** The AI SDK's finish reason as OpenAI's. */
export function finishReason(r) {
  switch (r) {
    case "length":
      return "length";
    case "content-filter":
      return "content_filter";
    default:
      return "stop";
  }
}

/** One SSE event carrying a `chat.completion.chunk`. */
export function chunk(id, model, delta, finish = null) {
  const body = {
    id,
    object: "chat.completion.chunk",
    created: Math.floor(Date.now() / 1000),
    model,
    choices: [{ index: 0, delta, finish_reason: finish }],
  };
  return `data: ${JSON.stringify(body)}\n\n`;
}

/** One SSE event carrying an error, as the relay passes it on. */
export function errorChunk(message) {
  return `data: ${JSON.stringify({ error: { message } })}\n\n`;
}

export const DONE = "data: [DONE]\n\n";

/** A whole (not streamed) reply. */
export function completion(id, model, content, finish = "stop") {
  return {
    id,
    object: "chat.completion",
    created: Math.floor(Date.now() / 1000),
    model,
    choices: [{ index: 0, message: { role: "assistant", content }, finish_reason: finish }],
  };
}

/** A failure's message, short and without anything but text. */
export function failure(e) {
  const m = e && typeof e.message === "string" ? e.message : String(e);
  return `the agent couldn't answer: ${m}`.slice(0, 300);
}
