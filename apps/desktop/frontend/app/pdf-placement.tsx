"use client";

import { useEffect, useRef, useState, type PointerEvent, type ReactNode } from "react";
import { PageCanvas, type Preview } from "./pdf-preview";
import type { PdfAction } from "./pdf-editor";
import { Icon } from "./studio-icon";

export type Position = { page: number; x: number; y: number; degrees: number };
export type PlacementFont = "sans" | "serif" | "mono";
const initialPosition: Position = { page: 1, x: 0.5, y: 0.5, degrees: 0 };
const fonts: Record<PlacementFont, string> = { sans: "sans-serif", serif: "serif", mono: "monospace" };

export function PlacementEditor({ preview, busy, position, setPosition, undo, children }: {
  preview: Preview;
  busy: boolean;
  position: Position;
  setPosition: (next: Position, remember?: boolean) => void;
  undo: () => void;
  children: (pageWidth: number) => ReactNode;
}) {
  const { pdf, error } = preview;
  const [geometry, setGeometry] = useState<{ page: number; width: number } | null>(null);
  const [failed, setFailed] = useState<number | null>(null);
  const { page } = position;
  const width = page === geometry?.page ? geometry.width : null;
  const dragging = useRef(false);

  useEffect(() => {
    if (!pdf) return;
    let live = true;
    void pdf.getPage(page).then((source) => {
      const { width } = source.getViewport({ scale: 1 });
      if (!Number.isFinite(width) || width <= 0) throw new Error("Invalid page size");
      if (live) setGeometry({ page, width });
    }).catch(() => { if (live) setFailed(page); });
    return () => { live = false; };
  }, [pdf, page]);

  function place(event: PointerEvent<HTMLDivElement>, remember: boolean) {
    const bounds = event.currentTarget.getBoundingClientRect();
    const clamp = (value: number) => Math.max(0, Math.min(1, value));
    setPosition({
      ...position,
      x: clamp((event.clientX - bounds.left) / bounds.width),
      y: clamp((event.clientY - bounds.top) / bounds.height),
    }, remember);
  }

  return <div className="placement-editor">
    {pdf && <div className="crop-toolbar">
      <button type="button" className="secondary small" disabled={busy || page <= 1} onClick={() => setPosition({ ...position, page: page - 1 }, true)}>Previous page</button>
      <span>Page {page} of {pdf.numPages}</span>
      <button type="button" className="secondary small" disabled={busy || page >= pdf.numPages} onClick={() => setPosition({ ...position, page: page + 1 }, true)}>Next page</button>
    </div>}
    {error || failed === page ? <p className="crop-help">{error || "Preview unavailable for this page."} You can still set the position below.</p>
      : pdf && width ? <div className="crop-stage">
        <p className="crop-help">Click or drag on the page to position the item.</p>
        <div className="crop-paper placement-paper">
          <PageCanvas key={page} pdf={pdf} page={page} width={460} height={490} />
          <div className="crop-surface" aria-hidden="true"
            onPointerDown={(event) => {
              if (busy || !event.isPrimary || event.button !== 0) return;
              dragging.current = true;
              event.currentTarget.setPointerCapture(event.pointerId);
              place(event, true);
            }}
            onPointerMove={(event) => { if (dragging.current && !busy) place(event, false); }}
            onLostPointerCapture={() => { dragging.current = false; }}>
            <div className="placed-item" style={{
              left: `${position.x * 100}%`, top: `${position.y * 100}%`,
              transform: `translate(-50%, -50%) rotate(${position.degrees}deg)`,
            }}>{children(width)}</div>
          </div>
        </div>
      </div> : <p className="crop-help">Loading page preview…</p>}
    <fieldset disabled={busy} className="editor-fields placement-fields">
      {!pdf && <label>Page<input type="number" min="1" max="4294967295" value={page}
        onChange={(event) => setPosition({ ...position, page: event.target.valueAsNumber || 1 }, true)} required /></label>}
      <label>From left (%)<input type="number" min="0" max="100" step="any" value={Math.round(position.x * 10000) / 100}
        onChange={(event) => setPosition({ ...position, x: event.target.valueAsNumber / 100 || 0 }, true)} required /></label>
      <label>From top (%)<input type="number" min="0" max="100" step="any" value={Math.round(position.y * 10000) / 100}
        onChange={(event) => setPosition({ ...position, y: event.target.valueAsNumber / 100 || 0 }, true)} required /></label>
      <label>Rotation (°)<input type="number" min="-180" max="180" value={position.degrees}
        onChange={(event) => setPosition({ ...position, degrees: event.target.valueAsNumber || 0 }, true)} required /></label>
    </fieldset>
    <button className="secondary small" type="button" disabled={busy} onClick={undo}>Undo position</button>
  </div>;
}

export function usePlacement() {
  const [position, update] = useState(initialPosition);
  const history = useRef<Position[]>([]);
  function setPosition(next: Position, remember = false) {
    if (remember) history.current = [...history.current.slice(-19), position];
    update(next);
  }
  function undo() {
    const previous = history.current.pop();
    if (previous) update(previous);
  }
  return { position, setPosition, undo };
}

export function TextPlacement({ preview, busy, run }: { preview: Preview; busy: boolean; run: (action: PdfAction) => void }) {
  const placement = usePlacement();
  const [text, setText] = useState("");
  const [font, setFont] = useState<PlacementFont>("sans");
  const [size, setSize] = useState("18");
  const [color, setColor] = useState("#111827");
  return <section className="editor-panel" aria-label="Text placement">
    <h2>Text placement</h2>
    <form onSubmit={(event) => {
      event.preventDefault();
      if (busy || !text.trim()) return;
      const channel = (index: number) => Number.parseInt(color.slice(index, index + 2), 16);
      run({
        kind: "add_text", position: placement.position, text, font, size_points: Number(size),
        color: [channel(1), channel(3), channel(5)],
      });
    }}>
      <fieldset disabled={busy} className="editor-fields">
        <label className="placement-text">Text<textarea rows={3} maxLength={2000} value={text} onChange={(event) => setText(event.target.value)} required /></label>
        <label>Font<select value={font} onChange={(event) => setFont(event.target.value as PlacementFont)}>
          <option value="sans">Sans serif</option><option value="serif">Serif</option><option value="mono">Monospace</option>
        </select></label>
        <label>Size (pt)<input type="number" min="6" max="144" step="any" value={size} onChange={(event) => setSize(event.target.value)} required /></label>
        <label>Color<input type="color" value={color} onChange={(event) => setColor(event.target.value)} /></label>
      </fieldset>
      <PlacementEditor {...placement} preview={preview} busy={busy}>{(width) =>
        <span className="placed-text" style={{ fontFamily: fonts[font], fontSize: `${Number(size) / width * 100}cqw`, color }}>{text}</span>
      }</PlacementEditor>
      <div className="form-actions"><button className="primary" type="submit" disabled={busy || !text.trim()}>Save PDF copy<Icon name="arrow" size={16} /></button></div>
    </form>
  </section>;
}
