"use client";

import { useRef, useState, type PointerEvent } from "react";
import { formats, type Format, type ImageRequest, type Preview } from "./image-types";

type EditorProps = { preview: Preview; busy: boolean; run: (request: ImageRequest) => void };
type Rect = { x: number; y: number; width: number; height: number };
const cropFields = [["x", "Left"], ["y", "Top"], ["width", "Width"], ["height", "Height"]] as const;

export function OutputFormat({ format, setFormat }: { format: Format; setFormat: (value: Format) => void }) {
  return <label>Output format<select value={format} onChange={(event) => setFormat(event.target.value as Format)}>
    {formats.map((option) => <option key={option.id} value={option.id}>{option.name}</option>)}
  </select></label>;
}

export function CropEditor({ preview, busy, run }: EditorProps) {
  const full = { x: 0, y: 0, width: preview.width, height: preview.height };
  const [rect, setRect] = useState<Rect>(full);
  const [format, setFormat] = useState<Format>("png");
  const [ratio, setRatio] = useState("free");
  const anchor = useRef<{ x: number; y: number } | null>(null);
  const valid = rect.width > 0 && rect.height > 0 && rect.x >= 0 && rect.y >= 0
    && rect.x + rect.width <= preview.width && rect.y + rect.height <= preview.height;

  function point(event: PointerEvent<HTMLDivElement>) {
    const box = event.currentTarget.getBoundingClientRect();
    const bound = (part: number) => Math.min(1, Math.max(0, part));
    return {
      x: Math.round(bound((event.clientX - box.left) / box.width) * full.width),
      y: Math.round(bound((event.clientY - box.top) / box.height) * full.height),
    };
  }

  function preset(value: string) {
    setRatio(value);
    if (value === "free") return;
    const aspect = Number(value);
    const width = Math.max(1, Math.round(Math.min(full.width, full.height * aspect)));
    const height = Math.max(1, Math.round(Math.min(full.height, full.width / aspect)));
    setRect({ x: Math.floor((full.width - width) / 2), y: Math.floor((full.height - height) / 2), width, height });
  }

  return <form className="image-workspace" onSubmit={(event) => {
    event.preventDefault();
    if (valid && !busy) run({ kind: "crop", format, ...rect });
  }}>
    <figure className="image-preview">
      <div className="image-interactive">
        {/* eslint-disable-next-line @next/next/no-img-element -- bounded local source preview */}
        <img src={`data:image/png;base64,${preview.png}`} alt="Image to crop" draggable={false} />
        <div className="image-crop-surface" tabIndex={busy ? -1 : 0} role="group" aria-label="Crop preview"
          onPointerDown={(event) => {
            if (busy || event.button !== 0 || !event.isPrimary) return;
            anchor.current = point(event);
            event.currentTarget.setPointerCapture(event.pointerId);
          }}
          onPointerMove={(event) => {
            const from = anchor.current;
            if (!from) return;
            const to = point(event);
            setRatio("free");
            setRect({ x: Math.min(from.x, to.x, full.width - 1), y: Math.min(from.y, to.y, full.height - 1),
              width: Math.max(1, Math.abs(from.x - to.x)), height: Math.max(1, Math.abs(from.y - to.y)) });
          }}
          onLostPointerCapture={() => { anchor.current = null; }}
          onKeyDown={(event) => {
            if (busy || !valid || !["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].includes(event.key)) return;
            event.preventDefault();
            const step = event.shiftKey ? 10 : 1;
            const x = event.key === "ArrowLeft" ? -step : event.key === "ArrowRight" ? step : 0;
            const y = event.key === "ArrowUp" ? -step : event.key === "ArrowDown" ? step : 0;
            setRect({ ...rect, x: Math.max(0, Math.min(full.width - rect.width, rect.x + x)),
              y: Math.max(0, Math.min(full.height - rect.height, rect.y + y)) });
          }}>
          {valid && <div className="image-crop-rectangle" style={{
            left: `${rect.x / full.width * 100}%`, top: `${rect.y / full.height * 100}%`,
            width: `${rect.width / full.width * 100}%`, height: `${rect.height / full.height * 100}%`,
          }} />}
        </div>
      </div>
      <figcaption>Drag to select. Use the arrow keys to move the box.</figcaption>
    </figure>
    <div className="workspace-settings image-settings">
      <fieldset className="editor-fields image-coordinate-fields" disabled={busy}>
        <label>Aspect ratio<select value={ratio} onChange={(event) => preset(event.target.value)}>
          <option value="free">Free</option><option value="1">Square · 1:1</option><option value={4 / 3}>4:3</option><option value={16 / 9}>16:9</option>
        </select></label>
        {cropFields.map(([key, title]) => <label key={key}>{title} (px)<input type="number" min={key === "x" || key === "y" ? 0 : 1} required
          value={Number.isFinite(rect[key]) ? rect[key] : ""}
          onChange={(event) => { setRatio("free"); setRect({ ...rect, [key]: event.target.valueAsNumber }); }} /></label>)}
        <OutputFormat format={format} setFormat={setFormat} />
      </fieldset>
      {valid ? <p className="image-output-size">Output <strong>{rect.width} × {rect.height} px</strong></p>
        : <p className="page-review">The crop must fit inside the source image.</p>}
      <div className="image-tool-list">
        <button className="primary" disabled={!valid || busy}>Save cropped image</button>
        <button type="button" className="secondary" disabled={busy} onClick={() => { setRatio("free"); setRect(full); }}>Reset crop</button>
      </div>
    </div>
  </form>;
}
