"use client";

import { useEffect, useRef, useState, type PointerEvent } from "react";
import { PageCanvas, type Preview } from "./pdf-preview";

export const edges = ["left", "top", "right", "bottom"] as const;
export type Margins<T> = Record<typeof edges[number], T>;
type Point = { x: number; y: number };
type Size = { width: number; height: number };

export default function CropOptions({ margins, onMargins, preview, busy }: {
  margins: Margins<string>;
  onMargins: (margins: Margins<string>) => void;
  preview: Preview;
  busy: boolean;
}) {
  const [page, setPage] = useState(1);
  const [geometry, setGeometry] = useState<(Size & { page: number }) | null>(null);
  const [failed, setFailed] = useState<number | null>(null);
  const drag = useRef<Point | null>(null);
  const { pdf, error } = preview;
  const size = geometry?.page === page ? geometry : null;

  useEffect(() => {
    if (!pdf) return;
    let active = true;
    void pdf.getPage(page).then((source) => {
      const { width, height } = source.getViewport({ scale: 1 });
      if (!(width > 0 && height > 0 && Number.isFinite(width) && Number.isFinite(height))) throw new Error("Invalid page");
      if (active) setGeometry({ width, height, page });
    }).catch(() => { if (active) setFailed(page); });
    return () => { active = false; };
  }, [page, pdf]);

  function point(event: PointerEvent): Point {
    const bounds = event.currentTarget.getBoundingClientRect();
    const clamp = (value: number) => Math.max(0, Math.min(1, value));
    return { x: clamp((event.clientX - bounds.left) / bounds.width), y: clamp((event.clientY - bounds.top) / bounds.height) };
  }

  function draw(event: PointerEvent) {
    if (!drag.current || !size || busy || !event.currentTarget.hasPointerCapture(event.pointerId)) return;
    const end = point(event);
    const { x, y } = drag.current;
    if (Math.abs(x - end.x) < 0.01 || Math.abs(y - end.y) < 0.01) return;
    onMargins({
      left: (Math.min(x, end.x) * size.width).toFixed(2),
      top: (Math.min(y, end.y) * size.height).toFixed(2),
      right: ((1 - Math.max(x, end.x)) * size.width).toFixed(2),
      bottom: ((1 - Math.max(y, end.y)) * size.height).toFixed(2),
    });
  }

  const fits = !size || (Number(margins.left) + Number(margins.right) < size.width
    && Number(margins.top) + Number(margins.bottom) < size.height);

  return <div className="crop-options">
    <fieldset disabled={busy} className="editor-fields">
      {edges.map((edge) => <label key={edge}>{edge[0].toUpperCase() + edge.slice(1)} (pt)
        <input type="number" min="0" step="any" value={margins[edge]} required
          onChange={(event) => onMargins({ ...margins, [edge]: event.target.value })} />
      </label>)}
    </fieldset>
    <p className="crop-help">Cropping hides the edges. The content outside the crop stays in the PDF.</p>
    {pdf && <div className="crop-toolbar">
      <button type="button" className="secondary small" disabled={busy || page === 1} onClick={() => setPage(page - 1)}>Previous page</button>
      <span>Preview page {page} of {pdf.numPages}</span>
      <button type="button" className="secondary small" disabled={busy || page === pdf.numPages} onClick={() => setPage(page + 1)}>Next page</button>
    </div>}
    {error || failed === page ? <p className="crop-help">{error || "Preview unavailable for this page."} You can enter margins by hand.</p>
      : !pdf || !size ? <p className="crop-help">Loading crop preview…</p>
      : <div className="crop-stage">
        <p className="crop-help">Drag a rectangle to keep that area, or enter margins above.</p>
        <div className="crop-paper">
          <PageCanvas key={page} pdf={pdf} page={page} width={400} height={360} />
          <div aria-hidden="true" className="crop-surface"
            onPointerDown={(event) => {
              if (busy || !event.isPrimary || event.button !== 0) return;
              drag.current = point(event);
              event.currentTarget.setPointerCapture(event.pointerId);
            }}
            onPointerMove={draw} onPointerUp={draw} onLostPointerCapture={() => { drag.current = null; }}>
            {fits && <span className="crop-rectangle" style={{
              left: `${Number(margins.left) / size.width * 100}%`,
              top: `${Number(margins.top) / size.height * 100}%`,
              right: `${Number(margins.right) / size.width * 100}%`,
              bottom: `${Number(margins.bottom) / size.height * 100}%`,
            }} />}
          </div>
        </div>
        {!fits && <p className="crop-help">These margins are too large for the preview page.</p>}
      </div>}
  </div>;
}
