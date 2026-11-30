// The bundle guard (specs/019 research.md R5): none of the Agents SDK's
// optional tool modules may be in the runtime's bundle. The build fails,
// naming each one, if a module under one of these paths was bundled.

export const FORBIDDEN = [
  "browser",
  "webfetch",
  "websearch",
  "skills",
  "harness",
  "chat-sdk",
  "experimental",
  "voice",
  "x402",
  "codemode",
];
// Not listed: `email.js` and `email-send.js`, which the SDK's main entry
// imports unconditionally; their `cloudflare:email` is a stub that throws.

/** The forbidden `agents` modules in an esbuild metafile's inputs. */
export function forbiddenInputs(metafile) {
  const bad = [];
  for (const path of Object.keys(metafile?.inputs ?? {})) {
    const m = /node_modules\/agents\/dist\/(.+)$/.exec(path);
    if (!m) continue;
    const file = m[1];
    if (FORBIDDEN.some((f) => file === `${f}.js` || file.startsWith(`${f}/`) || file.startsWith(`${f}-`))) {
      bad.push(file);
    }
  }
  return bad;
}
