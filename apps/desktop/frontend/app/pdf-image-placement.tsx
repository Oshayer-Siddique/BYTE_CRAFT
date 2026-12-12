"use client";

import { useRef, useState, type PointerEvent } from "react";
import { PlacementEditor, usePlacement } from "./pdf-placement";
import { Icon } from "./studio-icon";
import type { PdfAction } from "./pdf-editor";
import type { Preview } from "./pdf-preview";

type Point = { x: number; y: number };
type Graphic = { url: string; width: number; height: number; name: string };
export const acceptedTypes = ["image/png", "image/jpeg", "image/webp"];
const maxBytes = 8 * 1024 * 1024;

export async function readGraphic(file: File): Promise<Graphic> {
  if (!acceptedTypes.includes(file.type)) throw new Error("Choose a PNG, JPEG, or WebP image.");
  if (file.size > maxBytes) throw new Error("Choose an image up to 8 MiB.");
  const url = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(new Error("Could not read the image."));
    reader.readAsDataURL(file);
  });
  const image = new Image();
  image.src = url;
  await image.decode();
  const { naturalWidth: width, naturalHeight: height } = image;
  if (!width || !height || width * height > 16_000_000 || Math.max(width, height) > 16_384) {
    throw new Error("Images must fit within 16 megapixels and 16,384 pixels per side.");
  }
  return { url, width, height, name: file.name };
}

function SignaturePad({ onUse, busy }: { onUse: (graphic: Graphic) => void; busy: boolean }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const previous = useRef<Point | null>(null);
  const bounds = useRef<{ left: number; right: number; top: number; bottom: number } | null>(null);
  const [empty, setEmpty] = useState(true);

  function draw(event: PointerEvent<HTMLCanvasElement>) {
    const target = event.currentTarget;
    const rectangle = target.getBoundingClientRect();
    const x = Math.max(0, Math.min(target.width, (event.clientX - rectangle.left) / rectangle.width * target.width));
    const y = Math.max(0, Math.min(target.height, (event.clientY - rectangle.top) / rectangle.height * target.height));
    const context = target.getContext("2d");
    if (!context) return;
    const start = previous.current ?? { x: x - 0.05, y };
    context.strokeStyle = "#172234";
    context.lineWidth = 5;
    context.lineCap = "round";
    context.beginPath();
    context.moveTo(start.x, start.y);
    context.lineTo(x, y);
    context.stroke();
    previous.current = { x, y };
    const drawn = bounds.current ?? { left: x, right: x, top: y, bottom: y };
    bounds.current = {
      left: Math.min(drawn.left, x), right: Math.max(drawn.right, x),
      top: Math.min(drawn.top, y), bottom: Math.max(drawn.bottom, y),
    };
    setEmpty(false);
  }

  function clear() {
    const target = canvas.current;
    target?.getContext("2d")?.clearRect(0, 0, target.width, target.height);
    previous.current = null;
    bounds.current = null;
    setEmpty(true);
  }

  function useSignature() {
    const source = canvas.current;
    const ink = bounds.current;
    if (!source || !ink) return;
    const left = Math.max(0, Math.floor(ink.left) - 10);
    const top = Math.max(0, Math.floor(ink.top) - 10);
    const width = Math.min(source.width, Math.ceil(ink.right) + 10) - left;
    const height = Math.min(source.height, Math.ceil(ink.bottom) + 10) - top;
    const cropped = document.createElement("canvas");
    cropped.width = width;
    cropped.height = height;
    const context = cropped.getContext("2d");
    if (!context) return;
    context.drawImage(source, left, top, width, height, 0, 0, width, height);
    onUse({ url: cropped.toDataURL("image/png"), width, height, name: "Drawn signature" });
  }

  return <div className="signature-pad">
    <p className="crop-help">Draw with your mouse, pen, or touch.</p>
    <canvas ref={canvas} aria-label="Draw signature" width={960} height={300}
      onPointerDown={(event) => {
        if (busy || !event.isPrimary || event.button !== 0) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        draw(event);
      }}
      onPointerMove={(event) => { if (!busy && previous.current) draw(event); }}
      onLostPointerCapture={() => { previous.current = null; }} />
    <div className="crop-toolbar">
      <button type="button" className="secondary small" disabled={busy || empty} onClick={clear}>Clear drawing</button>
      <button type="button" className="secondary small" disabled={busy || empty} onClick={useSignature}>Use signature</button>
    </div>
  </div>;
}

export default function ImagePlacement({ preview, busy, run, signatureOnly = false }: { preview: Preview; busy: boolean; run: (action: PdfAction) => void; signatureOnly?: boolean }) {
  const placement = usePlacement();
  const [mode, setMode] = useState<"image" | "signature">(signatureOnly ? "signature" : "image");
  const [graphic, setGraphic] = useState<Graphic | null>(null);
  const [size, setSize] = useState("30");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");

  async function choose(file?: File) {
    if (!file) return;
    setLoading(true);
    setError("");
    try {
      setGraphic(await readGraphic(file));
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setLoading(false);
    }
  }

  return <section className="editor-panel" aria-label="Image placement">
    <h2>{signatureOnly ? "Signature placement" : "Image placement"}</h2>
    <form onSubmit={(event) => {
      event.preventDefault();
      if (busy || loading || !graphic) return;
      run({ kind: "add_image", position: placement.position, base64: graphic.url.split(",")[1], width_fraction: Number(size) / 100 });
    }}>
      <PlacementEditor {...placement} preview={preview} busy={busy || loading} settings={<>
      <fieldset disabled={busy || loading} className="editor-fields">
        <label>Source<select value={mode} onChange={(event) => {
          setMode(event.target.value === "signature" ? "signature" : "image");
          setGraphic(null);
          setError("");
        }}><option value="image">Upload image</option><option value="signature">Draw signature</option></select></label>
        {mode === "image" && <label>Image or signature file
          <input type="file" accept={acceptedTypes.join(",")} onChange={(event) => { void choose(event.target.files?.[0]); }} />
        </label>}
        <label>Width (% of page)<input type="number" min="1" max="100" step="any" value={size} onChange={(event) => setSize(event.target.value)} required /></label>
      </fieldset>
      {mode === "signature" && <SignaturePad busy={busy} onUse={setGraphic} />}
      {graphic && <p className="crop-help" role="status">{graphic.name} ready to place.</p>}
      {error && <p className="error-box" role="alert">{error}</p>}
      <div className="form-actions"><button className="primary" type="submit" disabled={busy || loading || !graphic}>{signatureOnly ? "Save filled and signed copy" : "Save PDF copy"}<Icon name="arrow" size={16} /></button></div>
      </>}>{() => graphic && (
        <span className="placed-photo" style={{
          width: `${Number(size)}cqw`, aspectRatio: `${graphic.width} / ${graphic.height}`,
          backgroundImage: `url("${graphic.url}")`,
        }} />
      )}</PlacementEditor>

    </form>
  </section>;
}
