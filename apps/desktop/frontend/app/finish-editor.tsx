"use client";

import { useState } from "react";
import { acceptedTypes, readGraphic } from "./pdf-image-placement";
import { fonts, PlacementEditor, usePlacement, type PlacementFont } from "./pdf-placement";
import type { Preview } from "./pdf-preview";
import { AffectedPages } from "./page-review";
import { Icon } from "./studio-icon";

type WatermarkPlacement = { x: number; y: number; degrees: number; opacity: number };
type Alignment = "left" | "center" | "right";
type NumberFormat = "decimal" | "two_digit" | "roman_upper" | "roman_lower";
type Color = [number, number, number];
type Effect = { kind: "header_footer"; header: string; footer: string; header_align: Alignment; footer_align: Alignment; font: PlacementFont; size_points: number; margin_points: number }
  | { kind: "page_numbers"; start: number; format: NumberFormat; prefix: string; suffix: string; font: PlacementFont; size_points: number; alignment: Alignment; top: boolean; margin_points: number }
  | { kind: "image_watermark"; base64: string; width_fraction: number; placement: WatermarkPlacement }
  | { kind: "text_watermark"; text: string; font: PlacementFont; size_points: number; color: Color; placement: WatermarkPlacement };
export type FinishAction = { kind: "finish"; ranges: string | null; effect: Effect };
export type FinishTool = "text-watermark" | "image-watermark" | "page-numbers" | "header-footer";

