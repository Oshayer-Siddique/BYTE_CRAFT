import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { getDocument, Util } from "pdfjs-dist/legacy/build/pdf.mjs";

const directory = process.argv[2];
assert(directory, "Pass the directory containing the PDF placement test outputs.");

async function inspect(name, readPage) {
  const data = new Uint8Array(await readFile(join(directory, name)));
  const task = getDocument({ data, useSystemFonts: false });
  try {
    const doc = await task.promise;
    assert.equal(doc.numPages, 1);
    return await readPage(await doc.getPage(1));
  } finally {
    await task.destroy();
  }
}

function near(actual, expected, label, tolerance = 1) {
  assert(Math.abs(actual - expected) <= tolerance, `${label}: expected ${expected}, found ${actual}`);
}

async function readText(page) {
  const content = await page.getTextContent();
  return { page: page.getViewport({ scale: 1 }), items: content.items.filter((item) => item.str?.trim()) };
}

const original = await inspect("overlay-original.pdf", readText);
const placed = await inspect("overlay-text.pdf", readText);
assert.deepEqual(placed.page.viewBox, original.page.viewBox);
assert.equal(placed.page.rotation, original.page.rotation);
const origin = placed.items.find((item) => item.str === "Original content");
assert(origin, "Original text must still be selectable");
for (const [index, value] of origin.transform.entries()) {
  near(value, original.items[0].transform[index], "Original content position", 0.01);
}
const inserted = placed.items.find((item) => item.str.startsWith("Placed"));
assert.equal(placed.items.slice(1).map((item) => item.str).join(" "), "Placed <Name> & Élodie");
const [, , , , x, y] = Util.transform(placed.page.transform, inserted.transform);
const textWidth = placed.items.slice(1).reduce((sum, item) => sum + item.width, 0)
  + (placed.items.length - 2) * 3;
near((x + textWidth / 2) / placed.page.width, 0.5, "Text center horizontally", 0.05);
near(y / placed.page.height, 0.75, "Text baseline vertically", 0.05);
console.log("Verified text placement on a rotated cropped page and preservation of its original content.");
