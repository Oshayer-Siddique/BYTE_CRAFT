"use client";

import { useRef, useState } from "react";
import { PageCanvas, type Preview } from "./pdf-preview";

const PAGE_GROUP_SIZE = 8;
type Props = {
  busy: boolean;
  preview: Preview;
  onSave: (order: number[]) => void;
  onClose: () => void;
};

export default function PdfThumbnails({ busy, onSave, onClose, preview: { pdf, error } }: Props) {
  const [customOrder, setCustomOrder] = useState<number[] | null>(null);
  const order = customOrder ?? Array.from({ length: pdf?.numPages ?? 0 }, (_, i) => i + 1);
  const [group, setGroup] = useState(0);
  const dragged = useRef<number | null>(null);
  const start = group * PAGE_GROUP_SIZE;

  function move(from: number, to: number) {
    if (from === to || from < 0 || to < 0 || from >= order.length || to >= order.length) return;
    const next = [...order];
    const [page] = next.splice(from, 1);
    next.splice(to, 0, page);
    setCustomOrder(next);
  }

  const action = "secondary small";

  return (
    <section aria-label="PDF thumbnail order" className="thumb-editor">
      <div className="flex flex-wrap items-center gap-3">
        <button className={action} onClick={onClose} disabled={busy}>Close thumbnails</button>
        {pdf && (
          <button className={action} onClick={() => onSave(order)} disabled={busy}>
            Save thumbnail order
          </button>
        )}
      </div>
      {error ? <p role="alert" className="error-box">{error}</p> : !pdf ? (
        <p role="status" className="text-sm">Loading PDF thumbnails…</p>
      ) : (
        <>
          <ol className="thumb-grid" start={start + 1}>
            {order.slice(start, start + PAGE_GROUP_SIZE).map((page, offset) => {
              const position = start + offset;
              return (
                <li key={page} data-page={page} className="thumb-item">
                  <div
                    draggable={!busy}
                    className="cursor-grab"
                    onDragStart={(event) => {
                      dragged.current = position;
                      event.dataTransfer.effectAllowed = "move";
                      event.dataTransfer.setData("text/plain", String(page));
                    }}
                    onDragEnd={() => { dragged.current = null; }}
                    onDragOver={(event) => { if (!busy && dragged.current !== null) event.preventDefault(); }}
                    onDrop={(event) => {
                      if (dragged.current === null || busy) return;
                      event.preventDefault();
                      move(dragged.current, position);
                      dragged.current = null;
                    }}
                  >
                    <div className="thumb-canvas"><PageCanvas pdf={pdf} page={page} /></div>
                    <div className="my-2 text-sm">Page {page}</div>
                  </div>
                  <div className="flex flex-wrap gap-1">
                    <button className={action} onClick={() => move(position, position - 1)} disabled={busy || position === 0} aria-label={`Move page ${page} earlier`}>Earlier</button>
                    <button className={action} onClick={() => move(position, position + 1)} disabled={busy || position === order.length - 1} aria-label={`Move page ${page} later`}>Later</button>
                  </div>
                </li>
              );
            })}
          </ol>
          {order.length > PAGE_GROUP_SIZE && (
            <div className="flex items-center gap-3 text-sm">
              <button className={action} onClick={() => setGroup(group - 1)} disabled={busy || group === 0}>Previous thumbnails</button>
              <span>{start + 1}–{Math.min(start + PAGE_GROUP_SIZE, order.length)} of {order.length}</span>
              <button className={action} onClick={() => setGroup(group + 1)} disabled={busy || start + PAGE_GROUP_SIZE >= order.length}>Next thumbnails</button>
            </div>
          )}
        </>
      )}
    </section>
  );
}
