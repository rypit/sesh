// Builds the runtime's three workers into dist/ (specs/019 research.md
// R5, R6): the platform-only imports standalone workerd lacks are aliased
// to stubs, and the build fails if any optional SDK module got in.
import * as esbuild from "esbuild";
import { forbiddenInputs } from "./guard.mjs";

const common = {
  bundle: true,
  format: "esm",
  platform: "neutral",
  mainFields: ["module", "main"],
  conditions: ["workerd", "worker", "import"],
  external: ["cloudflare:workers", "node:*"],
  alias: {
    "cloudflare:email": "./src/shims/email.js",
    mimetext: "./src/shims/mimetext.js",
    "@vercel/oidc": "./src/shims/oidc.js",
  },
  metafile: true,
  logLevel: "warning",
};

let bad = [];
for (const name of ["ingress", "agent", "egress"]) {
  const r = await esbuild.build({ ...common, entryPoints: [`src/${name}.js`], outfile: `dist/${name}.js` });
  bad = bad.concat(forbiddenInputs(r.metafile));
}
if (bad.length) {
  console.error(`the runtime's bundle has optional SDK modules it may not use:\n  ${[...new Set(bad)].join("\n  ")}`);
  process.exit(1);
}
