import { test } from "node:test";
import assert from "node:assert/strict";
import { EmailMessage } from "../src/shims/email.js";
import { createMimeMessage } from "../src/shims/mimetext.js";
import { getVercelOidcToken } from "../src/shims/oidc.js";

test("the platform-only stubs refuse to work", async () => {
  assert.throws(() => new EmailMessage(), /email is not available/);
  assert.throws(() => createMimeMessage(), /email is not available/);
  await assert.rejects(getVercelOidcToken(), /no hosted model gateway/);
});
