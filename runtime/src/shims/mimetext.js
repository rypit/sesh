// The Agents SDK's email helpers; the runtime sends no mail (specs/019 R6).
export function createMimeMessage() {
  throw new Error("email is not available in sesh's agent runtime");
}
