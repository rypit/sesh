# Tasks: an https inference server on another machine

- [x] T001 Tests first: an https server by name keeps its name in LiteLLM's config, `router-out` carries it and forwards to the address found; an https server by address refused; no usable address refused, saying why; nothing else looked up (FR-001 to FR-005)
- [x] T002 `ways_out::router_out` and `overlay`: the name kept, the address pinned at `sesh up`
- [x] T003 ADR 0080; ADR 0071's consequence; the architecture's way-out paragraph
- [ ] T004 Try a real https server on another machine (the operator)
