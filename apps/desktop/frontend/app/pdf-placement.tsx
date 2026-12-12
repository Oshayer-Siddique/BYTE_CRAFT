"use client";

import { useEffect, useId, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import { PageCanvas, type Preview } from "./pdf-preview";
import type { PdfAction } from "./pdf-editor";
import { PageWorkspace } from "./pdf-workspace";
import { Icon } from "./studio-icon";

export type Position = { page: number; x: number; y: number; degrees: number };
export type PlacementFont = "sans" | "serif" | "mono";
const initialPosition: Position = { page: 1, x: 0.5, y: 0.5, degrees: 0 };
export const fonts: Record<PlacementFont, string> = { sans: "sans-serif", serif: "serif", mono: "monospace" };

function PositionField({ label, value, min, max, step = "any", change }: {
  label: string; value: number; min: number; max: number; step?: number | "any";
  change: (value: number, remember: boolean) => void;
}) {
  const [draft, setDraft] = useState<string | null>(null);
  const recorded = useRef(false);
  return <label>{label}<input type="number" min={min} max={max} step={step} value={draft ?? value} required
    onFocus={() => { recorded.current = false; }}
    onChange={(event) => {
      setDraft(event.target.value);
      const parsed = event.target.valueAsNumber;
      if (event.target.validity.valid && Number.isFinite(parsed) && parsed !== value) {
        change(parsed, !recorded.current);
        recorded.current = true;
      }
    }}
    onBlur={() => setDraft(null)} /></label>;
}

export function PlacementEditor({ preview, busy, position, setPosition, undo, settings, children }: {
  preview: Preview;
  busy: boolean;
  position: Position;
  setPosition: (next: Position, remember?: boolean) => void;
  undo: () => void;
  children: (pageWidth: number) => ReactNode;
  settings: ReactNode;
}) {
  const { pdf, error } = preview;
  const [geometry, setGeometry] = useState<{ page: number; width: number } | null>(null);
  const [failed, setFailed] = useState<number | null>(null);
  const { page } = position;
  const width = page === geometry?.page ? geometry.width : null;
  const dragging = useRef(false);
  const hint = useId();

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

  function nudge(event: KeyboardEvent<HTMLDivElement>) {
    if (busy || event.ctrlKey || event.metaKey || event.altKey) return;
    const distance = event.shiftKey ? 0.05 : 0.01;
    const x = event.key === "ArrowLeft" ? -distance : event.key === "ArrowRight" ? distance : 0;
    const y = event.key === "ArrowUp" ? -distance : event.key === "ArrowDown" ? distance : 0;
    if (!x && !y) return;
    event.preventDefault();
    const clamp = (value: number) => Math.min(1, Math.max(0, Math.round(value * 10000) / 10000));
    setPosition({ ...position, x: clamp(position.x + x), y: clamp(position.y + y) }, !event.repeat);
  }

  return <PageWorkspace pdf={pdf} page={page} busy={busy} onPage={(page) => setPosition({ ...position, page }, true)} settings={<>
    {settings}
    <fieldset disabled={busy} className="editor-fields placement-fields">
      <PositionField label="Page" value={page} min={1} max={pdf?.numPages ?? 4294967295} step={1}
        change={(page, remember) => setPosition({ ...position, page }, remember)} />
      <PositionField label="From left (%)" value={Math.round(position.x * 10000) / 100} min={0} max={100}
        change={(x, remember) => setPosition({ ...position, x: x / 100 }, remember)} />
      <PositionField label="From top (%)" value={Math.round(position.y * 10000) / 100} min={0} max={100}
        change={(y, remember) => setPosition({ ...position, y: y / 100 }, remember)} />
      <PositionField label="Rotation (°)" value={position.degrees} min={-180} max={180}
        change={(degrees, remember) => setPosition({ ...position, degrees }, remember)} />
    </fieldset>
    <button className="secondary small" type="button" disabled={busy} onClick={undo}>Undo position</button>
  </>}>
    {error || failed === page ? <p className="crop-help">{error || "Preview unavailable for this page."} You can still set the position below.</p>
      : pdf && width ? <div className="crop-stage">
        <p className="crop-help" id={hint}>Drag to place the item, or focus the preview and use arrow keys. Hold Shift to move 5% at a time.</p>
        <div className="crop-paper placement-paper">
          <PageCanvas key={page} pdf={pdf} page={page} width={460} height={490} />
          <div className="crop-surface" role="group" tabIndex={busy ? -1 : 0} aria-label="Placement preview" aria-describedby={hint} aria-disabled={busy}
            onKeyDown={nudge}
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
            }} aria-hidden="true">{children(width)}</div>
          </div>
        </div>
      </div> : <p className="crop-help">Loading page preview…</p>}
  </PageWorkspace>;
}

export function usePlacement(initial: Position = initialPosition) {
  const [position, update] = useState(initial);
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
      <PlacementEditor {...placement} preview={preview} busy={busy} settings={<>
      <fieldset disabled={busy} className="editor-fields">
        <label className="placement-text">Text<textarea rows={3} maxLength={2000} value={text} onChange={(event) => setText(event.target.value)} required /></label>
        <label>Font<select value={font} onChange={(event) => setFont(event.target.value as PlacementFont)}>
          <option value="sans">Sans serif</option><option value="serif">Serif</option><option value="mono">Monospace</option>
        </select></label>
        <label>Size (pt)<input type="number" min="6" max="144" step="any" value={size} onChange={(event) => setSize(event.target.value)} required /></label>
        <label>Color<input type="color" value={color} onChange={(event) => setColor(event.target.value)} /></label>
      </fieldset>
      <div className="form-actions"><button className="primary" type="submit" disabled={busy || !text.trim()}>Save PDF copy<Icon name="arrow" size={16} /></button></div>
      </>}>{(width) =>
        <span className="placed-text" style={{ fontFamily: fonts[font], fontSize: `${Number(size) / width * 100}cqw`, color }}>{text}</span>
      }</PlacementEditor>

    </form>
  </section>;
}
