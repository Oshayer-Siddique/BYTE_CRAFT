import { useEffect, useRef } from "react";
import { Icon } from "./studio-icon";

export type SourceFile = { kind: "pdf" | "gif" | "svg" | "image" | "document" | "office"; name: string; bytes: number; reader_key: string | null };
export type PdfResult =
  | { kind: "protected"; path: string; pages: number; output_bytes: number }
  | { kind: "saved"; path: string; pages: number; output_bytes: number; compressed_from: number | null; jpeg_quality: number | null; target_bytes: number | null }
  | { kind: "text"; path: string; output_bytes: number }
  | { kind: "files"; path: string; files: number; output_bytes: number }
  | { kind: "split"; path: string; parts: number; output_bytes: number }
  | { kind: "no_savings"; input_bytes: number; target_bytes: number | null };

export function formatBytes(bytes: number) {
  if (bytes < 1024) return `${bytes.toLocaleString()} B`;
  const units = ["KiB", "MiB", "GiB", "TiB", "PiB"];
  let amount = bytes / 1024;
  let index = 0;
  while (amount >= 1024 && index < units.length - 1) { amount /= 1024; index++; }
  return `${amount.toLocaleString(undefined, { maximumFractionDigits: 1 })} ${units[index]}`;
}

function Measurement({ label, bytes }: { label: string; bytes: number }) {
  return <div><dt>{label}</dt><dd title={`${bytes.toLocaleString()} bytes`}>{formatBytes(bytes)}</dd></div>;
}

export default function ResultPanel({ result, selectedBytes, busy, onUse, onOpen }: { result: PdfResult; selectedBytes: number; busy: boolean; onUse: () => void; onOpen: (containingFolder: boolean) => void }) {
  const panel = useRef<HTMLElement>(null);
  useEffect(() => { panel.current?.scrollIntoView({ block: "nearest" }); }, [result]);
  const compressed = result.kind === "saved" && result.compressed_from !== null;
  const inputBytes = result.kind === "no_savings" ? result.input_bytes : result.kind === "saved" ? result.compressed_from ?? selectedBytes : selectedBytes;
  const target = result.kind === "saved" || result.kind === "no_savings" ? result.target_bytes : null;
  const achieved = result.kind === "saved" ? result.output_bytes : inputBytes;
  const savings = compressed ? inputBytes - result.output_bytes : 0;
  const percentage = savings > 0 ? (savings / inputBytes) * 100 : 0;
  const percentLabel = percentage > 0 && percentage < 0.1 ? "<0.1" : percentage.toLocaleString(undefined, { maximumFractionDigits: 1 });

  return <section ref={panel} className="result-panel" aria-label="Processing result">
    <div className="result-heading"><span className="result-check"><Icon name="check" size={17} /></span>
      <h2>{result.kind === "no_savings" ? "Original retained" : compressed ? "Compression complete" : result.kind === "split" ? "Split files saved" : result.kind === "files" ? "Files saved" : result.kind === "text" ? "Text saved" : result.kind === "protected" ? "Protected PDF saved" : "PDF saved"}</h2>
    </div>
    <dl className="result-measures">
      <Measurement label={compressed || result.kind === "no_savings" ? "Original size" : "Input at selection"} bytes={inputBytes} />
      {result.kind !== "no_savings" && <Measurement label={result.kind === "split" || result.kind === "files" ? "Combined output" : "Output size"} bytes={result.output_bytes} />}
      {target !== null && <Measurement label="Target size" bytes={target} />}
      {compressed && <div className="savings"><dt>Space saved</dt><dd title={`${savings.toLocaleString()} bytes`}>{percentLabel}% <small>({formatBytes(savings)})</small></dd></div>}
    </dl>
    {target !== null && <p className="crop-help">{achieved <= target
      ? result.kind === "no_savings" ? "The original already meets the target." : "Target met."
      : `The ${result.kind === "no_savings" ? "original" : "saved file"} is ${formatBytes(achieved - target)} above the target with these settings.`}</p>}
    {result.kind === "saved" && compressed && <p className="crop-help">{result.jpeg_quality === null
      ? "Lossless compression"
      : `JPEG quality ${result.jpeg_quality} for eligible images`}</p>}
    {result.kind !== "no_savings" && <div className="result-destination"><span>{result.kind === "split" || result.kind === "files" ? "Output folder" : "Saved file"}</span><p>{result.path}</p></div>}
    {result.kind !== "no_savings" && <div className="result-actions">
      <button className="secondary" disabled={busy} onClick={() => onOpen(false)}>Open output</button>
      {result.kind !== "split" && result.kind !== "files" && <button className="secondary" disabled={busy} onClick={() => onOpen(true)}>Show in folder</button>}
      {result.kind === "saved" && <button className="secondary" disabled={busy} onClick={onUse}>Use saved PDF<Icon name="arrow" size={15} /></button>}
    </div>}
  </section>;
}
