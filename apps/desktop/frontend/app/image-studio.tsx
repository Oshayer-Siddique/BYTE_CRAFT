"use client";

import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { formatBytes, type SourceFile } from "./pdf-result";
import { CropEditor, RotateEditor, WatermarkEditor, ImageMetadataEditor, SvgEditor, GifEditor } from "./image-editors";
import { Icon } from "./studio-icon";

import { formats, compressionFormats, type CompressionFormat, type Format, type ImageRequest, type ImageSummary, type Preview, type ResizeMode, type Size } from "./image-types";
export type { ImageRequest, ImageSummary } from "./image-types";

type Props = {
  files: SourceFile[]; order: number[]; busy: boolean; run: (request: ImageRequest) => void;
  result: ImageSummary | null; onUse: () => void; onOpen: (folder: boolean) => void;
};

export default function ImageStudio({ files, order, busy, run, result, onUse, onOpen }: Props) {
  const [preview, setPreview] = useState<Preview | null>(null);
  const [error, setError] = useState("");
  const [tool, setTool] = useState<"convert" | "compress" | "resize" | "target" | "crop" | "rotate" | "watermark" | "metadata" | "svg" | "gif">(files[0]?.kind === "svg" ? "svg" : files[0]?.kind === "gif" || files.length > 1 ? "gif" : "convert");
  const [format, setFormat] = useState<Format>("png");
  const [compression, setCompression] = useState<CompressionFormat>("png");
  const [compressionQuality, setCompressionQuality] = useState("82");
  const [quality, setQuality] = useState("90");
  const [resizeUnit, setResizeUnit] = useState<"pixels" | "percent">("pixels");
  const [resizeMode, setResizeMode] = useState<ResizeMode>("fit");
  const [width, setWidth] = useState("");
  const [height, setHeight] = useState("");
  const [percent, setPercent] = useState("50");
  const [targetSize, setTargetSize] = useState("500");
  const [targetUnit, setTargetUnit] = useState<"KB" | "MB">("KB");
  const [targetFormat, setTargetFormat] = useState<"jpeg" | "webp">("jpeg");
  const [qualityFloor, setQualityFloor] = useState("60");
  const [allowResize, setAllowResize] = useState(false);
  const targetMode = tool === "target";
  const targetBytes = Math.round(Number(targetSize) * (targetUnit === "KB" ? 1000 : 1_000_000));
  const isSvg = files[0]?.kind === "svg";
  const isGif = files[0]?.kind === "gif";
  const ready = files.length === 1 && (files[0].kind === "image" || isSvg || isGif);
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

  const compressionMode = tool === "compress";
  const resizing = tool === "resize";
  const size: Size = resizeUnit === "percent" ? { kind: "percent", percent: Number(percent) } : {
    kind: "pixels", width: Number(width || preview?.width), height: Number(height || preview?.height), mode: resizeMode,
  };
  let outputSize: [number, number] | null = null;
  if (resizing && preview) {
    if (size.kind === "percent" && size.percent >= 1 && size.percent <= 1000) {
      outputSize = [preview.width, preview.height].map((dimension) => Math.max(1, Math.round(dimension * size.percent / 100))) as [number, number];
    } else if (size.kind === "pixels" && size.width > 0 && size.height > 0) {
      const scale = Math.min(size.width / preview.width, size.height / preview.height);
      outputSize = size.mode === "fit"
        ? [Math.max(1, Math.round(preview.width * scale)), Math.max(1, Math.round(preview.height * scale))]
        : [size.width, size.height];
    }
  }
  const sizeAllowed = !resizing || Boolean(outputSize && outputSize.every((dimension) => dimension <= 16384)
    && outputSize[0] * outputSize[1] <= 16_000_000);
  const saved = result?.kind === "saved" ? result : null;
  const savings = saved ? saved.input_bytes - saved.output_bytes : 0;
  return <>
    {result?.kind === "no_savings" && <section className="result-panel" aria-label="Image result">
      <div className="result-heading"><h2>Original retained</h2></div>
      <p className="crop-help">The candidate was {formatBytes(result.candidate_bytes)}. The original is {formatBytes(result.input_bytes)}.</p>
    </section>}
    {result?.kind === "frames" && <section className="result-panel" aria-label="GIF frames result">
      <div className="result-heading"><span className="result-check"><Icon name="check" size={17} /></span><h2>{result.frames} PNG frames saved</h2></div>
      <div className="result-destination"><span>Output folder · {formatBytes(result.output_bytes)}</span><p>{result.path}</p></div>
      <button className="secondary" disabled={busy} onClick={() => onOpen(false)}>Open output folder</button>
    </section>}
    {result?.kind === "target_original" && <section className="result-panel" aria-label="Image result">
      <div className="result-heading"><h2>Original retained</h2></div>
      <p className="crop-help">{result.smallest_candidate === null
        ? `The original already meets the ${formatBytes(result.target_bytes)} target.`
        : `The smallest candidate was ${formatBytes(result.smallest_candidate)}. The original is ${formatBytes(result.input_bytes)}.`}</p>
    </section>}
    {saved && <section className="result-panel" aria-label="Image result">
      <div className="result-heading"><span className="result-check"><Icon name="check" size={17} /></span><h2>Image saved</h2></div>
      <dl className="result-measures">
        <div><dt>Format</dt><dd>{saved.format.toUpperCase()}</dd></div>
        <div><dt>Dimensions</dt><dd>{saved.width} × {saved.height} px</dd></div>
        <div><dt>Original size</dt><dd>{formatBytes(saved.input_bytes)}</dd></div>
        <div><dt>Output size</dt><dd>{formatBytes(saved.output_bytes)}</dd></div>
        {saved.target_bytes != null && <div><dt>Target</dt><dd>{formatBytes(saved.target_bytes)}</dd></div>}
        {saved.quality != null && <div><dt>Encoding quality</dt><dd>{saved.quality}</dd></div>}
        {savings > 0 && <div className="savings"><dt>Space saved</dt><dd>{formatBytes(savings)} · {(savings / saved.input_bytes * 100).toFixed(1)}%</dd></div>}
      </dl>
      {saved.target_bytes != null && <p className="crop-help">{saved.output_bytes <= saved.target_bytes ? "Target met." : `Smallest verified result is ${formatBytes(saved.output_bytes - saved.target_bytes)} above the target.`}</p>}
      <div className="result-destination"><span>Saved file</span><p>{saved.path}</p></div>
      <div className="result-actions">
        <button className="secondary" disabled={busy} onClick={() => onOpen(false)}>Open output</button>
        <button className="secondary" disabled={busy} onClick={() => onOpen(true)}>Show in folder</button>
        <button className="secondary" disabled={busy} onClick={onUse}>Use saved image</button>
      </div>
    </section>}
    <section className="editor-panel" aria-label="Image tools">
      <div className="image-tool-list" role="group" aria-label="Image Studio tools">
        <button type="button" className="secondary" aria-pressed={tool === "convert"} disabled={busy || isSvg} onClick={() => setTool("convert")}>Convert</button>
        <button type="button" className="secondary" aria-pressed={compressionMode} disabled={busy || isSvg} onClick={() => setTool("compress")}>Compress</button>
        <button type="button" className="secondary" aria-pressed={targetMode} disabled={busy || isSvg} onClick={() => setTool("target")}>Target size</button>
        <button type="button" className="secondary" aria-pressed={resizing} disabled={busy || isSvg} onClick={() => setTool("resize")}>Resize</button>
        <button type="button" className="secondary" aria-pressed={tool === "crop"} disabled={busy || isSvg} onClick={() => setTool("crop")}>Crop</button>
        <button type="button" className="secondary" aria-pressed={tool === "rotate"} disabled={busy || isSvg} onClick={() => setTool("rotate")}>Rotate & flip</button>
        <button type="button" className="secondary" aria-pressed={tool === "watermark"} disabled={busy || isSvg} onClick={() => setTool("watermark")}>Watermark</button>
        <button type="button" className="secondary" aria-pressed={tool === "metadata"} disabled={busy || isSvg} onClick={() => setTool("metadata")}>Metadata</button>
        <button type="button" className="secondary" aria-pressed={tool === "svg"} disabled={busy} onClick={() => setTool("svg")}>SVG Converter</button>
        <button type="button" className="secondary" aria-pressed={tool === "gif"} disabled={busy || isSvg} onClick={() => setTool("gif")}>GIF Tools</button>
      </div>
      <h2>{tool === "gif" ? "GIF Tools" : tool === "svg" ? "SVG Converter" : tool === "metadata" ? "Image Metadata Cleaner" : tool === "watermark" ? "Image Watermark" : tool === "rotate" ? "Rotate & Flip Image" : tool === "crop" ? "Crop Image" : targetMode ? "Target-Size Image Compression" : compressionMode ? "Image Compressor" : resizing ? "Resize Image" : "Universal Image Converter"}</h2>
      {tool === "gif" ? <GifEditor preview={preview} count={files.length} isGif={isGif} order={order} busy={busy} run={run} />
        : tool === "svg" && !isSvg ? <p className="crop-help">Choose an SVG file to render it as PNG, JPEG, or WebP.</p>
        : tool === "svg" ? preview ? <SvgEditor preview={preview} busy={busy} run={run} />
          : error ? <p className="error-box" role="alert">{error}</p> : <p role="status">Rendering SVG preview…</p>
        : !ready ? <p className="crop-help">Choose one JPEG, PNG, WebP, BMP, or TIFF image.</p> : tool === "crop" && preview ? <CropEditor preview={preview} busy={busy} run={run} />
        : tool === "rotate" && preview ? <RotateEditor preview={preview} busy={busy} run={run} />
        : tool === "watermark" && preview ? <WatermarkEditor preview={preview} busy={busy} run={run} />
        : tool === "metadata" && preview ? <ImageMetadataEditor preview={preview} busy={busy} run={run} /> :
        <form className="image-workspace" onSubmit={(event) => {
          event.preventDefault();
          if (preview && !busy && sizeAllowed) {
            run(targetMode ? { kind: "target", format: targetFormat, bytes: targetBytes, minimum_quality: Number(qualityFloor), allow_resize: allowResize }
              : compressionMode
              ? { kind: "compress", format: compression, quality: Number(compressionQuality) }
              : resizing
                ? { kind: "resize", format, quality: Number(quality), size }
                : { kind: "convert", format, quality: Number(quality) });
          }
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
              {targetMode ? <>
                <label>Target size<input type="number" min=".01" max="128000" step="any" required value={targetSize} onChange={(event) => setTargetSize(event.target.value)} /></label>
                <label>Unit<select value={targetUnit} onChange={(event) => setTargetUnit(event.target.value as typeof targetUnit)}><option>KB</option><option>MB</option></select></label>
                <label>Output format<select value={targetFormat} onChange={(event) => setTargetFormat(event.target.value as typeof targetFormat)}><option value="jpeg">JPEG</option><option value="webp">WebP</option></select></label>
                <label>Minimum quality<input type="number" min="1" max="100" required value={qualityFloor} onChange={(event) => setQualityFloor(event.target.value)} /></label>
                <label className="check-option"><input type="checkbox" checked={allowResize} onChange={(event) => setAllowResize(event.target.checked)} /><span>Allow smaller dimensions<small>Try resizing only if the quality limit prevents reaching the target.</small></span></label>
              </> : compressionMode ? <>
                <label>Encoding<select value={compression} onChange={(event) => setCompression(event.target.value as CompressionFormat)}>
                  {compressionFormats.map((value) => <option key={value.id} value={value.id}>{value.name}</option>)}
                </select></label>
                {(compression === "jpeg" || compression === "webp_lossy") && <label>Quality<input type="number" min="1" max="100" value={compressionQuality} required onChange={(event) => setCompressionQuality(event.target.value)} /></label>}
              </> : <>
              {resizing && <>
                <label>Size by<select value={resizeUnit} onChange={(event) => setResizeUnit(event.target.value as typeof resizeUnit)}>
                  <option value="pixels">Pixels</option><option value="percent">Percentage</option>
                </select></label>
                {resizeUnit === "percent"
                  ? <label>Scale (%)<input type="number" min="1" max="1000" required value={percent} onChange={(event) => setPercent(event.target.value)} /></label>
                  : <>
                    <label>Width (px)<input type="number" min="1" max="16384" placeholder={String(preview?.width ?? "")} value={width} onChange={(event) => setWidth(event.target.value)} /></label>
                    <label>Height (px)<input type="number" min="1" max="16384" placeholder={String(preview?.height ?? "")} value={height} onChange={(event) => setHeight(event.target.value)} /></label>
                    <label>Fit mode<select value={resizeMode} onChange={(event) => setResizeMode(event.target.value as ResizeMode)}>
                      <option value="fit">Fit inside · keep aspect ratio</option><option value="fill">Fill and crop · keep aspect ratio</option>
                      <option value="exact">Exact size · allow stretching</option>
                    </select></label>
                  </>}
                {outputSize && <p className="image-output-size">Output <strong>{outputSize[0]} × {outputSize[1]} px</strong></p>}
                {!sizeAllowed && <p className="page-review">The output must fit within 16 megapixels and 16,384 pixels per side.</p>}
              </>}
              <label>Output format<select value={format} onChange={(event) => setFormat(event.target.value as Format)}>
                {formats.map((value) => <option key={value.id} value={value.id}>{value.name}</option>)}
              </select></label>
              {format === "jpeg" && <label>JPEG quality<input type="number" min="1" max="100" value={quality} required onChange={(event) => setQuality(event.target.value)} /></label>}
              </>}
            </fieldset>
            {targetMode ? <p className="crop-help">ByteCraft tests several quality settings and reports the actual file size.{targetFormat === "jpeg" ? " JPEG fills transparent areas with white." : " WebP requires cwebp."}</p> : compressionMode ? <p className="crop-help">ByteCraft saves a new file only when it is smaller. {compression === "jpeg" ? "Transparent areas are filled with white." : compression === "webp_lossy" ? "Lower quality can reduce fine detail. Requires cwebp." : "Image samples are preserved within the selected format’s color depth."}</p> : <p className="crop-help">{format === "jpeg"
              ? "JPEG uses lossy compression and fills transparent areas with white."
              : format === "gif" ? "GIF uses a limited palette and on-or-off transparency."
              : format === "webp" || format === "bmp"
                ? "The output uses 8-bit color channels."
                : "The output preserves supported color depth and transparency."}</p>}
            <p className="crop-help">The saved copy contains one still image with the displayed orientation. Source metadata is omitted.</p>
            <button className="primary" type="submit" disabled={busy || !preview || !sizeAllowed}>{targetMode ? "Find best size" : compressionMode ? "Compress image" : resizing ? "Save resized image" : "Save image copy"}<Icon name="arrow" size={16} /></button>
          </div>
        </form>}
    </section>
  </>;
}
