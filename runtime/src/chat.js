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
 * `instructions` (the SDK refuses system messages among `messages`),
 * the conversation's own first, then `extra` (the recall block); and the
 * user and assistant turns as `messages`.
 */
export function toPrompt(conversation, extra = []) {
  const all = toModelMessages(conversation);
  const system = all.filter((m) => m.role === "system").map((m) => m.content);
  const instructions = [...system, ...extra].filter(Boolean).join("\n\n");
  return {
    instructions: instructions || undefined,
    messages: all.filter((m) => m.role !== "system"),
  };
}

/** The latest user message's text, for recall. */
export function latestUserText(messages) {
  const m = toModelMessages(messages).filter((x) => x.role === "user");
  return m.length ? m[m.length - 1].content : "";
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
