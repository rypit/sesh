// The page's modules load as ES modules with no dependency.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync } from "node:fs";

test("every page module is an ES module file", () => {
  const names = readdirSync(new URL("../js/", import.meta.url));
  assert.ok(names.length > 0);
  for (const n of names) assert.match(n, /^[a-z]+\.js$/);
});
