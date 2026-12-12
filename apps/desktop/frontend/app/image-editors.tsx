"use client";

import { useEffect, useRef, useState, type CSSProperties, type ReactNode, type PointerEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { acceptedTypes, readGraphic } from "./pdf-image-placement";
import { formats, type Format, type ImageRequest, type Preview } from "./image-types";

type EditorProps = { preview: Preview; busy: boolean; run: (request: ImageRequest) => void };
type Rect = { x: number; y: number; width: number; height: number };
const cropFields = [["x", "Left"], ["y", "Top"], ["width", "Width"], ["height", "Height"]] as const;

export function OutputFormat({ format, setFormat }: { format: Format; setFormat: (value: Format) => void }) {
  return <label>Output format<select value={format} onChange={(event) => setFormat(event.target.value as Format)}>
    {formats.map((option) => <option key={option.id} value={option.id}>{option.name}</option>)}
  </select></label>;
}

function ComparePreview({ preview, children }: { preview: Preview; children: ReactNode }) {
  const [original, setOriginal] = useState(false);
  return <div className="compare-image-canvas">
    <div className="compare-image-controls" role="group" aria-label="Preview comparison">
      <button type="button" aria-pressed={!original} onClick={() => setOriginal(false)}>Edit preview</button>
      <button type="button" aria-pressed={original} onClick={() => setOriginal(true)}>Original</button>
    </div>
    <figure className="image-preview" style={{ "--image-ratio": preview.width / preview.height } as CSSProperties}>
      {original ? <>
        {/* eslint-disable-next-line @next/next/no-img-element -- bounded local source preview */}
        <img src={`data:image/png;base64,${preview.png}`} alt="Original image before edits" />
        <figcaption>{preview.width} × {preview.height} px · Original</figcaption>
      </> : children}
    </figure>
  </div>;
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
    <ComparePreview preview={preview}>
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
    </ComparePreview>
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

export function RotateEditor({ preview, busy, run }: EditorProps) {
  const [degrees, setDegrees] = useState(0);
  const [horizontal, setHorizontal] = useState(false);
  const [vertical, setVertical] = useState(false);
  const [format, setFormat] = useState<Format>("png");
  const swapsAxes = degrees === 90 || degrees === 270;
  const [width, height] = swapsAxes ? [preview.height, preview.width] : [preview.width, preview.height];

  return <form className="image-workspace" onSubmit={(event) => {
    event.preventDefault();
    if (!busy) run({ kind: "rotate", format, degrees, horizontal, vertical });
  }}>
    <ComparePreview preview={preview}>
      <div className="image-rotate-stage">
        {/* eslint-disable-next-line @next/next/no-img-element -- bounded local source preview */}
        <img src={`data:image/png;base64,${preview.png}`} alt="Rotation and flip preview" style={{
          transform: `scale(${horizontal ? -1 : 1}, ${vertical ? -1 : 1}) rotate(${degrees}deg)`,
        }} />
      </div>
      <figcaption>Output {width} × {height} px</figcaption>
    </ComparePreview>
    <div className="workspace-settings image-settings">
      <fieldset className="editor-fields" disabled={busy}>
        <label>Rotate clockwise<select value={degrees} onChange={(event) => setDegrees(Number(event.target.value))}>
          <option value={0}>0°</option><option value={90}>90°</option><option value={180}>180°</option><option value={270}>270°</option>
        </select></label>
        <label className="check-option"><input type="checkbox" checked={horizontal} onChange={(event) => setHorizontal(event.target.checked)} /><span>Flip horizontally</span></label>
        <label className="check-option"><input type="checkbox" checked={vertical} onChange={(event) => setVertical(event.target.checked)} /><span>Flip vertically</span></label>
        <OutputFormat format={format} setFormat={setFormat} />
      </fieldset>
      <div className="image-tool-list">
        <button className="primary" disabled={busy || (!degrees && !horizontal && !vertical)}>Save transformed image</button>
        <button type="button" className="secondary" disabled={busy} onClick={() => { setDegrees(0); setHorizontal(false); setVertical(false); }}>Reset</button>
      </div>
    </div>
  </form>;
}

export function WatermarkEditor({ preview, busy, run }: EditorProps) {
  const [mode, setMode] = useState<"text" | "logo">("text");
  const [text, setText] = useState("");
  const [color, setColor] = useState("#ffffff");
  const [logo, setLogo] = useState<Awaited<ReturnType<typeof readGraphic>> | null>(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(false);
  const [format, setFormat] = useState<Format>("png");
  const [position, setPosition] = useState({ x: 50, y: 50 });
  const [width, setWidth] = useState("35");
  const [opacity, setOpacity] = useState("70");
  const available = mode === "text" ? Boolean(text.trim()) : Boolean(logo);
  const locked = busy || loading;
  const clamp = (value: number) => Math.max(0, Math.min(100, value));

  async function choose(file?: File) {
    if (!file) return;
    setLoading(true);
    setError("");
    setLogo(null);
    try { setLogo(await readGraphic(file)); }
    catch (cause) { setError(cause instanceof Error ? cause.message : String(cause)); }
    finally { setLoading(false); }
  }

  function place(event: PointerEvent<HTMLDivElement>) {
    const box = event.currentTarget.getBoundingClientRect();
    setPosition({
      x: Math.round(clamp((event.clientX - box.left) / box.width * 100) * 10) / 10,
      y: Math.round(clamp((event.clientY - box.top) / box.height * 100) * 10) / 10,
    });
  }

  return <form className="image-workspace" onSubmit={(event) => {
    event.preventDefault();
    if (locked || !available) return;
    const channel = (index: number) => Number.parseInt(color.slice(index, index + 2), 16);
    const content = mode === "text"
      ? { kind: "text" as const, text: text.trim(), color: [channel(1), channel(3), channel(5)] as [number, number, number] }
      : { kind: "logo" as const, base64: logo!.url.split(",")[1] };
    run({ kind: "watermark", format, content, x_percent: position.x, y_percent: position.y, width_percent: Number(width), opacity: Number(opacity) });
  }}>
    <ComparePreview preview={preview}>
      <div className="image-interactive">
        {/* eslint-disable-next-line @next/next/no-img-element -- bounded local source preview */}
        <img src={`data:image/png;base64,${preview.png}`} alt="Watermark placement preview" draggable={false} />
        <div className="image-crop-surface image-watermark-surface" tabIndex={locked ? -1 : 0} role="group" aria-label="Place watermark"
          onPointerDown={(event) => {
            if (locked || event.button !== 0 || !event.isPrimary) return;
            event.currentTarget.setPointerCapture(event.pointerId);
            place(event);
          }}
          onPointerMove={(event) => { if (!locked && event.currentTarget.hasPointerCapture(event.pointerId)) place(event); }}
          onKeyDown={(event) => {
            const delta = event.shiftKey ? 5 : 1;
            const x = event.key === "ArrowLeft" ? -delta : event.key === "ArrowRight" ? delta : 0;
            const y = event.key === "ArrowUp" ? -delta : event.key === "ArrowDown" ? delta : 0;
            if (locked || (!x && !y)) return;
            event.preventDefault();
            setPosition((current) => ({ x: clamp(current.x + x), y: clamp(current.y + y) }));
          }}>
          <div className="image-watermark-graphic" style={{
            left: `${position.x}%`, top: `${position.y}%`, opacity: Number(opacity) / 100,
            width: `${width}%`,
          }}>
            {mode === "logo" && logo ? (
              // eslint-disable-next-line @next/next/no-img-element -- validated local image preview
              <img src={logo.url} alt="" />
            ) : mode === "text" && <span style={{ color, fontSize: `${Number(width) * 95 / (Array.from(text).length * 68 + 30)}cqw` }}>{text.trim()}</span>}
          </div>
        </div>
      </div>
      <figcaption>Drag to position the mark. Arrow keys move it by 1%.</figcaption>
    </ComparePreview>
    <div className="workspace-settings image-settings">
      <fieldset className="editor-fields image-coordinate-fields" disabled={locked}>
        <label>Watermark type<select value={mode} onChange={(event) => setMode(event.target.value as typeof mode)}><option value="text">Text</option><option value="logo">Image or logo</option></select></label>
        {mode === "text" ? <>
          <label className="placement-text">Text<input value={text} onChange={(event) => setText(event.target.value)} maxLength={100} required /></label>
          <label>Color<input type="color" value={color} onChange={(event) => setColor(event.target.value)} /></label>
        </> : <label className="placement-text">Logo<input type="file" accept={acceptedTypes.join(",")} onChange={(event) => { void choose(event.target.files?.[0]); }} /></label>}
        <label>Left (%)<input type="number" min="0" max="100" step="any" value={position.x} onChange={(event) => setPosition({ ...position, x: clamp(Number(event.target.value)) })} /></label>
        <label>Top (%)<input type="number" min="0" max="100" step="any" value={position.y} onChange={(event) => setPosition({ ...position, y: clamp(Number(event.target.value)) })} /></label>
        <label>Width (%)<input type="number" min="1" max="100" step="any" required value={width} onChange={(event) => setWidth(event.target.value)} /></label>
        <label>Opacity (%)<input type="number" min="1" max="100" required value={opacity} onChange={(event) => setOpacity(event.target.value)} /></label>
        <OutputFormat format={format} setFormat={setFormat} />
      </fieldset>
      {error && <p className="error-box" role="alert">{error}</p>}
      <button className="primary" disabled={locked || !available}>Save watermarked image</button>
    </div>
  </form>;
}

type Metadata = {
  orientation: number; exif: boolean; gps: boolean; xmp: boolean; iptc: boolean;
  color_profile: boolean; camera: string | null; captured: string | null;
};

export function ImageMetadataEditor({ preview, busy, run }: EditorProps) {
  const [metadata, setMetadata] = useState<Metadata | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    let live = true;
    void Promise.resolve().then(async () => {
      if (!live) return;
      const value = await invoke<Metadata>("read_image_metadata");
      if (live) setMetadata(value);
    }).catch((cause: unknown) => { if (live) setError(String(cause)); });
    return () => { live = false; };
  }, []);
  return <div className="image-workspace">
    <figure className="image-preview">
      {/* eslint-disable-next-line @next/next/no-img-element -- bounded local source preview */}
      <img src={`data:image/png;base64,${preview.png}`} alt="Image before removing metadata" />
      <figcaption>{preview.width} × {preview.height} px</figcaption>
    </figure>
    <div className="workspace-settings image-settings">
      {error ? <p className="error-box" role="alert">{error}</p> : metadata ? <>
        <dl className="image-metadata-list">
          {metadata.camera && <div><dt>Camera</dt><dd>{metadata.camera}</dd></div>}
          {metadata.captured && <div><dt>Captured</dt><dd>{metadata.captured}</dd></div>}
          <div><dt>GPS tags</dt><dd>{metadata.gps ? "Present" : "None found"}</dd></div>
          <div><dt>Orientation tag</dt><dd>{metadata.orientation > 1 ? `Applied in preview (${metadata.orientation})` : "Standard"}</dd></div>
          <div><dt>Metadata blocks</dt><dd>{[metadata.exif && "EXIF", metadata.iptc && "IPTC", metadata.xmp && "XMP", metadata.color_profile && "ICC color profile"].filter(Boolean).join(", ") || "None detected"}</dd></div>
        </dl>
        <p className="crop-help">The cleaned PNG keeps the displayed orientation and omits the source metadata, including embedded color profiles.</p>
        <button className="primary" disabled={busy} onClick={() => run({ kind: "clean_metadata" })}>Save cleaned PNG</button>
      </> : <p role="status">Inspecting image metadata…</p>}
    </div>
  </div>;
}

export function SvgEditor({ preview, busy, run }: EditorProps) {
  const [format, setFormat] = useState<"png" | "jpeg" | "webp">("png");
  const [width, setWidth] = useState("");
  const [height, setHeight] = useState("");
  const [quality, setQuality] = useState("95");
  const outputWidth = Number(width || preview.width);
  const outputHeight = Number(height || preview.height);
  const allowed = [outputWidth, outputHeight].every((value) => Number.isInteger(value) && value >= 1 && value <= 16384)
    && outputWidth * outputHeight <= 16_000_000;
  return <form className="image-workspace" onSubmit={(event) => {
    event.preventDefault();
    if (busy || !allowed) return;
    run({ kind: "svg", format, quality: Number(quality),
      size: width || height ? [outputWidth, outputHeight] : null });
  }}>
    <figure className="image-preview">
      {/* eslint-disable-next-line @next/next/no-img-element -- isolated, rasterized SVG preview */}
      <img src={`data:image/png;base64,${preview.png}`} alt="Rendered SVG preview" />
      <figcaption>Source size {preview.width} × {preview.height} px</figcaption>
    </figure>
    <div className="workspace-settings image-settings">
      <fieldset className="editor-fields" disabled={busy}>
        <label>Output format<select value={format} onChange={(event) => setFormat(event.target.value as typeof format)}>
          <option value="png">PNG</option><option value="jpeg">JPEG</option><option value="webp">WebP</option>
        </select></label>
        <label>Width (px)<input type="number" min="1" max="16384" placeholder={String(preview.width)} value={width} onChange={(event) => setWidth(event.target.value)} /></label>
        <label>Height (px)<input type="number" min="1" max="16384" placeholder={String(preview.height)} value={height} onChange={(event) => setHeight(event.target.value)} /></label>
        {format === "jpeg" && <label>Quality<input type="number" min="1" max="100" required value={quality} onChange={(event) => setQuality(event.target.value)} /></label>}
      </fieldset>
      <p className="crop-help">The design fits inside the output while keeping its aspect ratio. JPEG fills uncovered areas with white.</p>
      {!allowed && <p className="page-review">Choose dimensions within the 16 megapixel limit.</p>}
      <button className="primary" disabled={busy || !allowed}>Export SVG</button>
    </div>
  </form>;
}

export function GifEditor({ preview, count, isGif, order, busy, run }: {
  preview: Preview | null; count: number; isGif: boolean; order: number[]; busy: boolean;
  run: (request: ImageRequest) => void;
}) {
  const [delay, setDelay] = useState("120");
  const [loop, setLoop] = useState<"forever" | "once" | "custom">("forever");
  const [plays, setPlays] = useState("3");
  const duration = Number(delay);
  const totalPlays = loop === "forever" ? 0 : loop === "once" ? 1 : Number(plays);
  const valid = count >= 2 && count <= 120 && duration >= 20 && duration <= 10000 && duration % 10 === 0
    && (loop !== "custom" || (Number.isInteger(totalPlays) && totalPlays >= 2 && totalPlays <= 65535));
  return <form className="image-workspace" onSubmit={(event) => {
    event.preventDefault();
    if (busy) return;
    if (isGif && preview) run({ kind: "gif_extract" });
    else if (valid) run({ kind: "gif_create", order, delay_ms: duration, plays: totalPlays });
  }}>
    <figure className="image-preview">
      {preview ? <>
        {/* eslint-disable-next-line @next/next/no-img-element -- bounded local image preview */}
        <img src={`data:image/png;base64,${preview.png}`} alt={isGif ? "First GIF frame" : "Selected frame preview"} />
        <figcaption>{isGif ? "First frame" : "Selected frame"} · {preview.width} × {preview.height} px</figcaption>
      </> : <p className="crop-help">{count ? `${count} images selected` : "Select a GIF or several still images."}</p>}
    </figure>
    <div className="workspace-settings image-settings">
      {isGif ? <>
        <p className="crop-help">Save every frame as a PNG in its own numbered file. ByteCraft creates the output folder after all frames are ready.</p>
        <button className="primary" disabled={busy || !preview}>Extract GIF frames</button>
      </> : <>
        <fieldset className="editor-fields" disabled={busy}>
          <label>Frame duration (ms)<input type="number" min="20" max="10000" step="10" required value={delay} onChange={(event) => setDelay(event.target.value)} /></label>
          <label>Playback<select value={loop} onChange={(event) => setLoop(event.target.value as typeof loop)}><option value="forever">Loop forever</option><option value="once">Play once</option><option value="custom">Set number of plays</option></select></label>
          {loop === "custom" && <label>Number of plays<input type="number" min="2" max="65535" required value={plays} onChange={(event) => setPlays(event.target.value)} /></label>}
        </fieldset>
        <p className="crop-help">Choose 2–120 equally sized images. Use the arrows in the source list to set the frame order.</p>
        {valid && <p className="image-output-size">One play <strong>{(count * duration / 1000).toLocaleString()} seconds</strong></p>}
        <button className="primary" disabled={busy || !valid}>Create animated GIF</button>
      </>}
    </div>
  </form>;
}
