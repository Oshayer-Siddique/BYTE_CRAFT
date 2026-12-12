"use client";

import { useRef, useState, type PointerEvent } from "react";
import { PageWorkspace } from "./pdf-workspace";
import { PageCanvas, type Preview } from "./pdf-preview";

type Point = { x: number; y: number };
type Area = Point & { page: number; width: number; height: number };
export type RedactionAction = { kind: "redact"; areas: Area[] };

const edges = [["x", "From left (%)"], ["y", "From top (%)"], ["width", "Width (%)"], ["height", "Height (%)"]] as const;

function PreciseMark({ page, disabled, add }: { page: number; disabled: boolean; add: (area: Area) => void }) {
  const [values, setValues] = useState({ x: "10", y: "10", width: "20", height: "10" });
  const [error, setError] = useState("");
  return <form className="precise-redaction" aria-label="Enter redaction coordinates" onSubmit={(event) => {
    event.preventDefault();
    const x = Number(values.x);
    const y = Number(values.y);
    const width = Number(values.width);
    const height = Number(values.height);
    if (disabled || Object.values(values).some((value) => value === "")) return;
    if (x + width > 100.000001 || y + height > 100.000001) {
      setError("The rectangle must fit inside the page.");
      return;
    }
    add({ page, x: x / 100, y: y / 100, width: width / 100, height: height / 100 });
    setError("");
  }}>
    <fieldset disabled={disabled} className="editor-fields">
      <legend>Enter a mark on page {page}</legend>
      {edges.map(([key, label]) => <label key={key}>{label}<input value={values[key]}
        type="number" min={key === "width" || key === "height" ? 0.2 : 0} max="100" step="any" required
        onChange={(event) => { setValues((previous) => ({ ...previous, [key]: event.target.value })); setError(""); }}
      /></label>)}
    </fieldset>
    {error && <p className="error-box" role="alert">{error}</p>}
    <button type="submit" className="secondary small" disabled={disabled}>Add mark</button>
  </form>;
}

export default function RedactionEditor({ busy, preview, run }: { busy: boolean; preview: Preview; run: (action: RedactionAction) => void }) {
  const [page, setPage] = useState(1);
  const [areas, setAreas] = useState<Area[]>([]);
  const [selected, setSelected] = useState<number | null>(null);
  const [draft, setDraft] = useState<Area | null>(null);
  const start = useRef<Point | null>(null);
  const { pdf, error } = preview;

  function point(event: PointerEvent<HTMLDivElement>) {
    const bounds = event.currentTarget.getBoundingClientRect();
    const clamp = (value: number) => Math.min(1, Math.max(0, value));
    return { x: clamp((event.clientX - bounds.left) / bounds.width), y: clamp((event.clientY - bounds.top) / bounds.height) };
  }
  function rectangle(event: PointerEvent<HTMLDivElement>) {
    if (!start.current) return null;
    const a = start.current;
    const b = point(event);
    return { page, x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), width: Math.abs(a.x - b.x), height: Math.abs(a.y - b.y) };
  }

  function addMark(area: Area) {
    setAreas((previous) => previous.length >= 500 ? previous : [...previous, area]);
    setSelected(null);
  }

  function removeMark(index: number) {
    setAreas((previous) => previous.filter((_, position) => position !== index));
    setSelected(null);
  }

  return <section className="editor-panel" aria-label="Permanent redaction">
    <h2>Mark areas for redaction</h2>
    <p className="crop-help">The saved copy is rebuilt as image-only pages. Selectable text, links, form fields, attachments, and document metadata are removed from the copy.</p>
    {error ? <p className="error-box" role="alert">{error}</p> : !pdf ? <p role="status">Loading page preview…</p> : <>
      <PageWorkspace pdf={pdf} page={page} onPage={setPage} busy={busy} settings={<>
        <h3>Redaction marks</h3>
        <PreciseMark page={page} disabled={busy || areas.length >= 500} add={addMark} />
        {!areas.length && <p className="crop-help">Marks appear here as you add them.</p>}
        {areas.length > 0 && <ol className="redaction-list">
          {areas.map((area, index) => <li key={index}>
            <button type="button" className="secondary small" aria-pressed={index === selected} disabled={busy} onClick={() => {
              setPage(area.page);
              setSelected(index);
            }}>Page {area.page} · Mark {index + 1}</button>
            <button type="button" className="icon-button" aria-label={`Remove mark ${index + 1}`} disabled={busy} onClick={() => removeMark(index)}>×</button>
          </li>)}
        </ol>}
      <div className="form-actions">
        <button type="button" className="primary" disabled={busy || !areas.length} onClick={() => run({ kind: "redact", areas })}>Save redacted copy</button>
        <button type="button" className="secondary" disabled={busy || !areas.length} onClick={() => removeMark(areas.length - 1)}>Undo last mark</button>
        <span role="status">{areas.length} {areas.length === 1 ? "area" : "areas"} marked</span>
      </div>
      </>}>
      <div className="crop-stage">
        <p className="crop-help">Drag a box around each area to remove.</p>
        <div className="crop-paper">
          <PageCanvas key={page} pdf={pdf} page={page} width={620} height={520} />
          <div className="crop-surface" aria-hidden="true"
            onPointerDown={(event) => {
              if (busy || areas.length >= 500 || !event.isPrimary || event.button !== 0) return;
              start.current = point(event);
              event.currentTarget.setPointerCapture(event.pointerId);
            }}
            onPointerMove={(event) => { if (start.current) setDraft(rectangle(event)); }}
            onPointerUp={(event) => {
              const area = rectangle(event);
              if (area && area.width >= 0.002 && area.height >= 0.002) addMark(area);
              start.current = null;
              setDraft(null);
            }}
            onLostPointerCapture={() => { start.current = null; setDraft(null); }}>
            {[...areas, ...(draft ? [draft] : [])].map((area, index) => area.page === page &&
              <span key={index} className={`redaction-mark${index === selected ? " redaction-selected" : ""}`} style={{ left: `${area.x * 100}%`, top: `${area.y * 100}%`,
                width: `${area.width * 100}%`, height: `${area.height * 100}%` }} />)}
          </div>
        </div>
      </div>
      </PageWorkspace>
    </>}
  </section>;
}
