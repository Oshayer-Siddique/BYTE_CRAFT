"use client";

import { invoke, isTauri } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import PdfThumbnails from "./pdf-thumbnails";

const PAPER_SIZES = {
  A3: [841.89, 1190.55],
  A4: [595.28, 841.89],
  A5: [419.53, 595.28],
  Letter: [612, 792],
  Legal: [612, 1008],
} as const;

type PaperSize = keyof typeof PAPER_SIZES | "custom";

type PdfAction =
  | { kind: "merge"; order: number[] }
  | { kind: "extract"; ranges: string }
  | { kind: "remove"; ranges: string }
  | { kind: "reorder"; order: string }
  | { kind: "duplicate"; ranges: string; after: number }
  | { kind: "insert"; order: number[]; ranges: string | null; after: number }
  | { kind: "insert_blank"; page: number; before: boolean; width_points: number; height_points: number; count: number }
  | { kind: "reverse"; range: string | null }
  | { kind: "rotate"; degrees: number; ranges: string | null }
  | { kind: "split_every"; pages: number }
  | { kind: "split_ranges"; ranges: string }
  | { kind: "compress" };
type PdfResult =
  | { kind: "saved"; path: string; pages: number; saved_bytes: number | null }
  | { kind: "split"; path: string; parts: number }
  | { kind: "no_savings" };
type Activity = "idle" | "selecting" | "processing";

