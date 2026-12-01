# sesh's agent runtime (specs/019 research.md R1, ADR 0027): three
# workers in one workerd process, each in its own isolate.
#   ingress  holds the agent's API key; the only listening socket
#   agent    the Agents SDK agent; holds no secret; its way out is egress
#   egress   holds the gateway token and the router key; reaches only the
#            gateway's agent port and the model router
# Values come from the container's environment (the agent's 0600 env
# file, written by `sesh up`); each is bound to one worker only.
using Workerd = import "/workerd/workerd.capnp";

const config :Workerd.Config = (
  services = [
    (name = "ingress", worker = .ingress),
    (name = "agent", worker = .agent),
    (name = "egress", worker = .egress),
    (name = "deny", worker = .deny),
    (name = "gateway", external = (address = "gateway:7000", http = ())),
    (name = "litellm", external = (address = "litellm:4000", http = ())),
    (name = "data", disk = (path = "/data", writable = true)),
  ],
  sockets = [ (name = "http", address = "0.0.0.0:8642", http = (), service = "ingress") ],
);

const ingress :Workerd.Worker = (
  modules = [ (name = "ingress.js", esModule = embed "dist/ingress.js") ],
  compatibilityDate = "2026-11-01",
  bindings = [
    (name = "AGENT", service = "agent"),
    (name = "SESH_API_KEY", fromEnvironment = "SESH_API_KEY"),
  ],
  globalOutbound = "deny",
);

const agent :Workerd.Worker = (
  modules = [ (name = "agent.js", esModule = embed "dist/agent.js") ],
  compatibilityDate = "2026-11-01",
  bindings = [
    (name = "Runtime", durableObjectNamespace = "Runtime"),
    (name = "SESH_AGENT", fromEnvironment = "SESH_AGENT"),
    (name = "SESH_MEMORY", fromEnvironment = "SESH_MEMORY"),
    # The chat model's context limit in tokens, 0 for unknown (specs/030).
    (name = "SESH_CONTEXT_TOKENS", fromEnvironment = "SESH_CONTEXT_TOKENS"),
  ],
  durableObjectNamespaces = [ (className = "Runtime", uniqueKey = "sesh-runtime", enableSql = true) ],
  # A tmpfs in a read-only container: nothing outlives a restart (R2).
  durableObjectStorage = (localDisk = "data"),
  globalOutbound = "egress",
);

const egress :Workerd.Worker = (
  modules = [ (name = "egress.js", esModule = embed "dist/egress.js") ],
  compatibilityDate = "2026-11-01",
  bindings = [
    (name = "GATEWAY", service = "gateway"),
    (name = "LITELLM", service = "litellm"),
    (name = "SESH_GATEWAY_TOKEN", fromEnvironment = "SESH_GATEWAY_TOKEN"),
    (name = "SESH_ROUTER_KEY", fromEnvironment = "SESH_ROUTER_KEY"),
  ],
  globalOutbound = "deny",
);

const deny :Workerd.Worker = (
  modules = [ (name = "deny.js", esModule = "export default { fetch: () => new Response(\"no route\", { status: 403 }) };") ],
  compatibilityDate = "2026-11-01",
  globalOutbound = "deny",
);
