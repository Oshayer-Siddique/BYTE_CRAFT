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
    async function load() {
      if (!live) return;
      const [pdfjs, data] = await Promise.all([
        import("pdfjs-dist/legacy/build/pdf.mjs"),
        request.paper ? invoke<ArrayBuffer>("preview_document_pdf", { paper: request.paper })
          : request.comparisonIndex === undefined
          ? invoke<ArrayBuffer>("preview_pdf")
          : invoke<ArrayBuffer>("preview_comparison_pdf", { index: request.comparisonIndex }),
      ]);
      if (!live) return;

      const assets = new URL("/pdf-preview/", window.location.href).href;
      pdfjs.GlobalWorkerOptions.workerSrc = `${assets}pdf.worker.mjs`;
      task = pdfjs.getDocument({
        data: new Uint8Array(data),
        cMapUrl: `${assets}cmaps/`,
        cMapPacked: true,
        standardFontDataUrl: `${assets}standard_fonts/`,
        wasmUrl: `${assets}wasm/`,
        useWasm: false,
        enableXfa: false,
        maxImageSize: 16_000_000,
      });
      const pdf = await task.promise;
      if (!live) return;
      if (pdf.numPages < 1 || pdf.numPages > MAX_PREVIEW_PAGES) {
        throw new Error("Preview supports documents with 1 to 1,000 pages.");
      }

      setLoaded({ pdf, error: "", request });
    }
    void Promise.resolve().then(load).catch((error: unknown) => {
      if (live) setLoaded({ pdf: null, error: error instanceof Error ? error.message : String(error), request });
      if (task) void task.destroy().catch(() => {});
    });
    return () => {
      live = false;
      if (task) void task.destroy().catch(() => {});
    };
  }, [request]);
  return loaded?.request === request ? loaded : loading;
}

export function PageCanvas({ pdf, page, width = 136, height = 172, overlay }: { pdf: PDFDocumentProxy; page: number; width?: number; height?: number; overlay?: ReactNode }) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [status, setStatus] = useState<"loading" | "ready" | "failed">("loading");
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    let live = true;
    let task: RenderTask | undefined;
    void pdf.getPage(page).then(async (source) => {
      if (!live) return;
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
    }).catch(() => { if (live) setStatus("failed"); });
    return () => { live = false; task?.cancel(); };
  }, [pdf, page, width, height]);
  const view = <canvas ref={canvasRef} aria-label={`Preview of page ${page}`} hidden={status !== "ready"} />;
  return <>{overlay ? <div className="reader-render" hidden={status !== "ready"}>{view}{overlay}</div> : view}
    {status !== "ready" && <span className="thumb-placeholder">{status === "failed" ? "Preview unavailable" : "Loading page…"}</span>}</>;
}
