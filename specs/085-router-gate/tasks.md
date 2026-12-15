# Tasks: Open WebUI's door to the router

- [x] T001 Tests first (gateway): media by address found anywhere in a body, inline passes; through the gate a picture by address is refused and never reaches the router, inline is sent on with only its key and type, the answer streamed; not-JSON and body-less POST refused (FR-001, FR-002)
- [x] T002 `gate.rs` and `sesh-gateway gate`
- [x] T003 Tests first (layout): Open WebUI and LiteLLM share no network; the gate reaches each (FR-003)
- [x] T004 `router-gate` in compose.yaml and the stub file; the layout, the doctor's and `sesh up`'s lists; the client map (principle VIII)
- [x] T005 Strict stack: Open WebUI can't reach LiteLLM; the gate refuses a picture by address (FR-004)
- [x] T006 ADR 0081; the architecture's network table and way-out list
- [ ] T007 `make stack-test` (CI)
