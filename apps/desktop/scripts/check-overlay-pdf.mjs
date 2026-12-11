import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { createCanvas } from "@napi-rs/canvas";
import { getDocument, Util } from "pdfjs-dist/legacy/build/pdf.mjs";

const directory = process.argv[2];
assert(directory, "Pass the directory containing the PDF placement test outputs.");

async function inspect(name, readPage, pages = 1, number = 1) {
  const data = new Uint8Array(await readFile(join(directory, name)));
  const fontPath = new URL("../node_modules/pdfjs-dist/standard_fonts/", import.meta.url);
  const task = getDocument({ data, useSystemFonts: false, standardFontDataUrl: fileURLToPath(fontPath).replaceAll("\\", "/") });
  try {
    const doc = await task.promise;
    assert.equal(doc.numPages, pages);
    return await readPage(await doc.getPage(number));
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


const unchanged = await inspect("overlay-image.pdf", readText, 2, 1);
assert.equal(unchanged.items[0].str, "Untouched first page");
await inspect("overlay-image.pdf", async (page) => {
  const viewport = page.getViewport({ scale: 1 });
  const canvas = createCanvas(viewport.width, viewport.height);
  const context = canvas.getContext("2d");
  await page.render({ canvasContext: context, viewport }).promise;
  const pixel = (x, y) => [...context.getImageData(x, y, 1, 1).data];
  const [r, g, b] = pixel(110, 150);
  assert(r > 200 && g < 70 && b < 70, "Opaque image pixels must appear at the chosen position");
  assert.deepEqual(pixel(150, 150), [255, 255, 255, 255], "Transparent image pixels must leave page unchanged");
  assert.deepEqual(pixel(65, 150), [255, 255, 255, 255], "Image should stay within its intended width");
  assert.match((await readText(page)).items[0].str, /Original content/);
}, 2, 2);
console.log("Verified the image position, size, transparency, and original page text.");
