// The gateway's tools with a timeout that allows for an approval's wait
// (specs/021 research R6). The SDK's own tools call MCP with the client's
// default 60 s; the gateway's `execute` reply can take the script's
// deadline plus the wait for the person.

/** The gateway's script deadline (`deadline_secs`, default 30 s). */
export const SCRIPT_DEADLINE_MS = 30_000;
/** The longest wait the gateway allows (`approval_wait_secs` <= 240). */
export const LONGEST_WAIT_MS = 240_000;
/** Each gateway tool call's MCP timeout. */
export const TOOL_TIMEOUT_MS = 300_000;

const SERVER = "sesh";
const PREFIX = `tool_${SERVER}_`;

/**
 * The SDK's tools for the gateway, each calling `mcp.callTool` with
 * `TOOL_TIMEOUT_MS`. Only the gateway's tools are kept.
 */
export function withTimeout(tools, mcp) {
  const out = {};
  for (const [key, tool] of Object.entries(tools)) {
    if (!key.startsWith(PREFIX)) continue;
    const name = key.slice(PREFIX.length);
    out[key] = {
      ...tool,
      execute: async (args) => {
        const result = await mcp.callTool(
          { serverId: SERVER, name, arguments: args },
          { timeout: TOOL_TIMEOUT_MS },
        );
        if (result.isError) {
          const first = result.content?.[0];
          throw new Error(first?.type === "text" && first.text ? first.text : "Tool call failed");
        }
        return result;
      },
    };
  }
  return out;
}

/**
 * The gateway's tools, loaded. The SDK can leave a connection it restored
 * "connected" with nothing discovered, and `getAITools` then returns no
 * tools; a turn must not run like that. Discover again, then connect
 * again (`reconnect`), and fail the turn if there are still none.
 */
export async function gatewayTools(mcp, reconnect) {
  let tools = withTimeout(mcp.getAITools(), mcp);
  if (Object.keys(tools).length) return tools;
  await mcp.discoverIfConnected?.(SERVER);
  tools = withTimeout(mcp.getAITools(), mcp);
  if (Object.keys(tools).length) return tools;
  await reconnect();
  tools = withTimeout(mcp.getAITools(), mcp);
  if (Object.keys(tools).length) return tools;
  throw new Error("The gateway's tools could not be loaded");
}
