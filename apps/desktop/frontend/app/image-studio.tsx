"use client";

import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { formatBytes, type SourceFile } from "./pdf-result";
import { Icon } from "./studio-icon";

const formats = [
  { id: "png", name: "PNG" }, { id: "jpeg", name: "JPEG" },
  { id: "webp", name: "WebP" }, { id: "bmp", name: "BMP" }, { id: "tiff", name: "TIFF" },
] as const;
export type ImageRequest = { format: typeof formats[number]["id"]; quality: number };
export type ImageSummary = { path: string; format: string; width: number; height: number; input_bytes: number; output_bytes: number };
type Preview = { format: string; width: number; height: number; png: string };

type Props = {
  files: SourceFile[]; busy: boolean; run: (request: ImageRequest) => void;
  result: ImageSummary | null; onUse: () => void; onOpen: (folder: boolean) => void;
};

export default function ImageStudio({ files, busy, run, result, onUse, onOpen }: Props) {
  const [preview, setPreview] = useState<Preview | null>(null);
  const [error, setError] = useState("");
  const [format, setFormat] = useState<ImageRequest["format"]>("png");
  const [quality, setQuality] = useState("90");
  const ready = files.length === 1 && files[0].kind === "image";
  useEffect(() => {
    if (!ready) return;
    let live = true;
    void Promise.resolve().then(async () => {
      if (!live) return;
      const value = await invoke<Preview>("preview_studio_image");
      if (live) setPreview(value);
    }).catch((cause: unknown) => { if (live) setError(String(cause)); });
    return () => { live = false; };
  }, [ready]);

  return <>
    {result && <section className="result-panel" aria-label="Image result">
      <div className="result-heading"><span className="result-check"><Icon name="check" size={17} /></span><h2>Image saved</h2></div>
      <dl className="result-measures">
        <div><dt>Format</dt><dd>{result.format.toUpperCase()}</dd></div>
        <div><dt>Dimensions</dt><dd>{result.width} × {result.height} px</dd></div>
        <div><dt>Original size</dt><dd>{formatBytes(result.input_bytes)}</dd></div>
        <div><dt>Output size</dt><dd>{formatBytes(result.output_bytes)}</dd></div>
      </dl>
      <div className="result-destination"><span>Saved file</span><p>{result.path}</p></div>
      <div className="result-actions">
        <button className="secondary" disabled={busy} onClick={() => onOpen(false)}>Open output</button>
        <button className="secondary" disabled={busy} onClick={() => onOpen(true)}>Show in folder</button>
        <button className="secondary" disabled={busy} onClick={onUse}>Use saved image</button>
      </div>
    </section>}
    <section className="editor-panel" aria-label="Image converter">
      <h2>Universal Image Converter</h2>
      {!ready ? <p className="crop-help">Choose one JPEG, PNG, WebP, BMP, or TIFF image.</p> :
        <form className="image-workspace" onSubmit={(event) => {
          event.preventDefault();
          if (preview && !busy) run({ format, quality: Number(quality) });
        }}>
          <figure className="image-preview">
            {error ? <p role="alert" className="error-box">{error}</p> : preview ? <>
              {/* eslint-disable-next-line @next/next/no-img-element -- a bounded local PNG preview arrives from the desktop bridge */}
              <img src={`data:image/png;base64,${preview.png}`} alt={`Preview of ${files[0].name}`} />
              <figcaption>{preview.width} × {preview.height} px · {preview.format.toUpperCase()} · {formatBytes(files[0].bytes)}</figcaption>
            </> : <p role="status">Loading image preview…</p>}
          </figure>
          <div className="workspace-settings image-settings">
            <fieldset className="editor-fields" disabled={busy}>
              <label>Output format<select value={format} onChange={(event) => setFormat(event.target.value as ImageRequest["format"])}>
                {formats.map((value) => <option key={value.id} value={value.id}>{value.name}</option>)}
              </select></label>
              {format === "jpeg" && <label>JPEG quality<input type="number" min="1" max="100" value={quality} required onChange={(event) => setQuality(event.target.value)} /></label>}
            </fieldset>
            <p className="crop-help">{format === "jpeg"
              ? "JPEG uses lossy compression and fills transparent areas with white."
              : format === "webp" || format === "bmp"
                ? "The output uses 8-bit color channels."
                : "The output preserves supported color depth and transparency."}</p>
            <p className="crop-help">The saved copy contains one still image with the displayed orientation. Source metadata is omitted.</p>
            <button className="primary" type="submit" disabled={busy || !preview}>Save image copy<Icon name="arrow" size={16} /></button>
          </div>
        </form>}
    </section>
  </>;
}
