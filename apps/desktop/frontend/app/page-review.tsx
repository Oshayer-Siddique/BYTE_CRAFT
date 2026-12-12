"use client";

import { invoke } from "@tauri-apps/api/core";
import { useState } from "react";
import PdfReader from "./pdf-reader";
import { usePdfPreview } from "./pdf-preview";

export function AffectedPages({ ranges, total }: { ranges: string | null; total?: number }) {
  if (!ranges) return <p className="page-review">Applies to all {total ? `${total} ${total === 1 ? "page" : "pages"}` : "pages"}.</p>;
  if (!/^\d+(?:\s*-\s*\d+)?(?:\s*,\s*\d+(?:\s*-\s*\d+)?)*$/.test(ranges)) return null;
  const groups = ranges.split(",").map((value) => value.split("-").map(Number));
  if (groups.some(([start, end = start]) => start < 1 || end < start || end > (total ?? 0xffffffff))) {
    return <p className="page-review" role="status">Check the page numbers and make sure each range starts before it ends.</p>;
  }
  const selected = total ? Array.from({ length: total }, (_, index) => index + 1)
    .filter((page) => groups.some(([start, end = start]) => page >= start && page <= end)).length : 0;
  return <p className="page-review">Selected {selected === 1 ? "page" : "pages"}{selected > 0 && ` (${selected} of ${total})`} <strong>{ranges}</strong></p>;
}

export function DocumentLayoutPreview({ paper, disabled }: { paper: "a4" | "letter"; disabled: boolean }) {
  const [open, setOpen] = useState(false);
  const preview = usePdfPreview(open, 0, undefined, paper);
  async function close() {
    setOpen(false);
    if (!preview.pdf && !preview.error) {
      try { await invoke("cancel_document_preview"); } catch { /* Preview is also time-bounded. */ }
    }
  }
  return <>
    <button className="secondary" type="button" disabled={disabled || open} onClick={() => setOpen(true)}>Preview layout</button>
    {open && <PdfReader name="Export layout" readerKey={null} preview={preview} onClose={() => { void close(); }} />}
  </>;
}
