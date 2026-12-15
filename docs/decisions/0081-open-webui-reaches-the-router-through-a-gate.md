# 0081. Open WebUI reaches the router through a gate

- **Status**: Proposed
- **Date**: 2026-12-15
- **Feature**: specs/085-router-gate
- **Supersedes / Amends**: amends ADR 0071 (Open WebUI's link to LiteLLM)

## Context

ADR 0071 stopped LiteLLM fetching images by URL, but a message's
`image_url` still reaches the inference server, and a server that
fetches pictures itself reaches that address (#199, threat model F23).
Open WebUI's own model goes to LiteLLM directly; Open WebUI turns a
picture into a `data:` URL, but sends an address on as it was when it
can't fetch it, and it never can.

## Decision

1. `sesh-gateway gate`, a small process in the gateway's image, stands
   between Open WebUI and LiteLLM (`router-gate`). It refuses a request
   whose JSON names media by anything but a `data:` URL, or whose body
   isn't JSON, and sends the rest on with only the key, the body's type
   and what it accepts.
2. Open WebUI and LiteLLM share no network: `models` joins Open WebUI to
   the gate, and `router-gate` the gate to LiteLLM.

## Alternatives

- **Route `agent-main` through the chat relay**: one place already
  strips images for the runtimes, but the relay listens only when there
  are runtimes, and the relay's run, owner check and audit are for
  agents, not for Open WebUI's own model and task calls.
- **A LiteLLM callback** (a Python hook in the router): no new service,
  but trusted-plane code in Python inside an adopted component, against
  ADR 0002.
- **Tell operators to pick a server that fetches nothing**: no change,
  but vLLM and llama.cpp fetch by default, and nothing would check it.

## Consequences

- No inference server is handed an address to fetch by Open WebUI.
- One more small service and network; a request with a non-JSON body
  (an audio upload, say) is refused, which nothing in sesh sends today.
- The runtimes' and the gateway's own routes to LiteLLM are unchanged:
  the relay strips images, and the channel builds its own `data:` parts.
