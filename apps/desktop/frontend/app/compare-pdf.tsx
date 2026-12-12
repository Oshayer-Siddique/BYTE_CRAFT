"use client";

import { useEffect, useState } from "react";
import { PageCanvas, usePdfPreview } from "./pdf-preview";
import type { PDFDocumentProxy } from "pdfjs-dist/types/src/display/api";

type Difference = "same" | "changed" | "added" | "removed";
type PageDiff = { number: number; difference: Difference };
const comparisonLimit = 200;

async function words(pdf: PDFDocumentProxy, page: number) {
  const content = await (await pdf.getPage(page)).getTextContent();
  let text = "";
  for (const item of content.items) {
    if ("str" in item) text += `${item.str} `;
    if (text.length >= 100_000) break;
  }
  return text.trim().split(/\s+/u).filter(Boolean);
}

async function pixels(pdf: PDFDocumentProxy, number: number) {
  const page = await pdf.getPage(number);
  const dimensions = page.getViewport({ scale: 1 });
  const viewport = page.getViewport({ scale: 128 / Math.max(dimensions.width, dimensions.height) });
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.ceil(viewport.width));
  canvas.height = Math.max(1, Math.ceil(viewport.height));
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) throw new Error("Page comparison requires a canvas.");
  await page.render({ canvas, viewport }).promise;
  return { width: canvas.width, height: canvas.height, data: context.getImageData(0, 0, canvas.width, canvas.height).data };
}

function textDiff(a: string[], b: string[]) {
  let start = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start++;
  let end = 0;
  while (a.length - end > start && b.length - end > start && a[a.length - end - 1] === b[b.length - end - 1]) end++;
  return { prefix: a.slice(Math.max(0, start - 12), start).join(" "),
    removed: a.slice(start, Math.min(a.length - end, start + 120)).join(" "),
    added: b.slice(start, Math.min(b.length - end, start + 120)).join(" "),
    suffix: a.slice(a.length - end, a.length - end + 12).join(" ") };
}

export default function ComparePdf({ revision, order, names }: { revision: number; order: number[]; names: string[] }) {
  const left = usePdfPreview(true, revision, order[0]);
  const right = usePdfPreview(true, revision, order[1]);
  const [page, setPage] = useState(1);
  const [jump, setJump] = useState("1");
  const [overview, setOverview] = useState<PageDiff[] | null>(null);
  const [text, setText] = useState<ReturnType<typeof textDiff> | null>(null);
  const [error, setError] = useState("");
  const leftPdf = left.pdf;
  const rightPdf = right.pdf;
  const total = Math.max(leftPdf?.numPages ?? 0, rightPdf?.numPages ?? 0);

  useEffect(() => {
    if (!leftPdf || !rightPdf) return;
    let active = true;
    async function scan(a: PDFDocumentProxy, b: PDFDocumentProxy) {
      const found: PageDiff[] = [];
      for (let number = 1; active && number <= Math.min(total, comparisonLimit); number++) {
        let difference: Difference = "same";
        if (number > a.numPages) difference = "added";
        else if (number > b.numPages) difference = "removed";
        else {
          const [aText, bText] = await Promise.all([words(a, number), words(b, number)]);
          if (!active) return;
          if (aText.join(" ") !== bText.join(" ")) difference = "changed";
          else {
            const [aPixels, bPixels] = await Promise.all([pixels(a, number), pixels(b, number)]);
            if (aPixels.width !== bPixels.width || aPixels.height !== bPixels.height
              || aPixels.data.some((value, index) => value !== bPixels.data[index])) difference = "changed";
          }
        }
        found.push({ number, difference });
      }
      if (active) setOverview(found);
    }
    void scan(leftPdf, rightPdf).catch((error: unknown) => { if (active) setError(String(error)); });
    return () => { active = false; };
  }, [leftPdf, rightPdf, total]);

  useEffect(() => {
    if (!leftPdf || !rightPdf || page > Math.min(leftPdf.numPages, rightPdf.numPages)) return;
    let active = true;
    void Promise.all([words(leftPdf, page), words(rightPdf, page)]).then(([a, b]) => {
      if (active) setText(textDiff(a, b));
    }).catch((error: unknown) => { if (active) setError(String(error)); });
    return () => { active = false; };
  }, [leftPdf, rightPdf, page]);

  function go(number: number) {
    if (!Number.isInteger(number) || number < 1 || number > total) { setJump(String(page)); return; }
    setJump(String(number));
    if (number === page) return;
    setText(null);
    setPage(number);
  }

  const changed = overview?.filter((entry) => entry.difference !== "same") ?? [];
  const failure = left.error || right.error || error;
  return <section className="editor-panel" aria-label="Compare PDFs">
    <h2>Compare versions</h2>
    {failure && <p className="error-box" role="alert">{failure}</p>}
    {!failure && (!leftPdf || !rightPdf) && <p role="status">Opening both PDFs…</p>}
    {leftPdf && rightPdf && <>
      <div className="crop-toolbar">
        <button className="secondary small" disabled={page <= 1} onClick={() => go(page - 1)}>Previous page</button>
        <form onSubmit={(event) => { event.preventDefault(); go(Number(jump)); }}>
          <label>Page <input aria-label="Comparison page number" type="number" min="1" max={total} value={jump}
            onChange={(event) => setJump(event.target.value)} onBlur={() => go(Number(jump))} /></label>
          <span> of {total}</span>
        </form>
        <button className="secondary small" disabled={page >= total} onClick={() => go(page + 1)}>Next page</button>
      </div>
      <div className="compare-pages">
        {[{ pdf: leftPdf, index: order[0], label: "Earlier" }, { pdf: rightPdf, index: order[1], label: "Later" }].map(({ pdf, index, label }, position) => (
          <div key={position}>
            <h3>{label} · {names[index]}</h3>
            {page <= pdf.numPages
              ? <PageCanvas key={page} pdf={pdf} page={page} width={380} height={460} />
              : <p className="crop-help">No page at this position.</p>}
          </div>
        ))}
      </div>
      <p className="crop-help">Pages are matched by position.</p>
      <div className="compare-changes" aria-live="polite">
        <p>{overview ? `${changed.length} changed ${changed.length === 1 ? "page" : "pages"}${total > comparisonLimit ? ` in the first ${comparisonLimit} pages` : ""}` : "Checking page differences…"}</p>
        {changed.length > 0 && <div className="compare-page-list">{changed.map((entry) => (
          <button className="secondary small" aria-current={entry.number === page ? "page" : undefined} key={entry.number}
            onClick={() => go(entry.number)}>{entry.number} · {entry.difference}</button>
        ))}</div>}
        {text && (text.removed || text.added) && <div className="compare-text">
          <p>{text.prefix} {text.removed && <del>{text.removed}</del>} {text.suffix}</p>
          <p>{text.prefix} {text.added && <ins>{text.added}</ins>} {text.suffix}</p>
        </div>}
      </div>
    </>}
  </section>;
}
