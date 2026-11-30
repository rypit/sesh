// The `ai` package's client for a hosted model gateway; sesh calls only
// its own model router (specs/019 R6, constitution VII).
export const getContext = () => ({});
export async function getVercelOidcToken() {
  throw new Error("no hosted model gateway in sesh's agent runtime");
}
