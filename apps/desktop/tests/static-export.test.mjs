import assert from "node:assert/strict";
import { access, readFile } from "node:fs/promises";
import { test } from "node:test";

test("the desktop export contains the home page and its local JavaScript", async () => {
  const output = new URL("../frontend/out/", import.meta.url);
  const html = await readFile(new URL("index.html", output), "utf8");
  assert.match(html, /<title>ByteCraft<\/title>/);
  assert.match(html, /role="status"/);

  const scripts = [...html.matchAll(/<script[^>]+src="(\/_next\/[^"]+\.js)"/g)];
  assert.ok(scripts.length > 0, "the export must include its hydration scripts");
  await access(new URL("pdf-preview/pdf.worker.mjs", output));
  await access(new URL("pdf-preview/LICENSE", output));
  await Promise.all(scripts.map(([, path]) => access(new URL(path.slice(1), output))));
});