export default function FinishEditor({ id, busy, run, preview }: { id: FinishTool; busy: boolean; preview: Preview; run: (action: FinishAction) => void }) {
  const headerMode = id === "header-footer";
  const numberMode = id === "page-numbers";
  const imageMode = id === "image-watermark";
  const [image, setImage] = useState<Awaited<ReturnType<typeof readGraphic>> | null>(null);
  const [width, setWidth] = useState("30");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [header, setHeader] = useState("");
  const [footer, setFooter] = useState("");
  const [footerAlign, setFooterAlign] = useState<Alignment>("center");
  const [start, setStart] = useState("1");
  const [numberFormat, setNumberFormat] = useState<NumberFormat>("decimal");
  const [prefix, setPrefix] = useState("");
  const [suffix, setSuffix] = useState("");
  const [top, setTop] = useState(false);
  const [alignment, setAlignment] = useState<Alignment>("center");
  const [margin, setMargin] = useState("24");
  const [text, setText] = useState("");
  const [font, setFont] = useState<PlacementFont>("sans");
  const [size, setSize] = useState(numberMode || headerMode ? "12" : "36");
  const [color, setColor] = useState("#374151");
  const [ranges, setRanges] = useState("");
  const placementEditor = usePlacement({ page: 1, x: 0.5, y: 0.5, degrees: -35 });
  const [opacity, setOpacity] = useState("30");
  const title = headerMode ? "Header and footer" : numberMode ? "Page numbering" : imageMode ? "Image watermark" : "Text watermark";
  const range = ranges.trim();
  const validRanges = !range || /^\d+(?:\s*-\s*\d+)?(?:\s*,\s*\d+(?:\s*-\s*\d+)?)*$/.test(range);

  const disabled = busy || loading || !validRanges || (imageMode ? !image : headerMode ? !header.trim() && !footer.trim() : !numberMode && !text.trim());

  async function choose(file?: File) {
    if (!file) return;
    setLoading(true);
    setError("");
    setImage(null);
    try {
      setImage(await readGraphic(file));
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setLoading(false);
    }
  }

  const settings = <>
      <fieldset disabled={busy || loading} className="editor-fields">
        {headerMode ? <>
          <label className="placement-text">Header<textarea rows={2} maxLength={1000} value={header} onChange={(event) => setHeader(event.target.value)} /></label>
          <AlignmentField label="Header alignment" value={alignment} change={setAlignment} />
          <label className="placement-text">Footer<textarea rows={2} maxLength={1000} value={footer} onChange={(event) => setFooter(event.target.value)} /></label>
          <AlignmentField label="Footer alignment" value={footerAlign} change={setFooterAlign} />
          <p className="placement-text crop-help">Use {"{page}"} for the current page and {"{pages}"} for the document’s page count.</p>
        </> : numberMode ? <>
          <label>Start at<input type="number" min="1" max={numberFormat.startsWith("roman") ? "3999" : "4294967295"} value={start} onChange={(event) => setStart(event.target.value)} required /></label>
          <label>Number format<select value={numberFormat} onChange={(event) => setNumberFormat(event.target.value as NumberFormat)}>
            <option value="decimal">1, 2, 3</option><option value="two_digit">01, 02, 03</option>
            <option value="roman_upper">I, II, III</option><option value="roman_lower">i, ii, iii</option>
          </select></label>
          <label>Prefix<input maxLength={200} value={prefix} onChange={(event) => setPrefix(event.target.value)} /></label>
          <label>Suffix<input maxLength={200} value={suffix} onChange={(event) => setSuffix(event.target.value)} /></label>
          <label>Position<select value={top ? "top" : "bottom"} onChange={(event) => setTop(event.target.value === "top")}><option value="bottom">Bottom</option><option value="top">Top</option></select></label>
          <AlignmentField label="Alignment" value={alignment} change={setAlignment} />
        </> : imageMode ? <>
          <label>Watermark image<input type="file" accept={acceptedTypes.join(",")} onChange={(event) => { void choose(event.target.files?.[0]); }} required /></label>
          <label>Width (% of page)<input type="number" min="1" max="100" step="any" value={width} onChange={(event) => setWidth(event.target.value)} required /></label>
        </> : <>
        <label className="placement-text">Watermark text<textarea rows={2} maxLength={1000} value={text} onChange={(event) => setText(event.target.value)} required /></label>
        </>}
        {(numberMode || headerMode) && <label>Margin (pt)<input type="number" min="0" max="720" value={margin} onChange={(event) => setMargin(event.target.value)} required /></label>}
        {!imageMode && <>
        <label>Font<select value={font} onChange={(event) => setFont(event.target.value as PlacementFont)}>
          <option value="sans">Sans serif</option><option value="serif">Serif</option><option value="mono">Monospace</option>
        </select></label>
        <label>Size (pt)<input type="number" min="6" max="144" step="any" value={size} onChange={(event) => setSize(event.target.value)} required /></label>
        {!numberMode && !headerMode && <label>Color<input type="color" value={color} onChange={(event) => setColor(event.target.value)} /></label>}
        </>}
        {!numberMode && !headerMode && <>
        <label>Opacity (%)<input type="number" min="1" max="100" value={opacity} onChange={(event) => setOpacity(event.target.value)} required /></label>

        </>}
        <label>Pages<input value={ranges} onChange={(event) => setRanges(event.target.value)} placeholder="1, 3-5" /><small>Leave blank to use every page.</small></label>
      </fieldset>
      <AffectedPages ranges={range || null} total={preview.pdf?.numPages} />
      {error && <p className="error-box" role="alert">{error}</p>}
      <div className="form-actions"><button className="primary" disabled={disabled} type="submit">Save PDF copy<Icon name="arrow" size={16} /></button></div>
  </>;
  return <section className="editor-panel" aria-label={title}>
    <h2>{title}</h2>
    <form onSubmit={(event) => {
      event.preventDefault();
      if (disabled) return;
      const channel = (at: number) => Number.parseInt(color.slice(at, at + 2), 16);
      const { x, y, degrees } = placementEditor.position;
      const placement = { x, y, degrees, opacity: Number(opacity) / 100 };
      const edge = { font, size_points: Number(size), alignment, top, margin_points: Number(margin) };
      const effect: Effect = headerMode
        ? { kind: "header_footer", header, footer, header_align: alignment, footer_align: footerAlign, font, size_points: Number(size), margin_points: Number(margin) }
        : numberMode
        ? { kind: "page_numbers", start: Number(start), format: numberFormat, prefix, suffix, ...edge }
        : imageMode
        ? { kind: "image_watermark", base64: image!.url.split(",")[1], width_fraction: Number(width) / 100, placement }
        : { kind: "text_watermark", text, font, size_points: Number(size), color: [channel(1), channel(3), channel(5)], placement };
      run({ kind: "finish", ranges: range || null, effect });
    }}>
      {headerMode || numberMode ? settings : (
        <PlacementEditor {...placementEditor} preview={preview} busy={busy || loading} settings={settings}>
          {(pageWidth) => imageMode ? image && <span className="placed-photo" style={{
            width: `${Number(width)}cqw`, aspectRatio: `${image.width} / ${image.height}`,
            backgroundImage: `url("${image.url}")`, opacity: Number(opacity) / 100,
          }} /> : <span className="placed-text" style={{
            fontFamily: fonts[font], fontSize: `${Number(size) / pageWidth * 100}cqw`, color, opacity: Number(opacity) / 100,
          }}>{text}</span>}
        </PlacementEditor>
      )}
    </form>
  </section>;
}

function AlignmentField({ label, value, change }: { label: string; value: Alignment; change: (value: Alignment) => void }) {
  return <label>{label}<select value={value} onChange={(event) => change(event.target.value as Alignment)}>
    <option value="left">Left</option><option value="center">Center</option><option value="right">Right</option>
  </select></label>;
}
