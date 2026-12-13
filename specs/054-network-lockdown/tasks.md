# Tasks: Network lockdown

- [x] T001 Read Docker's documentation on internal networks, gateway modes, published ports and Docker Desktop; check each claim on a real engine (plan.md)
- [x] T002 Tests first: layout, every internal network isolated, Open WebUI and Infisical publish nothing, engine 28, forwarder
- [x] T003 `sesh-gateway forward`
- [x] T004 Layout table: `webui-front`, `infisical-front`, `webui-port`, `infisical-port`, `FORWARDERS`, `NO_WAY_OUT`
- [x] T005 Compose: `x-isolated` on every internal network (all files and the generated overlay); forwarders; Open WebUI and Infisical off their edge networks
- [x] T006 `MINIMUM_ENGINE` 28; `sesh up` refuses an older engine; the old-Docker hint
- [x] T007 `sesh doctor` lists the forwarders
- [x] T008 ADR 0052
- [ ] T009 Stack tests on a full stack (`make test-stack`): the forwarders' health, Open WebUI and Infisical reached through them, and a probe that they can reach neither the host nor outside