export default function Home() {
  const [desktop, setDesktop] = useState(false);
  const [activity, setActivity] = useState<Activity>("idle");
  const [running, setRunning] = useState(false);
  const [cancelling, setCancelling] = useState(false);
  const [files, setFiles] = useState<string[]>([]);
  const [order, setOrder] = useState<number[]>([]);
  const [ranges, setRanges] = useState("");
  const [pageOrder, setPageOrder] = useState("");
  const [showThumbnails, setShowThumbnails] = useState(false);
  const [rotation, setRotation] = useState(90);
  const [insertionPoint, setInsertionPoint] = useState("0");
  const [insertRanges, setInsertRanges] = useState("");
  const [paper, setPaper] = useState<PaperSize>("A4");
  const [landscape, setLandscape] = useState(false);
  const [customWidth, setCustomWidth] = useState("");
  const [customHeight, setCustomHeight] = useState("");
  const [blankCount, setBlankCount] = useState("1");
  const [blankAnchor, setBlankAnchor] = useState("1");
  const [blankBefore, setBlankBefore] = useState(true);
  const [pagesPerFile, setPagesPerFile] = useState("1");
  const [result, setResult] = useState<PdfResult | null>(null);
  const [error, setError] = useState("");
  const busy = activity !== "idle";
  const afterPage = Number(insertionPoint);
  const validInsertionPoint = insertionPoint !== "" && Number.isInteger(afterPage) && afterPage >= 0 && afterPage <= 0xffffffff;
  const dimensions = paper === "custom" ? [Number(customWidth), Number(customHeight)] : PAPER_SIZES[paper];
  const shorter = Math.min(...dimensions);
  const longer = Math.max(...dimensions);
  const blankPage = Number(blankAnchor);
  const blankPages = Number(blankCount);
  const validBlankPage = shorter >= 3 && longer <= 14400
    && Number.isInteger(blankPage) && blankPage >= 1 && blankPage <= 0xffffffff
    && Number.isInteger(blankPages) && blankPages >= 1 && blankPages <= 65535;
  const splitSize = Number(pagesPerFile);
  const validSplitSize = Number.isInteger(splitSize) && splitSize > 0 && splitSize <= 0xffffffff;

  useEffect(() => {
    void Promise.resolve().then(() => setDesktop(isTauri()));
  }, []);

  useEffect(() => {
    if (activity !== "processing") return;
    let active = true;
    const interval = window.setInterval(() => {
      void invoke<boolean>("pdf_is_running").then(
        (value) => { if (active) setRunning(value); },
        () => { if (active) setRunning(false); },
      );
    }, 250);
    return () => {
      active = false;
      window.clearInterval(interval);
    };
  }, [activity]);

  async function selectFiles() {
    setActivity("selecting");
    setError("");
    try {
      const selection = await invoke<string[] | null>("pick_pdfs");
      if (selection) {
        setFiles(selection);
        setOrder(selection.map((_, index) => index));
        setRanges("");
        setPageOrder("");
        setShowThumbnails(false);
        setRotation(90);
        setInsertionPoint("0");
        setInsertRanges("");
        setBlankAnchor("1");
        setPagesPerFile("1");
        setResult(null);
      }
    } catch (error) {
      setError(String(error));
    } finally {
      setActivity("idle");
    }
  }

  function move(position: number, offset: number) {
    setOrder((previous) => {
      const next = [...previous];
      const target = position + offset;
      if (target < 0 || target >= next.length) return previous;
      [next[position], next[target]] = [next[target], next[position]];
      return next;
    });
  }

  async function processPdf(action: PdfAction) {
    setActivity("processing");
    setResult(null);
    setError("");
    try {
      setResult(await invoke<PdfResult | null>("run_pdf", { action }));
    } catch (error) {
      setError(String(error));
    } finally {
      setRunning(false);
      setCancelling(false);
      setActivity("idle");
    }
  }

  async function cancel() {
    try {
      setCancelling(await invoke<boolean>("cancel_pdf"));
    } catch (error) {
      setError(String(error));
    }
  }

  const button = "rounded-lg border border-emerald-200/30 px-4 py-2 text-sm font-medium text-emerald-100 hover:bg-emerald-100/10 disabled:opacity-40";
  const status = activity === "selecting"
    ? "Choose PDF files."
    : activity === "processing"
      ? cancelling ? "Cancelling PDF job…" : running ? "Processing PDF…" : "Choose an output location."
      : result?.kind === "no_savings" ? "No size savings found. The original is unchanged."
        : result?.kind === "split" ? `Saved ${result.parts} PDF ${result.parts === 1 ? "file" : "files"}.`
          : result?.kind === "saved" ? `Saved ${result.pages} ${result.pages === 1 ? "page" : "pages"}.`
        : desktop ? "" : "Open the desktop app to work with local files.";

  return (
    <main className="mx-auto max-w-4xl px-6 py-16">
      <header className="border-t border-emerald-300/40 pt-10">
        <h1 className="text-6xl font-semibold tracking-tight sm:text-7xl">ByteCraft</h1>
        <p className="mt-4 text-lg text-slate-300">Organize and compress PDFs locally.</p>
      </header>
      <section className="mt-10 space-y-5" aria-label="PDF workspace">
        <button className={button} disabled={!desktop || busy} onClick={selectFiles}>Choose PDFs</button>
        {order.length > 0 && (
          <ol className="divide-y divide-emerald-200/15 rounded-xl border border-emerald-200/15">
            {order.map((file, position) => (
              <li key={file} className="flex items-center justify-between gap-4 px-4 py-3">
                <span className="min-w-0 truncate" title={files[file]}>{files[file]}</span>
                {order.length > 1 && (
                  <div className="flex shrink-0 gap-2">
                    <button className={button} disabled={busy || position === 0} onClick={() => move(position, -1)} aria-label={`Move ${files[file]} up`}>Up</button>
                    <button className={button} disabled={busy || position === order.length - 1} onClick={() => move(position, 1)} aria-label={`Move ${files[file]} down`}>Down</button>
                  </div>
                )}
              </li>
            ))}
          </ol>
        )}
        {order.length > 1 && (
          <button className={button} disabled={busy} onClick={() => processPdf({ kind: "merge", order })}>Merge PDFs</button>
        )}
        {order.length === 2 && (
          <div className="flex flex-wrap items-end gap-3">
            <label className="grid gap-2 text-sm">
              Pages from the second PDF (blank = all)
              <input className="rounded-lg border border-emerald-200/30 bg-transparent px-4 py-2" value={insertRanges} onChange={(event) => setInsertRanges(event.target.value)} placeholder="2-4" disabled={busy} />
            </label>
            <label className="grid gap-2 text-sm">
              Insert after page in the first PDF (0 = before page 1)
              <input className="w-36 rounded-lg border border-emerald-200/30 bg-transparent px-4 py-2" type="number" min="0" step="1" value={insertionPoint} onChange={(event) => setInsertionPoint(event.target.value)} disabled={busy} />
            </label>
            <button className={button} disabled={busy || !validInsertionPoint} onClick={() => processPdf({ kind: "insert", order, ranges: insertRanges.trim() || null, after: afterPage })}>Insert pages</button>
          </div>
        )}
        {order.length === 1 && (
          <>
            <div className="flex flex-wrap items-end gap-3">
              <label className="grid gap-2 text-sm">
                Page ranges
                <input className="rounded-lg border border-emerald-200/30 bg-transparent px-4 py-2" value={ranges} onChange={(event) => setRanges(event.target.value)} placeholder="1, 3-5" disabled={busy} />
              </label>
              <button className={button} disabled={busy || !ranges.trim()} onClick={() => processPdf({ kind: "extract", ranges })}>Extract pages</button>
              <button className={button} disabled={busy || !ranges.trim()} onClick={() => processPdf({ kind: "split_ranges", ranges })}>Split by ranges</button>
              <button className={button} disabled={busy || !ranges.trim()} onClick={() => processPdf({ kind: "remove", ranges })}>Remove pages</button>
            </div>
            <div className="flex flex-wrap items-end gap-3">
              <label className="grid gap-2 text-sm">
                Pages per split file
                <input className="w-36 rounded-lg border border-emerald-200/30 bg-transparent px-4 py-2" type="number" min="1" step="1" value={pagesPerFile} onChange={(event) => setPagesPerFile(event.target.value)} disabled={busy} />
              </label>
              <button className={button} disabled={busy || !validSplitSize} onClick={() => processPdf({ kind: "split_every", pages: splitSize })}>Split PDF</button>
              <button className={button} disabled={busy} onClick={() => processPdf({ kind: "compress" })}>Compress losslessly</button>
            </div>
            <div className="flex flex-wrap items-end gap-3">
              <label className="grid gap-2 text-sm">
                Full page order
                <input className="rounded-lg border border-emerald-200/30 bg-transparent px-4 py-2" value={pageOrder} onChange={(event) => setPageOrder(event.target.value)} placeholder="3, 1, 2" disabled={busy} />
              </label>
              <button className={button} disabled={busy || !pageOrder.trim()} onClick={() => processPdf({ kind: "reorder", order: pageOrder })}>Reorder pages</button>
              {!showThumbnails && <button className={button} disabled={busy} onClick={() => setShowThumbnails(true)}>Show thumbnails</button>}
              <button className={button} disabled={busy || !ranges.trim() || ranges.includes(",")} onClick={() => processPdf({ kind: "reverse", range: ranges })}>Reverse one range</button>
              <button className={button} disabled={busy} onClick={() => processPdf({ kind: "reverse", range: null })}>Reverse all pages</button>
            </div>
            {showThumbnails && (
              <PdfThumbnails
                busy={busy}
                onClose={() => setShowThumbnails(false)}
                onSave={(order) => processPdf({ kind: "reorder", order: order.join(", ") })}
              />
            )}
            <div className="flex flex-wrap items-end gap-3">
              <label className="grid gap-2 text-sm">
                Clockwise rotation
                <select className="rounded-lg border border-emerald-200/30 bg-transparent px-4 py-2" value={rotation} onChange={(event) => setRotation(Number(event.target.value))} disabled={busy}>
                  <option value={90}>90°</option>
                  <option value={180}>180°</option>
                  <option value={270}>270°</option>
                </select>
              </label>
              <button className={button} disabled={busy || !ranges.trim()} onClick={() => processPdf({ kind: "rotate", degrees: rotation, ranges })}>Rotate selected pages</button>
              <button className={button} disabled={busy} onClick={() => processPdf({ kind: "rotate", degrees: rotation, ranges: null })}>Rotate all pages</button>
            </div>
            <div className="flex flex-wrap items-end gap-3">
              <label className="grid gap-2 text-sm">
                Insert after page (0 = before page 1)
                <input className="w-36 rounded-lg border border-emerald-200/30 bg-transparent px-4 py-2" type="number" min="0" step="1" value={insertionPoint} onChange={(event) => setInsertionPoint(event.target.value)} disabled={busy} />
              </label>
              <button className={button} disabled={busy || !validInsertionPoint || !ranges.trim()} onClick={() => processPdf({ kind: "duplicate", ranges, after: afterPage })}>Duplicate selected pages</button>
            </div>
            <details className="rounded-lg border border-emerald-200/15 p-4">
              <summary className="cursor-pointer font-medium">Blank pages</summary>
              <div className="mt-4 flex flex-wrap items-end gap-3">
                <label className="grid gap-2 text-sm">
                  Position
                  <select className={button} value={blankBefore ? "before" : "after"} onChange={(event) => setBlankBefore(event.target.value === "before")} disabled={busy}>
                    <option value="before">Before page</option>
                    <option value="after">After page</option>
                  </select>
                </label>
                <label className="grid gap-2 text-sm">
                  Reference page
                  <input className={`${button} w-24`} type="number" min="1" step="1" value={blankAnchor} onChange={(event) => setBlankAnchor(event.target.value)} disabled={busy} />
                </label>
                <label className="grid gap-2 text-sm">
                  Blank page count
                  <input className={`${button} w-24`} type="number" min="1" step="1" value={blankCount} onChange={(event) => setBlankCount(event.target.value)} disabled={busy} />
                </label>
                <label className="grid gap-2 text-sm">
                  Page size
                  <select className={button} value={paper} onChange={(event) => setPaper(event.target.value as PaperSize)} disabled={busy}>
                    {Object.keys(PAPER_SIZES).map((size) => <option key={size} value={size}>{size}</option>)}
                    <option value="custom">Custom</option>
                  </select>
                </label>
                <label className="grid gap-2 text-sm">
                  Orientation
                  <select className={button} value={landscape ? "landscape" : "portrait"} onChange={(event) => setLandscape(event.target.value === "landscape")} disabled={busy}>
                    <option value="portrait">Portrait</option>
                    <option value="landscape">Landscape</option>
                  </select>
                </label>
                {paper === "custom" && (
                  <>
                    <label className="grid gap-2 text-sm">
                      Width (pt)
                      <input className={`${button} w-32`} type="number" min="3" max="14400" step="any" value={customWidth} onChange={(event) => setCustomWidth(event.target.value)} disabled={busy} />
                    </label>
                    <label className="grid gap-2 text-sm">
                      Height (pt)
                      <input className={`${button} w-32`} type="number" min="3" max="14400" step="any" value={customHeight} onChange={(event) => setCustomHeight(event.target.value)} disabled={busy} />
                    </label>
                  </>
                )}
                <button className={button} disabled={busy || !validBlankPage} onClick={() => processPdf({
                  kind: "insert_blank", page: blankPage, before: blankBefore, count: blankPages,
                  width_points: landscape ? longer : shorter, height_points: landscape ? shorter : longer,
                })}>Insert blank pages</button>
              </div>
            </details>
          </>
        )}
        {running && <button className={button} disabled={cancelling} onClick={cancel}>Cancel job</button>}
        <p role="status" className="text-sm text-emerald-200">{status}</p>
        {result?.kind === "split" && <p className="break-all text-sm text-slate-300">{result.path}</p>}
        {result?.kind === "saved" && (
          <div className="text-sm text-slate-300">
            <p className="break-all">{result.path}</p>
            {result.saved_bytes !== null && <p>Reduced by {result.saved_bytes.toLocaleString()} bytes.</p>}
          </div>
        )}
        {error && <p role="alert" className="text-sm text-red-300">{error}</p>}
      </section>
    </main>
  );
}
