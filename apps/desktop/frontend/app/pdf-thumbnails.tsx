"use client";

import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import type {
  PDFDocumentLoadingTask,
  PDFDocumentProxy,
  RenderTask,
} from "pdfjs-dist/types/src/display/api";

const PAGE_GROUP_SIZE = 8;
const MAX_PREVIEW_PAGES = 1000;

type Props = {
  busy: boolean;
  onSave: (order: number[]) => void;
  onClose: () => void;
};

function Thumbnail({ pdf, page }: { pdf: PDFDocumentProxy; page: number }) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [preview, setPreview] = useState<"loading" | "ready" | "failed">("loading");

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;

    let live = true;
    let task: RenderTask | undefined;
    void pdf.getPage(page).then(async (source) => {
      if (!live) return;
      const size = source.getViewport({ scale: 1 });
      if (!(size.width > 0 && size.height > 0)) throw new Error("Invalid page geometry");
      const viewport = source.getViewport({ scale: Math.min(136 / size.width, 172 / size.height) });
      canvas.width = Math.max(1, Math.ceil(viewport.width));
      canvas.height = Math.max(1, Math.ceil(viewport.height));
      task = source.render({ canvas, viewport });
      await task.promise;
      if (live) setPreview("ready");
    }).catch(() => {
      if (live) setPreview("failed");
    });
    return () => {
      live = false;
      task?.cancel();
    };
  }, [pdf, page]);

  return (
    <div className="grid h-44 place-items-center rounded bg-slate-900">
      <canvas ref={canvasRef} aria-label={`Preview of page ${page}`} hidden={preview !== "ready"} />
      {preview !== "ready" && (
        <span className="px-2 text-center text-xs text-slate-300">
          {preview === "failed" ? "Preview unavailable" : "Loading page…"}
        </span>
      )}
    </div>
  );
}

export default function PdfThumbnails({ busy, onSave, onClose }: Props) {
  const [preview, setPreview] = useState<{ pdf: PDFDocumentProxy; order: number[] } | null>(null);
  const [group, setGroup] = useState(0);
  const [error, setError] = useState("");
  const dragged = useRef<number | null>(null);
  const start = group * PAGE_GROUP_SIZE;

  useEffect(() => {
    let live = true;
    let task: PDFDocumentLoadingTask | undefined;

    async function load() {
      const [pdfjs, data] = await Promise.all([
        import("pdfjs-dist/legacy/build/pdf.mjs"),
        invoke<ArrayBuffer>("preview_pdf"),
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
        throw new Error("Thumbnail preview supports up to 1,000 pages. You can still reorder by page number.");
      }

      setPreview({ pdf, order: Array.from({ length: pdf.numPages }, (_, index) => index + 1) });
    }

    void load().catch((error: unknown) => {
      if (live) setError(error instanceof Error ? error.message : String(error));
    });
    return () => {
      live = false;
      if (task) void task.destroy().catch(() => {});
    };
  }, []);

  function move(from: number, to: number) {
    setPreview((current) => {
      if (!current || from === to || from < 0 || to < 0 || from >= current.order.length || to >= current.order.length) {
        return current;
      }
      const order = [...current.order];
      const [page] = order.splice(from, 1);
      order.splice(to, 0, page);
      return { ...current, order };
    });
  }

  const action = "rounded border border-emerald-200/30 px-2 py-1 text-sm text-emerald-100 hover:bg-emerald-100/10 disabled:opacity-40";

  return (
    <section aria-label="PDF thumbnail order" className="space-y-4 rounded-xl border border-emerald-200/20 p-4">
      <div className="flex flex-wrap items-center gap-3">
        <button className={action} onClick={onClose} disabled={busy}>Close thumbnails</button>
        {preview && (
          <button className={action} onClick={() => onSave(preview.order)} disabled={busy}>
            Save thumbnail order
          </button>
        )}
      </div>
      {error ? <p role="alert" className="text-sm text-red-300">{error}</p> : !preview ? (
        <p role="status" className="text-sm">Loading PDF thumbnails…</p>
      ) : (
        <>
          <ol className="grid grid-cols-2 gap-3 sm:grid-cols-4" start={start + 1}>
            {preview.order.slice(start, start + PAGE_GROUP_SIZE).map((page, offset) => {
              const position = start + offset;
              return (
                <li key={page} data-page={page} className="rounded-lg border border-emerald-200/15 p-2">
                  <div
                    draggable={!busy}
                    className="cursor-grab"
                    onDragStart={(event) => {
                      dragged.current = position;
                      event.dataTransfer.effectAllowed = "move";
                      event.dataTransfer.setData("text/plain", String(page));
                    }}
                    onDragEnd={() => { dragged.current = null; }}
                    onDragOver={(event) => { if (!busy && dragged.current !== null) event.preventDefault(); }}
                    onDrop={(event) => {
                      if (dragged.current === null || busy) return;
                      event.preventDefault();
                      move(dragged.current, position);
                      dragged.current = null;
                    }}
                  >
                    <Thumbnail pdf={preview.pdf} page={page} />
                    <div className="my-2 text-sm">Page {page}</div>
                  </div>
                  <div className="flex flex-wrap gap-1">
                    <button className={action} onClick={() => move(position, position - 1)} disabled={busy || position === 0} aria-label={`Move page ${page} earlier`}>Earlier</button>
                    <button className={action} onClick={() => move(position, position + 1)} disabled={busy || position === preview.order.length - 1} aria-label={`Move page ${page} later`}>Later</button>
                  </div>
                </li>
              );
            })}
          </ol>
          {preview.order.length > PAGE_GROUP_SIZE && (
            <div className="flex items-center gap-3 text-sm">
              <button className={action} onClick={() => setGroup(group - 1)} disabled={busy || group === 0}>Previous thumbnails</button>
              <span>{start + 1}–{Math.min(start + PAGE_GROUP_SIZE, preview.order.length)} of {preview.order.length}</span>
              <button className={action} onClick={() => setGroup(group + 1)} disabled={busy || start + PAGE_GROUP_SIZE >= preview.order.length}>Next thumbnails</button>
            </div>
          )}
        </>
      )}
    </section>
  );
}
