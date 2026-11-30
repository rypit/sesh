// The agent runtime's only way out (specs/019 research.md R1, ADR 0027).
//
// workerd sends every outbound request of the agent worker here (its
// `globalOutbound`). Exactly two destinations are forwarded: the
// gateway's agent port and the model router, each through its own
// external service, with the credential set here. The agent's code never
// holds either credential, so the SDK never stores one. Anything else is
// refused. This worker's own way out is a deny worker.

import { outgoing, route } from "./routes.js";

export default {
  async fetch(request, env) {
    const to = route(request.url);
    if (!to) {
      return new Response("this runtime may reach only the gateway and the model router", {
        status: 403,
      });
    }
    return env[to.service].fetch(outgoing(request, env[to.key]));
  },
};
