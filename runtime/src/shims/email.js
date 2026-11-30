// Standalone workerd has no `cloudflare:email`, which the Agents SDK's
// main entry imports. The runtime sends no mail (specs/019 research.md R6).
export class EmailMessage {
  constructor() {
    throw new Error("email is not available in sesh's agent runtime");
  }
}
