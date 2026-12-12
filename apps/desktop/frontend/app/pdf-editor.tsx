"use client";

import { useId, useState } from "react";
import type { ToolId } from "./studio-tools";
import { AffectedPages, DocumentLayoutPreview } from "./page-review";
import { Icon } from "./studio-icon";
import type { Preview } from "./pdf-preview";
import type { Position, PlacementFont } from "./pdf-placement";
import RedactionEditor, { type RedactionAction } from "./redaction-editor";
import FormEditor, { type FillAction } from "./form-editor";
import MetadataEditor, { type MetadataAction } from "./metadata-editor";
import ProtectionEditor, { type ProtectionAction } from "./protection-editor";
import FinishEditor, { type FinishAction } from "./finish-editor";
import CropOptions, { edges, type Margins } from "./crop-options";
import PdfThumbnails from "./pdf-thumbnails";

const PAPER_SIZES = {
  A3: [841.89, 1190.55],
  A4: [595.28, 841.89],
  A5: [419.53, 595.28],
  Letter: [612, 792],
  Legal: [612, 1008],
} as const;

type CompressMode = "lossless" | "balanced" | "strong" | "custom";
type CompressionPreset = { kind: Exclude<CompressMode, "custom"> } | { kind: "custom"; jpeg_quality: number };

type PaperSize = keyof typeof PAPER_SIZES | "custom";

type BatchEffect = { kind: "compress" } | { kind: "watermark"; text: string } | { kind: "export_png"; dpi: number };
type OcrLanguage = "english" | "bangla" | "english_bangla";

export type PdfAction =
  | { kind: "batch"; effect: BatchEffect; order: number[] }
  | { kind: "remove_watermark" }
  | RedactionAction
  | FillAction
  | { kind: "ocr"; ranges: string | null; dpi: number; language: OcrLanguage }
  | MetadataAction
  | ProtectionAction
  | FinishAction
  | { kind: "office" }
  | { kind: "extract_images" }
  | { kind: "export_text"; page_breaks: boolean }
  | { kind: "raster"; ranges: string | null; dpi: number; format: { kind: "jpeg"; quality: number } | { kind: "png"; transparent: boolean } | { kind: "webp"; quality: number; lossless: boolean; transparent: boolean } }
  | { kind: "add_image"; position: Position; base64: string; width_fraction: number }
  | { kind: "add_text"; position: Position; text: string; font: PlacementFont; size_points: number; color: [number, number, number] }
  | { kind: "document"; paper: "a4" | "letter" }
  | { kind: "images"; order: number[]; width_points: number; height_points: number; margin_points: number; fill: boolean }
  | { kind: "merge"; order: number[] }
  | { kind: "extract"; ranges: string }
  | { kind: "remove"; ranges: string }
  | { kind: "reorder"; order: string }
  | { kind: "duplicate"; ranges: string; after: number }
  | { kind: "insert"; order: number[]; ranges: string | null; after: number }
  | { kind: "insert_blank"; page: number; before: boolean; width_points: number; height_points: number; count: number }
  | { kind: "reverse"; range: string | null }
  | { kind: "rotate"; degrees: number; ranges: string | null }
  | { kind: "split_every"; pages: number }
  | { kind: "split_ranges"; ranges: string }
  | ({ kind: "crop"; ranges: string | null } & Margins<number>)
  | { kind: "resize"; ranges: string | null; width_points: number; height_points: number }
  | { kind: "target_compression"; target_bytes: number; minimum_jpeg_quality: number | null }
  | { kind: "optimize"; fast_web_view: boolean; remove_metadata: boolean }
  | { kind: "compress"; mode: CompressionPreset };

type Props = {
  id: ToolId;
  order: number[];
  busy: boolean;
  preview: Preview;
  showThumbnails: boolean;
  setShowThumbnails: (open: boolean) => void;
  run: (action: PdfAction) => void;
};

