import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { getDocument } from "pdfjs-dist/legacy/build/pdf.mjs";

const directory = process.argv[2];
assert(directory, "Pass the directory containing the document integration test PDFs.");

async function readPages(name) {
  const data = new Uint8Array(await readFile(join(directory, name)));
  const task = getDocument({ data, useSystemFonts: false });
  const document = await task.promise;
  try {
    const pages = [];
    for (let number = 1; number <= document.numPages; number++) {
      const page = await document.getPage(number);
      const content = await page.getTextContent();
      const items = content.items.filter((item) => "str" in item && item.str.trim());
      const text = items.map((item) => item.str.trim()).join(" ");
      const [, , right, top] = page.view;
      for (const { str, width, transform: [, , , , x, y] } of items) {
        assert(x >= 0 && x + width <= right + 1, `${name}, page ${number}: horizontal clipping of ${str}`);
        assert(y >= 0 && y <= top, `${name}, page ${number}: vertical clipping of ${str}`);
      }
      pages.push(text);
    }
    return pages;
  } finally {
    await task.destroy();
  }
}

const pages = await readPages("wide.pdf");
assert.match(pages[0], /SummaryPortrait/);
assert.match(pages.at(-1), /FinalPortrait/);
for (let row = 1; row <= 85; row++) {
  const rowId = String(row).padStart(2, "0");
  const matches = pages.filter((text) => text.includes(`Row${rowId}Col`));
  assert.equal(matches.length, 1, `Row ${rowId} must appear on exactly one page`);
  for (let col = 1; col <= 14; col++) {
    assert(matches[0].includes(`Row${rowId}Col${String(col).padStart(2, "0")}`));
  }
}
for (const text of pages.filter((text) => /Row\d{2}Col/.test(text))) {
  assert.match(text, /Column01 Header/);
  assert.match(text, /Column14 Header/);
}
const mermaidPages = pages.filter((text) => /Step\d{2}/.test(text));
assert.equal(mermaidPages.length, 1, "The entire Mermaid chart needs to be on one page");
for (let step = 1; step <= 11; step++) {
  assert(mermaidPages[0].includes(`Step${String(step).padStart(2, "0")}`));
}

const chart = await readPages("chart.pdf");
const svg = chart.find((text) => text.includes("SvgChartLeft"));
assert(svg, "The SVG chart must be rendered");
for (const part of ["SvgChartRight", "ChartCaption"]) assert(svg.includes(part));
const html = chart.join(" ");
assert.doesNotMatch(html, /ScriptRan|HandlerRan|LocalGraphic/);

const plain = (await readPages("plain.pdf")).join(" ");
assert.match(plain, /Plain start <literal> & end/);
assert.match(plain, /FinalText/);
console.log("Verified all table cells and repeated headers, complete Mermaid and SVG charts, and wrapped TXT.");
