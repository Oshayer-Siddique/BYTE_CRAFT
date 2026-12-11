"use client";

import { useState } from "react";
import type { PlacementFont } from "./pdf-placement";
import { Icon } from "./studio-icon";

type WatermarkPlacement = { x: number; y: number; degrees: number; opacity: number };
type Color = [number, number, number];
type Effect = { kind: "text_watermark"; text: string; font: PlacementFont; size_points: number; color: Color; placement: WatermarkPlacement };
export type FinishAction = { kind: "finish"; ranges: string | null; effect: Effect };
export type FinishTool = "text-watermark";

export default function FinishEditor({ id, busy, run }: { id: FinishTool; busy: boolean; run: (action: FinishAction) => void }) {
  const [text, setText] = useState("");
  const [font, setFont] = useState<PlacementFont>("sans");
  const [size, setSize] = useState("36");
  const [color, setColor] = useState("#374151");
  const [ranges, setRanges] = useState("");
  const [x, setX] = useState("50");
  const [y, setY] = useState("50");
  const [rotation, setRotation] = useState("-35");
  const [opacity, setOpacity] = useState("30");
  const title = id === "text-watermark" ? "Text watermark" : "Page finishing";
  const range = ranges.trim();
  const validRanges = !range || /^\d+(?:\s*-\s*\d+)?(?:\s*,\s*\d+(?:\s*-\s*\d+)?)*$/.test(range);

  return <section className="editor-panel" aria-label={title}>
    <h2>{title}</h2>
    <form onSubmit={(event) => {
      event.preventDefault();
      if (busy || !validRanges || !text.trim()) return;
      const channel = (at: number) => Number.parseInt(color.slice(at, at + 2), 16);
      run({
        kind: "finish", ranges: range || null,
        effect: { kind: "text_watermark", text, font, size_points: Number(size), color: [channel(1), channel(3), channel(5)],
          placement: { x: Number(x) / 100, y: Number(y) / 100, degrees: Number(rotation), opacity: Number(opacity) / 100 } },
      });
    }}>
      <fieldset disabled={busy} className="editor-fields">
        <label className="placement-text">Watermark text<textarea rows={2} maxLength={1000} value={text} onChange={(event) => setText(event.target.value)} required /></label>
        <label>Font<select value={font} onChange={(event) => setFont(event.target.value as PlacementFont)}>
          <option value="sans">Sans serif</option><option value="serif">Serif</option><option value="mono">Monospace</option>
        </select></label>
        <label>Size (pt)<input type="number" min="6" max="144" step="any" value={size} onChange={(event) => setSize(event.target.value)} required /></label>
        <label>Color<input type="color" value={color} onChange={(event) => setColor(event.target.value)} /></label>
        <label>Opacity (%)<input type="number" min="1" max="100" value={opacity} onChange={(event) => setOpacity(event.target.value)} required /></label>
        <label>From left (%)<input type="number" min="0" max="100" step="any" value={x} onChange={(event) => setX(event.target.value)} required /></label>
        <label>From top (%)<input type="number" min="0" max="100" step="any" value={y} onChange={(event) => setY(event.target.value)} required /></label>
        <label>Rotation (°)<input type="number" min="-180" max="180" value={rotation} onChange={(event) => setRotation(event.target.value)} required /></label>
        <label>Pages<input value={ranges} onChange={(event) => setRanges(event.target.value)} placeholder="1, 3-5" /><small>Leave blank to use every page.</small></label>
      </fieldset>
      <div className="form-actions"><button className="primary" disabled={busy || !text.trim() || !validRanges} type="submit">Save PDF copy<Icon name="arrow" size={16} /></button></div>
    </form>
  </section>;
}