function StandardEditor({ id, order, busy, run, preview, showThumbnails, setShowThumbnails }: Props) {
  const formId = useId();
  const [pageBreaks, setPageBreaks] = useState(true);
  const [webpLossless, setWebpLossless] = useState(false);
  const [transparent, setTransparent] = useState(false);
  const [batchKind, setBatchKind] = useState<BatchEffect["kind"]>("compress");
  const [batchWatermark, setBatchWatermark] = useState("");
  const [ocrLanguage, setOcrLanguage] = useState<OcrLanguage>("english");
  const [ocrDpi, setOcrDpi] = useState("300");
  const [dpi, setDpi] = useState("150");
  const [exportQuality, setExportQuality] = useState("90");
  const [ranges, setRanges] = useState("");
  const [mode, setMode] = useState<"default" | "range">("default");
  const [after, setAfter] = useState("0");
  const [margins, setMargins] = useState<Margins<string>>({ left: "0", top: "0", right: "0", bottom: "0" });
  const [imageMargin, setImageMargin] = useState("24");
  const [fillImage, setFillImage] = useState(false);
  const [rotation, setRotation] = useState(90);
  const [paper, setPaper] = useState<PaperSize>("A4");
  const [landscape, setLandscape] = useState(false);
  const [width, setWidth] = useState("");
  const [height, setHeight] = useState("");
  const [count, setCount] = useState("1");
  const [anchor, setAnchor] = useState("1");
  const [compressMode, setCompressMode] = useState<CompressMode>("lossless");
  const [jpegQuality, setJpegQuality] = useState("75");
  const [targetSize, setTargetSize] = useState("10");
  const [targetUnit, setTargetUnit] = useState<"KB" | "MB">("MB");
  const [allowJpeg, setAllowJpeg] = useState(false);
  const [fastWebView, setFastWebView] = useState(false);
  const [removeMetadata, setRemoveMetadata] = useState(false);
  const [before, setBefore] = useState(true);
  const text = ranges.trim();
  const rangeMode = mode === "range";
  const rangeNeeded = ["extract", "remove", "duplicate"].includes(id) || rangeMode;
  const optionalRange = id === "insert";
  const max = 0xffffffff;
  const isInteger = (value: string, min: number, limit: number) =>
    value !== "" && Number.isInteger(Number(value)) && Number(value) >= min && Number(value) <= limit;
  const validRange = /^\d+(?:\s*-\s*\d+)?(?:\s*,\s*\d+(?:\s*-\s*\d+)?)*$/.test(text);
  const dimensions = paper === "custom" ? [Number(width), Number(height)] : PAPER_SIZES[paper];
  const short = Math.min(...dimensions);
  const long = Math.max(...dimensions);
  const widthPoints = landscape ? long : short;
  const heightPoints = landscape ? short : long;
  let action: PdfAction | null = null;
  let submit = "";
  switch (id) {
    case "optimize":
      submit = "Save optimized PDF";
      action = { kind: "optimize", fast_web_view: fastWebView, remove_metadata: removeMetadata };
      break;
    case "target": {
      submit = "Compress to target";
      const targetBytes = Math.round(Number(targetSize) * (targetUnit === "MB" ? 1_000_000 : 1_000));
      if (Number.isSafeInteger(targetBytes) && targetBytes >= 1000 && (!allowJpeg || isInteger(jpegQuality, 1, 100))) {
        action = { kind: "target_compression", target_bytes: targetBytes, minimum_jpeg_quality: allowJpeg ? Number(jpegQuality) : null };
      }
      break;
    }
    case "compress":
      submit = compressMode === "lossless" ? "Compress losslessly" : "Compress PDF";
      if (compressMode !== "custom") {
        action = { kind: "compress", mode: { kind: compressMode } };
      } else if (isInteger(jpegQuality, 1, 100)) {
        action = { kind: "compress", mode: { kind: "custom", jpeg_quality: Number(jpegQuality) } };
      }
      break;
    case "extract-images":
      submit = "Extract images";
      action = { kind: "extract_images" };
      break;
    case "remove-watermark":
      submit = "Save PDF copy";
      action = { kind: "remove_watermark" };
      break;
    case "batch":
      submit = "Run batch";
      if (batchKind === "compress") action = { kind: "batch", order, effect: { kind: batchKind } };
      if (batchKind === "watermark" && batchWatermark.trim()) action = { kind: "batch", order, effect: { kind: batchKind, text: batchWatermark.trim() } };
      if (batchKind === "export_png" && isInteger(dpi, 36, 600)) action = { kind: "batch", order, effect: { kind: batchKind, dpi: Number(dpi) } };
      break;
    case "ocr":
      submit = "Save searchable PDF";
      if (isInteger(ocrDpi, 100, 400) && (!text || validRange)) action = { kind: "ocr", ranges: text || null, dpi: Number(ocrDpi), language: ocrLanguage };
      break;
    case "pdf-text":
      submit = "Save text file";
      action = { kind: "export_text", page_breaks: pageBreaks };
      break;
    case "pdf-jpg":
    case "pdf-png":
    case "pdf-webp": {
      submit = id === "pdf-jpg" ? "Export JPG pages" : id === "pdf-png" ? "Export PNG pages" : "Export WebP pages";
      const qualityRequired = id === "pdf-jpg" || (id === "pdf-webp" && !webpLossless);
      if (isInteger(dpi, 36, 600) && (!text || validRange) && (!qualityRequired || isInteger(exportQuality, 1, 100))) {
        const quality = qualityRequired ? Number(exportQuality) : 90;
        const format = id === "pdf-jpg" ? { kind: "jpeg" as const, quality }
          : id === "pdf-png" ? { kind: "png" as const, transparent }
          : { kind: "webp" as const, quality, lossless: webpLossless, transparent };
        action = { kind: "raster", ranges: text || null, dpi: Number(dpi), format };
      }
      break;
    }
    case "office":
      submit = "Export PDF";
      action = { kind: "office" };
      break;
    case "document":
      submit = "Export PDF";
      action = { kind: "document", paper: paper === "Letter" ? "letter" : "a4" };
      break;
    case "images": {
      submit = "Create PDF";
      const margin = Number(imageMargin);
      if (short >= 3 && long <= 14400 && imageMargin !== "" && margin >= 0 && short - 2 * margin >= 1) {
        action = { kind: "images", order, width_points: widthPoints, height_points: heightPoints, margin_points: margin, fill: fillImage };
      }
      break;
    }
    case "merge": submit = "Merge PDFs"; action = { kind: "merge", order }; break;
    case "extract": case "remove":
      submit = id === "extract" ? "Extract pages" : "Remove pages";
      if (validRange) action = { kind: id, ranges: text };
      break;
    case "split":
      submit = rangeMode ? "Split by ranges" : "Split PDF";
      if (rangeMode && validRange) action = { kind: "split_ranges", ranges: text };
      if (!rangeMode && isInteger(count, 1, max)) action = { kind: "split_every", pages: Number(count) };
      break;
    case "rotate":
      submit = rangeMode ? "Rotate selected pages" : "Rotate all pages";
      if (!rangeMode || validRange) action = { kind: "rotate", ranges: rangeMode ? text : null, degrees: rotation };
      break;
    case "crop": {
      submit = "Crop pages";
      const values = { left: Number(margins.left), top: Number(margins.top), right: Number(margins.right), bottom: Number(margins.bottom) };
      if ((!rangeMode || validRange) && edges.every((edge) => margins[edge] !== "" && Number.isFinite(values[edge]) && values[edge] >= 0)
        && edges.some((edge) => values[edge] > 0)) {
        action = { kind: "crop", ...values, ranges: rangeMode ? text : null };
      }
      break;
    }
    case "reverse":
      submit = rangeMode ? "Reverse one range" : "Reverse all pages";
      if (!rangeMode || (validRange && !text.includes(","))) action = { kind: "reverse", range: rangeMode ? text : null };
      break;
    case "duplicate":
      submit = "Duplicate selected pages";
      if (validRange && isInteger(after, 0, max)) action = { kind: "duplicate", ranges: text, after: Number(after) };
      break;
    case "insert":
      submit = "Insert pages";
      if ((!text || validRange) && isInteger(after, 0, max)) action = { kind: "insert", ranges: text || null, after: Number(after), order };
      break;
    case "reorder":
      submit = "Reorder pages";
      if (/^\d+(?:\s*,\s*\d+)*$/.test(text)) action = { kind: "reorder", order: text };
      break;
    case "resize":
      submit = "Resize pages";
      if ((!rangeMode || validRange) && short >= 3 && long <= 14400) {
        action = { kind: "resize", ranges: rangeMode ? text : null, width_points: widthPoints, height_points: heightPoints };
      }
      break;
    case "blank":
      submit = "Insert blank pages";
      if (isInteger(count, 1, 65535) && isInteger(anchor, 1, max) && short >= 3 && long <= 14400) {
        action = { kind: "insert_blank", page: Number(anchor), count: Number(count), before, width_points: widthPoints, height_points: heightPoints };
      }
      break;
  }

  return <section className="editor-panel" aria-label="Tool settings">
    <h2>{id === "compress" ? "Compression settings" : id === "merge" ? "Merge settings" : "Tool settings"}</h2>
    <form id={formId} onSubmit={(event) => { event.preventDefault(); if (!busy && action) run(action); }}>
      <fieldset disabled={busy} className="editor-fields">
        {id === "compress" && <>
          <label>Compression mode
            <select value={compressMode} onChange={(event) => setCompressMode(event.target.value as CompressMode)}>
              <option value="lossless">Lossless</option>
              <option value="balanced">Balanced (JPEG 85)</option>
              <option value="strong">Strong (JPEG 55)</option>
              <option value="custom">Custom JPEG quality</option>
            </select>
          </label>
          {compressMode === "custom" && <label>JPEG quality
            <input type="number" min="1" max="100" step="1" required value={jpegQuality} onChange={(event) => setJpegQuality(event.target.value)} />
          </label>}
        </>}
        {id === "target" && <>
          <label>Target size
            <input type="number" min={targetUnit === "KB" ? "1" : "0.001"} step="any" required value={targetSize} onChange={(event) => setTargetSize(event.target.value)} />
          </label>
          <label>Unit
            <select value={targetUnit} onChange={(event) => setTargetUnit(event.target.value as "KB" | "MB")}>
              <option value="KB">KB</option><option value="MB">MB</option>
            </select>
          </label>
          <div className="option-list">
            <label className="check-option"><input type="checkbox" checked={allowJpeg} onChange={(event) => setAllowJpeg(event.target.checked)} />
              <span>Allow JPEG image compression<small>May reduce image quality. Requires QPDF 12.1 or later.</small></span>
            </label>
            {allowJpeg && <label>Minimum JPEG quality
              <input type="number" min="1" max="100" step="1" required value={jpegQuality} onChange={(event) => setJpegQuality(event.target.value)} />
            </label>}
          </div>
        </>}
        {id === "optimize" && <div className="option-list">
          <p>Recompress streams and remove unreferenced objects while keeping page content at its original quality.</p>
          <label className="check-option"><input type="checkbox" checked={fastWebView} onChange={(event) => setFastWebView(event.target.checked)} />
            <span>Fast Web View<small>Allows supported PDF viewers to load the first page sooner. The file can grow.</small></span>
          </label>
          <label className="check-option"><input type="checkbox" checked={removeMetadata} onChange={(event) => setRemoveMetadata(event.target.checked)} />
            <span>Remove document metadata<small>Clears document properties and embedded XMP. Page content and annotations stay in the file.</small></span>
          </label>
        </div>}
        {id === "merge" && <p>Pages follow the file order shown above.</p>}
        {["split", "rotate", "reverse", "crop", "resize"].includes(id) && <label>{id === "split" ? "Split method" : "Apply to"}
          <select value={mode} onChange={(event) => setMode(event.target.value as typeof mode)}>
            <option value="default">{id === "split" ? "Fixed page count" : "All pages"}</option>
            <option value="range">{id === "reverse" ? "One page range" : "Page ranges"}</option>
          </select>
        </label>}
        {id === "split" && !rangeMode && <label>Pages per output file<input value={count} onChange={(e) => setCount(e.target.value)} type="number" min="1" max={max} required /></label>}
        {(rangeNeeded || optionalRange) && <label>{optionalRange ? "Pages from the second PDF" : "Page ranges"}
          <input value={ranges} onChange={(e) => setRanges(e.target.value)} placeholder={id === "reverse" ? "2-5" : "1, 3-5"} required={!optionalRange} />
          <small>{optionalRange ? "Leave blank to insert every page." : id === "reverse" ? "Enter one continuous range." : "Use commas for separate pages or ranges."}</small>
        </label>}
        {(id === "duplicate" || id === "insert") && <label>Insert after page<input value={after} onChange={(e) => setAfter(e.target.value)} type="number" min="0" max={max} required /><small>Use 0 to insert at the beginning.</small></label>}
        {id === "rotate" && <label>Clockwise rotation<select value={rotation} onChange={(e) => setRotation(Number(e.target.value))}>{[90, 180, 270].map((angle) => <option key={angle} value={angle}>{angle}°</option>)}</select></label>}
        {id === "reorder" && !showThumbnails && <label>Full page order<input value={ranges} onChange={(e) => setRanges(e.target.value)} placeholder="3, 1, 2" required /><small>Enter each page number once.</small></label>}
        {id === "blank" && <>
          <label>Position<select value={before ? "before" : "after"} onChange={(e) => setBefore(e.target.value === "before")}><option value="before">Before page</option><option value="after">After page</option></select></label>
          <label>Reference page<input type="number" min="1" max={max} value={anchor} onChange={(e) => setAnchor(e.target.value)} required /></label>
          <label>Blank page count<input type="number" min="1" max="65535" value={count} onChange={(e) => setCount(e.target.value)} required /></label>
        </>}
        {(id === "blank" || id === "resize" || id === "images") && <>
          <label>Page size<select value={paper} onChange={(e) => setPaper(e.target.value as PaperSize)}>{[...Object.keys(PAPER_SIZES), "custom"].map((s) => <option key={s} value={s}>{s === "custom" ? "Custom" : s}</option>)}</select></label>
          {paper === "custom" && <>
            <label>Width (pt)<input type="number" min="3" max="14400" step="any" value={width} onChange={(e) => setWidth(e.target.value)} required /></label>
            <label>Height (pt)<input type="number" min="3" max="14400" step="any" value={height} onChange={(e) => setHeight(e.target.value)} required /></label>
          </>}
          <label>Orientation<select value={landscape ? "landscape" : "portrait"} onChange={(e) => setLandscape(e.target.value === "landscape")}><option value="portrait">Portrait</option><option value="landscape">Landscape</option></select></label>
        </>}
        {id === "extract-images" && <p>Embedded photos are saved as JPEG when possible. Other images and separate masks are saved as PNG.</p>}
        {id === "remove-watermark" && <p>Removes PDF watermark annotations and watermarks added in this version of ByteCraft. Marks flattened into a page or scan stay visible.</p>}
        {id === "batch" && <>
          <label>Operation<select value={batchKind} onChange={(event) => setBatchKind(event.target.value as BatchEffect["kind"])}>
            <option value="compress">Lossless compression</option><option value="watermark">Add text watermark</option><option value="export_png">Export PNG pages</option>
          </select></label>
          {batchKind === "watermark" && <label>Watermark text<input value={batchWatermark} maxLength={200} required onChange={(event) => setBatchWatermark(event.target.value)} /><small>Centered diagonally on every page.</small></label>}
          {batchKind === "export_png" && <label>Resolution (DPI)<input type="number" min="36" max="600" value={dpi} onChange={(event) => setDpi(event.target.value)} required /></label>}
          <p className="crop-help">Each PDF gets its own folder. The batch can contain up to 200 pages in total.{batchKind === "compress" ? " Files that cannot be made smaller are copied as-is." : ""}</p>
        </>}
        {id === "ocr" && <>
          <label>Recognition language<select value={ocrLanguage} onChange={(event) => setOcrLanguage(event.target.value as OcrLanguage)}>
            <option value="english">English</option><option value="bangla">Bangla</option><option value="english_bangla">English and Bangla</option>
          </select></label>
          <label>Resolution (DPI)<input type="number" min="100" max="400" value={ocrDpi} onChange={(event) => setOcrDpi(event.target.value)} required /></label>
          <label>Pages<input value={ranges} onChange={(event) => setRanges(event.target.value)} placeholder="1, 3-5" /><small>Leave blank to check every page.</small></label>
          <p className="placement-text crop-help">Pages with selectable text are skipped. Recognition needs the matching Tesseract language data.</p>
        </>}
        {id === "pdf-text" && <div className="option-list">
          <label className="check-option"><input type="checkbox" checked={pageBreaks} onChange={(event) => setPageBreaks(event.target.checked)} />
            <span>Keep page breaks<small>Use form feeds to mark where each PDF page ends.</small></span>
          </label>
          <p>Extracts selectable text. Scanned pages require OCR.</p>
        </div>}
        {(id === "pdf-jpg" || id === "pdf-png" || id === "pdf-webp") && <>
          <label>Pages<input value={ranges} onChange={(event) => setRanges(event.target.value)} placeholder="1, 3-5" /><small>Leave blank to export every page.</small></label>
          <label>Resolution (DPI)<input type="number" min="36" max="600" value={dpi} onChange={(event) => setDpi(event.target.value)} required /></label>
          {id === "pdf-webp" && <label>Encoding<select value={webpLossless ? "lossless" : "lossy"} onChange={(event) => setWebpLossless(event.target.value === "lossless")}><option value="lossy">Lossy</option><option value="lossless">Lossless</option></select></label>}
          {(id === "pdf-jpg" || (id === "pdf-webp" && !webpLossless)) && <label>Image quality<input type="number" min="1" max="100" value={exportQuality} onChange={(event) => setExportQuality(event.target.value)} required /></label>}
          {id !== "pdf-jpg" && <label>Background<select value={transparent ? "transparent" : "white"} onChange={(event) => setTransparent(event.target.value === "transparent")}><option value="white">White</option><option value="transparent">Transparent</option></select></label>}
        </>}
        {id === "office" && <p>Uses LibreOffice to export the document’s print layout. Fonts and Office compatibility can affect the result.</p>}
        {id === "document" && <label>Base page size<select value={paper} onChange={(e) => setPaper(e.target.value as PaperSize)}><option value="A4">A4</option><option value="Letter">US Letter</option></select></label>}
        {id === "images" && <>
          <label>Margin (pt)<input type="number" min="0" step="any" value={imageMargin} onChange={(e) => setImageMargin(e.target.value)} required /></label>
          <label>Placement<select value={fillImage ? "fill" : "fit"} onChange={(e) => setFillImage(e.target.value === "fill")}><option value="fit">Fit whole image</option><option value="fill">Fill page area</option></select></label>
        </>}
      </fieldset>
      {action && ("ranges" in action || action.kind === "reverse") && id !== "insert" && (
        <AffectedPages ranges={"ranges" in action ? action.ranges : action.range} total={preview.pdf?.numPages} />
      )}
      {id === "document" && <p className="crop-help">Wide tables and charts get more page space automatically. Long tables repeat their headers across pages. Markdown supports Mermaid diagrams. Export uses a local Chromium, Chrome, or Edge installation.</p>}
      {id === "images" && <p className="crop-help">One page per file, in the order shown above. Fill can crop image edges. For TIFF files and animated images, only the first frame is used.</p>}
      {id === "target" && <p className="crop-help">ByteCraft tries lossless compression first. If it misses the target, the results show the smallest file found under your settings.</p>}
      {id === "compress" && <p className="crop-help">{compressMode === "lossless"
        ? "Keep text, vectors and image quality. ByteCraft saves a copy only if it is smaller."
        : "Recompress eligible images as JPEG while keeping their resolution. This can reduce image quality. Requires QPDF 12.1 or later."}</p>}
      {id === "resize" && <p className="crop-help">The new page is centered on the current visible area. Content keeps its original scale. Smaller pages can hide content, and larger pages can reveal previously cropped content.</p>}
      {id === "crop" && <CropOptions margins={margins} onMargins={setMargins} preview={preview} busy={busy} />}
    </form>
      {!showThumbnails && <div className="form-actions"><button className="primary" type="submit" form={formId} disabled={busy || !action}>{submit}<Icon name="arrow" size={16} /></button>
        {id === "document" && <DocumentLayoutPreview paper={paper === "Letter" ? "letter" : "a4"} disabled={busy} />}
        {id === "reorder" && <button className="secondary" type="button" disabled={busy} onClick={() => setShowThumbnails(true)}>Show thumbnails</button>}
      </div>}
    {id === "reorder" && showThumbnails && <PdfThumbnails preview={preview} busy={busy} onClose={() => setShowThumbnails(false)} onSave={(pages) => run({ kind: "reorder", order: pages.join(", ") })} />}
  </section>;
}

export default function PdfEditor(props: Props) {
  if (props.id === "redact") return <RedactionEditor busy={props.busy} preview={props.preview} run={props.run} />;
  if (props.id === "fill-sign") return <FormEditor busy={props.busy} preview={props.preview} run={props.run} />;
  if (props.id === "metadata") return <MetadataEditor busy={props.busy} run={props.run} />;
  if (props.id === "protect" || props.id === "unlock") return <ProtectionEditor id={props.id} busy={props.busy} run={props.run} />;
  return props.id === "text-watermark" || props.id === "image-watermark" || props.id === "page-numbers" || props.id === "header-footer"
    ? <FinishEditor id={props.id} preview={props.preview} busy={props.busy} run={props.run} />
    : <StandardEditor {...props} />;
}
