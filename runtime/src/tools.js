// The gateway's tools with a timeout that allows for an approval's wait
// (specs/021 research R6). The SDK's own tools call MCP with the client's
// default 60 s; a gateway tool's reply can take the wait for the person,
// and a script's (for an agent granted them) its deadline as well.

/** The gateway's script deadline (`deadline_secs`, default 30 s). */
export const SCRIPT_DEADLINE_MS = 30_000;
/** The longest wait the gateway allows (`approval_wait_secs` <= 240). */
export const LONGEST_WAIT_MS = 240_000;
/** Each gateway tool call's MCP timeout. */
export const TOOL_TIMEOUT_MS = 300_000;

const SERVER = "sesh";
const PREFIX = `tool_${SERVER}_`;

/** The header the gateway names a turn's run in (ADR 0078). */
export const RUN_HEADER = "x-sesh-run";
/** The `_meta` key each tool call names it by, back to the gateway. */
const RUN_META = "sesh/run";

/**
 * The run a turn's request names: the header's digits, or none. The
 * runtime only passes it back; the gateway checks it.
 */
export function runOf(headers) {
  const v = headers.get(RUN_HEADER);
  return v && /^[0-9]{1,18}$/.test(v) ? v : undefined;
}

/**
 * The header the gateway names a run's only tools in, a JSON list of
 * its tool names (specs/104 FR-005): a job's step sees only what it may
 * use. With no header, every tool is offered.
 */
export const TOOLS_HEADER = "x-sesh-tools";

/**
 * The tools a turn's request names: a set of names, or undefined when it
 * names none. What isn't a list of names names none of them: an empty
 * set, so a bad header never offers more.
 */
export function namedOf(headers) {
  const v = headers.get(TOOLS_HEADER);
  if (v === null) return undefined;
  try {
    const list = JSON.parse(v);
    if (Array.isArray(list) && list.every((n) => typeof n === "string")) return new Set(list);
  } catch {
    // Falls through: names none.
  }
  return new Set();
}

/**
 * The SDK's tools kept to `named`, the gateway's names, when the request
 * named any (specs/104 FR-006). The gateway still refuses a call outside
 * the step; this keeps a small model from seeing it at all.
 */
export function only(tools, named) {
  if (!named) return tools;
  const out = {};
  for (const [key, tool] of Object.entries(tools)) {
    if (key.startsWith(PREFIX) && named.has(key.slice(PREFIX.length))) out[key] = tool;
  }
  return out;
}

/**
 * The SDK's tools for the gateway, each calling `mcp.callTool` with
 * `TOOL_TIMEOUT_MS`, and naming `run`, the turn's run, when the gateway
 * named one. Only the gateway's tools are kept.
 */
export function withTimeout(tools, mcp, room, run) {
  const out = {};
  for (const [key, tool] of Object.entries(tools)) {
    if (!key.startsWith(PREFIX)) continue;
    const name = key.slice(PREFIX.length);
    out[key] = {
      ...tool,
      execute: async (args) => {
        const params = { serverId: SERVER, name, arguments: args };
        if (run) params._meta = { [RUN_META]: run };
        const result = await mcp.callTool(params, { timeout: TOOL_TIMEOUT_MS });
        if (result.isError) {
          const first = result.content?.[0];
          throw new Error(first?.type === "text" && first.text ? first.text : "Tool call failed");
        }
        return room ? fitted(result, room) : result;
      },
    };
  }
  return out;
}

/**
 * A tool result with its text within the turn's room (specs/030 FR-004):
 * each text part goes through the turn's counter, which cuts it and says
 * so, or replaces it with a note when nothing is left.
 */
export function fitted(result, room) {
  if (!Array.isArray(result?.content)) return result;
  return {
    ...result,
    content: result.content.map((p) =>
      p?.type === "text" && typeof p.text === "string" ? { ...p, text: room.take(p.text) } : p,
    ),
  };
}

/**
 * A function whose callers at once share one call of `make`: while a
 * call is in flight every caller gets its promise (made with the first
 * caller's arguments), and once it has settled, well or not, the next
 * caller makes a new one. An agent may be asked for several turns at
 * once (specs/117 FR-013), and they share its one connection to the
 * gateway: each connects, and reconnects, through one of these, so two
 * turns never both add the gateway's server.
 */
export function once(make) {
  let flying;
  return (...args) => {
    flying ??= Promise.resolve()
      .then(() => make(...args))
      .finally(() => {
        flying = undefined;
      });
    return flying;
  };
}

/**
 * The gateway's tools, loaded. The SDK can leave a connection it restored
 * "connected" with nothing discovered, and `getAITools` then returns no
 * tools; a turn must not run like that. Discover again, then connect
 * again (`reconnect`), and fail the turn if there are still none.
 */
export async function gatewayTools(mcp, reconnect, room, run) {
  let tools = withTimeout(mcp.getAITools(), mcp, room, run);
  if (Object.keys(tools).length) return tools;
  await mcp.discoverIfConnected?.(SERVER);
  tools = withTimeout(mcp.getAITools(), mcp, room, run);
  if (Object.keys(tools).length) return tools;
  await reconnect();
  tools = withTimeout(mcp.getAITools(), mcp, room, run);
  if (Object.keys(tools).length) return tools;
  throw new Error("The gateway's tools could not be loaded");
}
