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
  latestUserText,
  toPrompt,
} from "./chat.js";
import { TOOL_TIMEOUT_MS, gatewayTools } from "./tools.js";
import { contextFromReply, contextScript, formatBlock, resultText } from "./recall.js";

/** The gateway's MCP endpoint: `egress` adds the agent's token. */
const GATEWAY_MCP = "http://gateway:7000/mcp";
/** The model router: `egress` adds the agent's router key. */
const ROUTER = "http://litellm:4000/v1";
/** The alias every turn uses (constitution IX). */
const ALIAS = "agent-main";
/** Tool steps per turn (research R3). */
const MAX_STEPS = 10;

export class Runtime extends Agent {
  async onStart() {
    // URL mode only, and the answer means nothing to the gateway (R8):
    // the gateway shows the page itself, through the relay's card.
    this.mcp.configureElicitationHandlers({
      url: async () => ({ action: "accept" }),
    });
  }

  /** The gateway's tools, connecting first if needed. */
  async tools() {
    if (!this.getMcpServers().servers?.sesh) await this.connect();
    await this.mcp.waitForConnections?.();
    return gatewayTools(this.mcp, async () => {
      await this.removeMcpServer("sesh").catch(() => {});
      await this.connect();
      await this.mcp.waitForConnections?.();
    });
  }

  connect() {
    return this.addMcpServer("sesh", GATEWAY_MCP, {
      id: "sesh",
      callbackHost: "http://runtime.invalid",
      transport: { type: "streamable-http" },
    });
  }

  /**
   * The owner's profile and the facts recalled for the message, as the
   * untrusted block, or none (specs/019 R7, specs/024 R4). The profile is
   * fetched on every turn, a trivial message's too.
   */
  async recall(messages) {
    if (this.env.SESH_MEMORY !== "1") return [];
    try {
      const r = await this.mcp.callTool({
        serverId: "sesh",
        name: "execute",
        arguments: { code: contextScript(latestUserText(messages)) },
      }, { timeout: TOOL_TIMEOUT_MS });
      const { profile, recalled } = contextFromReply(resultText(r));
      const block = formatBlock(profile, recalled);
      return block ? [block] : [];
    } catch {
      return [];
    }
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
    let tools;
    let prompt;
    try {
      tools = await this.tools();
      prompt = toPrompt(body.messages, await this.recall(body.messages));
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
