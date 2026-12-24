// The agent (specs/019, ADR 0027): an Agents SDK `Agent` that answers one
// chat turn at a time. It holds no secret (research R1): its requests
// leave through the egress worker, which adds the credentials. It is
// stateless per chat (FR-020): the conversation comes with each request.
//
// Its tools are exactly the gateway's MCP tools (FR-002); it calls models
// only through the router, by alias (FR-003).

import { Agent, getAgentByName } from "agents";
import { streamText, stepCountIs } from "ai";
import { createOpenAICompatible } from "@ai-sdk/openai-compatible";
import {
  DONE,
  chunk,
  completion,
  errorChunk,
  failure,
  finishReason,
  parts,
  toPrompt,
} from "./chat.js";
import { TOO_LONG, fitContext, limitFrom, plan, toolRoom } from "./budget.js";
import { gatewayTools, namedOf, once, only, runOf } from "./tools.js";
import { splitContext } from "./context.js";

/** The gateway's MCP endpoint: `egress` adds the agent's token. */
const GATEWAY_MCP = "http://gateway:7000/mcp";
/** The model router: `egress` adds the agent's router key. */
const ROUTER = "http://litellm:4000/v1";
/** The alias every turn uses (constitution IX). */
const ALIAS = "agent-main";
/**
 * A fixed ceiling on a turn's model steps, above any budget an install
 * may set (specs/093 FR-007). The gateway holds each sitting's calls and
 * closes them; the runtime is told nothing of the budget and only keeps
 * a turn from running on for good.
 */
const MAX_STEPS = 48;

export class Runtime extends Agent {
  async onStart() {
    // URL mode only, and the answer means nothing to the gateway (R8):
    // the gateway shows the page itself, through the relay's card.
    this.mcp.configureElicitationHandlers({
      url: async () => ({ action: "accept" }),
    });
  }

  /**
   * The gateway's tools, connecting first if needed. `room`, when the
   * model's limit is known, is what the turn's tool results share; `run`,
   * the turn's run as the gateway named it, goes back on each call (ADR
   * 0078), so a call is counted in this turn's run and no later one.
   */
  async tools(room, run) {
    await this.link(false);
    return gatewayTools(this.mcp, () => this.link(true), room, run);
  }

  /**
   * The gateway's server, connected: one connect at a time for the
   * object, whichever of its turns asks (`once`, specs/117 FR-013). An
   * agent's turns can come at once and share this one connection, so
   * two first turns never both add the server, and two turns that both
   * find no tools reconnect once. `again` drops the connection first; a
   * caller that joins a connect already in flight gets that one.
   */
  link = once(async (again) => {
    if (again) await this.removeMcpServer("sesh").catch(() => {});
    if (!this.getMcpServers().servers?.sesh) await this.connect();
    await this.mcp.waitForConnections?.();
  });

  connect() {
    return this.addMcpServer("sesh", GATEWAY_MCP, {
      id: "sesh",
      callbackHost: "http://runtime.invalid",
      transport: { type: "streamable-http" },
    });
  }

  /**
   * This turn's context, as the gateway sent it (specs/037): its block,
   * taken out of the conversation and, on a small model, cut to a quarter
   * of the window (specs/030 FR-005). The runtime calls no feature
   * itself before a turn.
   */
  context(messages, limit) {
    const { context, now, rest } = splitContext(messages);
    const block = limit ? fitContext(context, Math.floor(limit / 4)) : context;
    // The time first, then the notes, then what the person wrote.
    return { rest, extra: [now, block].filter(Boolean) };
  }

  /** A reply of the runtime's own words, without a model call. */
  say(body, id, name, text) {
    if (!body.stream) return Response.json(completion(id, name, text));
    const events =
      chunk(id, name, { role: "assistant" }) + chunk(id, name, { content: text }) + chunk(id, name, {}, "stop") + DONE;
    return new Response(events, {
      headers: { "content-type": "text/event-stream", "cache-control": "no-cache" },
    });
  }

  model() {
    return createOpenAICompatible({
      name: "router",
      baseURL: ROUTER,
      apiKey: "set-by-egress",
    }).chatModel(ALIAS);
  }

  async onRequest(request) {
    const { pathname } = new URL(request.url);
    const name = this.env.SESH_AGENT || "agent";
    if (pathname === "/v1/models") {
      return Response.json({ object: "list", data: [{ id: name, object: "model" }] });
    }
    let body;
    try {
      body = await request.json();
    } catch {
      return Response.json({ error: { message: "not a JSON chat request" } }, { status: 400 });
    }
    const id = `chatcmpl-${crypto.randomUUID()}`;
    const run = runOf(request.headers);
    // A job's step names the only tools it may use (specs/104 FR-006).
    const named = namedOf(request.headers);
    // The chat model's context limit, as the operator said it (specs/030).
    const limit = limitFrom(this.env.SESH_CONTEXT_LIMIT);
    let tools;
    let prompt;
    try {
      if (limit) {
        // Plan the turn against the window: the tools' descriptions count,
        // and the tool results share what the conversation leaves.
        const room = toolRoom(0);
        tools = only(await this.tools(room, run), named);
        const { rest, extra } = this.context(body.messages, limit);
        const whole = parts(rest, extra);
        const toolsText = JSON.stringify(
          Object.entries(tools).map(([k, t]) => [k, t.description, t.inputSchema]),
        );
        const p = plan({ limit, instructions: whole.instructions, toolsText, messages: whole.messages });
        if (p.tooLong) return this.say(body, id, name, TOO_LONG);
        room.give(p.toolRoom);
        prompt = { instructions: whole.instructions, messages: p.messages };
      } else {
        tools = only(await this.tools(undefined, run), named);
        const { rest, extra } = this.context(body.messages);
        prompt = toPrompt(rest, extra);
      }
    } catch (e) {
      return body.stream
        ? new Response(errorChunk(failure(e)) + DONE, {
            headers: { "content-type": "text/event-stream" },
          })
        : Response.json({ error: { message: failure(e) } }, { status: 502 });
    }
    const result = streamText({
      model: this.model(),
      instructions: prompt.instructions,
      messages: prompt.messages,
      tools,
      stopWhen: stepCountIs(MAX_STEPS),
      abortSignal: request.signal,
    });
    if (!body.stream) {
      try {
        const text = await result.text;
        return Response.json(completion(id, name, text, finishReason(await result.finishReason)));
      } catch (e) {
        return Response.json({ error: { message: failure(e) } }, { status: 502 });
      }
    }
    const enc = new TextEncoder();
    const stream = new ReadableStream({
      async start(c) {
        const send = (s) => c.enqueue(enc.encode(s));
        send(chunk(id, name, { role: "assistant" }));
        try {
          for await (const part of result.fullStream) {
            if (part.type === "text-delta" && part.text) {
              send(chunk(id, name, { content: part.text }));
            } else if (part.type === "reasoning-delta" && part.text) {
              send(chunk(id, name, { reasoning_content: part.text }));
            } else if (part.type === "error") {
              send(errorChunk(failure(part.error)));
            }
          }
          send(chunk(id, name, {}, finishReason(await result.finishReason)));
        } catch (e) {
          send(errorChunk(failure(e)));
        }
        send(DONE);
        c.close();
      },
    });
    return new Response(stream, {
      headers: { "content-type": "text/event-stream", "cache-control": "no-cache" },
    });
  }
}

export default {
  async fetch(request, env) {
    // One agent per runtime; chats share only the MCP connection.
    const agent = await getAgentByName(env.Runtime, "agent");
    return agent.fetch(request);
  },
};
