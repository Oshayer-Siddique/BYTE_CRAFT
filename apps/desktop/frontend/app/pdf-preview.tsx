"use client";

import { invoke } from "@tauri-apps/api/core";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { PDFDocumentLoadingTask, PDFDocumentProxy, RenderTask } from "pdfjs-dist/types/src/display/api";

const MAX_PREVIEW_PAGES = 1000;
export type Preview = { pdf: PDFDocumentProxy | null; error: string };
const loading: Preview = { pdf: null, error: "" };

// Both inspection and thumbnail ordering share the document while either view is open.
export function usePdfPreview(enabled: boolean, revision: number, comparisonIndex?: number, paper?: "a4" | "letter"): Preview {
  const request = useMemo(() => ({ enabled, revision, comparisonIndex, paper }), [enabled, revision, comparisonIndex, paper]);
  const [loaded, setLoaded] = useState<(Preview & { request: typeof request }) | null>(null);
  useEffect(() => {
    if (!request.enabled) return;
    let live = true;
    let task: PDFDocumentLoadingTask | undefined;
    let fileId: number | undefined;
    function release() {
      if (fileId !== undefined) {
        void invoke("close_pdf_preview", { id: fileId }).catch(() => {});
        fileId = undefined;
      }
      if (task) {
        void task.destroy().catch(() => {});
        task = undefined;
      }
    }
    function fail(error: unknown) {
      if (live) setLoaded({ pdf: null, error: error instanceof Error ? error.message : String(error), request });
      live = false;
      release();
    }
    async function load() {
      if (!live) return;
      const pdfjs = await import("pdfjs-dist/legacy/build/pdf.mjs");
      if (!live) return;
      const assets = new URL("/pdf-preview/", window.location.href).href;
      pdfjs.GlobalWorkerOptions.workerSrc = `${assets}pdf.worker.mjs`;
      const options = {
        cMapUrl: `${assets}cmaps/`,
        cMapPacked: true,
        standardFontDataUrl: `${assets}standard_fonts/`,
        wasmUrl: `${assets}wasm/`,
        useWasm: false,
        enableXfa: false,
        maxImageSize: 16_000_000,
        canvasMaxAreaInBytes: 16 * 1024 * 1024,
      };
      if (request.paper) {
        const data = await invoke<ArrayBuffer>("preview_document_pdf", { paper: request.paper });
        if (!live) return;
        task = pdfjs.getDocument({ ...options, data: new Uint8Array(data) });
      } else {
        const { id, length } = await invoke<{ id: number; length: number }>("open_pdf_preview", { index: request.comparisonIndex });
        fileId = id;
        if (!live) { release(); return; }
        const transport = new pdfjs.PDFDataRangeTransport(length, null, true);
        transport.requestDataRange = (begin, end) => {
          async function read() {
            const bytes = new Uint8Array(end - begin);
            for (let at = begin; live && at < end; at += 1024 * 1024) {
              const chunk = await invoke<ArrayBuffer>("read_pdf_preview", { id, begin: at, end: Math.min(end, at + 1024 * 1024) });
              bytes.set(new Uint8Array(chunk), at - begin);
            }
            if (live) transport.onDataRange(begin, bytes);
          }
          void read().catch(fail);
        };
        task = pdfjs.getDocument({
          ...options,
          range: transport,
          rangeChunkSize: 256 * 1024,
          disableStream: true,
          disableAutoFetch: true,
        });
      }
      const pdf = await task.promise;
      if (!live) return;
      if (pdf.numPages < 1 || pdf.numPages > MAX_PREVIEW_PAGES) {
        throw new Error("Preview supports documents with 1 to 1,000 pages.");
      }
      setLoaded({ pdf, error: "", request });
    }
    void Promise.resolve().then(load).catch(fail);
    return () => {
      live = false;
      release();
      setLoaded(current => current?.request === request ? null : current);
    };
  }, [request]);
  return loaded?.request === request ? loaded : loading;
}

type PageRender = () => Promise<void>;
const renderQueues = new WeakMap<PDFDocumentProxy, { active: number; pages: PageRender[]; thumbnails: PageRender[] }>();

function queuePageRender(pdf: PDFDocumentProxy, priority: boolean, render: PageRender) {
  const queue = renderQueues.get(pdf) ?? { active: 0, pages: [], thumbnails: [] };
  renderQueues.set(pdf, queue);
  const pending = priority ? queue.pages : queue.thumbnails;
  pending.push(render);

  function drain() {
    while (queue.active < 2) {
      const next = queue.pages.shift() ?? queue.thumbnails.shift();
      if (!next) return;
      queue.active++;
      void next().finally(() => {
        queue.active--;
        drain();
      });
    }
  }
  // Batch effects from the same render so the active reader page can start first.
  queueMicrotask(drain);
  return () => {
    const index = pending.indexOf(render);
    if (index !== -1) pending.splice(index, 1);
  };
}

export function PageCanvas({ pdf, page, width = 136, height = 172, priority = false, overlay }: { pdf: PDFDocumentProxy; page: number; width?: number; height?: number; priority?: boolean; overlay?: ReactNode }) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [status, setStatus] = useState<"loading" | "ready" | "failed">("loading");
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    let live = true;
    let task: RenderTask | undefined;
    const dequeue = queuePageRender(pdf, priority, async () => {
      try {
        const source = await pdf.getPage(page);
        if (!live) return;
        try {
          const size = source.getViewport({ scale: 1 });
          if (!(size.width > 0 && size.height > 0)) throw new Error("Invalid page geometry");
          const fit = Math.min(width / size.width, height / size.height);
          const logical = source.getViewport({ scale: fit });
          const density = Math.min(window.devicePixelRatio || 1, 2, 3200 / Math.max(logical.width, logical.height),
            Math.sqrt(4_000_000 / (logical.width * logical.height)));
          const viewport = source.getViewport({ scale: fit * density });
          canvas.width = Math.max(1, Math.ceil(viewport.width));
          canvas.height = Math.max(1, Math.ceil(viewport.height));
          canvas.style.width = Math.max(1, Math.round(logical.width)) + "px";
          canvas.style.height = Math.max(1, Math.round(logical.height)) + "px";
          task = source.render({ canvas, viewport });
          await task.promise;
          if (live) setStatus("ready");
        } finally {
          // The visible bitmap no longer needs the page's decoded resources.
          source.cleanup();
        }
      } catch {
        if (live) setStatus("failed");
      }
    });
    return () => {
      live = false;
      dequeue();
      task?.cancel();
      // Release the backing store immediately even if the DOM node still exists.
      canvas.width = 0;
      canvas.height = 0;
    };
  }, [pdf, page, width, height, priority]);
  const view = <canvas ref={canvasRef} aria-label={`Preview of page ${page}`} hidden={status !== "ready"} />;
  return <>{overlay ? <div className="reader-render" hidden={status !== "ready"}>{view}{overlay}</div> : view}
    {status !== "ready" && <span className="thumb-placeholder">{status === "failed" ? "Preview unavailable" : "Loading page…"}</span>}</>;
}
