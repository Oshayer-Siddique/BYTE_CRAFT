"use client";

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { PageCanvas, type Preview } from "./pdf-preview";
import { Icon } from "./studio-icon";

const VIEW_PREFERENCE = "bytecraft.pdf-reader.view";

function preferredView(): "page" | "scroll" {
  try {
    return localStorage.getItem(VIEW_PREFERENCE) === "scroll" ? "scroll" : "page";
  } catch {
    return "page";
  }
}

export default function PdfReader({ name, preview: { pdf, error }, onClose }: { name: string; preview: Preview; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const area = useRef<HTMLDivElement>(null);
  const [page, setPage] = useState(1);
  const [jump, setJump] = useState("1");
  const [mode, setMode] = useState(preferredView);
  const activePage = useRef(1);
  const [zoom, setZoom] = useState(1);
  const [space, setSpace] = useState({ width: 0, height: 0 });
  const total = pdf?.numPages ?? 0;
  const first = Math.floor((page - 1) / 6) * 6 + 1;
  useEffect(() => {
    const modal = dialog.current;
    modal?.showModal();
    return () => { if (modal?.open) modal.close(); };
  }, []);
  useEffect(() => {
    if (!area.current) return;
    const observer = new ResizeObserver(([entry]) => {
      setSpace({ width: Math.max(1, Math.floor(entry.contentRect.width - 36)), height: Math.max(1, Math.floor(entry.contentRect.height - 36)) });
    });
    observer.observe(area.current);
    return () => observer.disconnect();
  }, []);
  const slot = Math.ceil(space.height * zoom) + 36;
  useLayoutEffect(() => {
    if (mode === "scroll" && space.height > 0) {
      area.current?.scrollTo(0, (activePage.current - 1) * slot);
    }
  }, [mode, slot, space.height]);

  function scrollPage() {
    if (mode !== "scroll" || !area.current || total < 1) return;
    const current = Math.min(total, Math.floor((area.current.scrollTop + area.current.clientHeight / 2) / slot) + 1);
    if (current !== activePage.current) {
      activePage.current = current;
      setPage(current);
      setJump(String(current));
    }
  }

  function go(next: number) {
    if (!Number.isInteger(next) || next < 1 || next > total) { setJump(String(page)); return; }
    activePage.current = next;
    setPage(next);
    setJump(String(next));
    area.current?.scrollTo(0, mode === "scroll" ? (next - 1) * slot : 0);
  }

  function jumpFromThumbnail(event: React.MouseEvent<HTMLButtonElement>) { go(Number(event.currentTarget.value)); }

  return <dialog ref={dialog} className="reader" aria-labelledby="reader-title"
    onClose={() => { if (!dialog.current?.open) onClose(); }}
    onKeyDown={(event) => {
      if (event.altKey || event.ctrlKey || event.metaKey || event.target instanceof HTMLInputElement || event.target instanceof HTMLSelectElement) return;
      const forward = event.key === "ArrowRight" || (mode === "page" && event.key === "PageDown");
      const back = event.key === "ArrowLeft" || (mode === "page" && event.key === "PageUp");
      if (forward || back) { event.preventDefault(); go(page + (forward ? 1 : -1)); }
    }}>
    <header className="reader-title"><Icon name="file" size={18} /><h2 id="reader-title">{name}</h2><button className="icon-button" aria-label="Close preview" onClick={() => dialog.current?.close()}><Icon name="close" size={20} /></button></header>
    <div className="reader-tools">
      <button className="icon-button" disabled={page <= 1} onClick={() => go(page - 1)} aria-label="Previous page"><Icon name="back" size={16} /></button>
      <form onSubmit={(event) => { event.preventDefault(); go(Number(jump)); }}><label>Page <input aria-label="Page number" type="number" min="1" max={total || 1} disabled={!pdf} value={jump} onChange={(e) => setJump(e.target.value)} onBlur={() => go(Number(jump))} /></label><span>of {total || "…"}</span></form>
      <button className="icon-button" disabled={!pdf || page >= total} onClick={() => go(page + 1)} aria-label="Next page"><Icon name="arrow" size={16} /></button>
      <label>View<select aria-label="Page view" disabled={!pdf} value={mode}
        onChange={(event) => {
          const next = event.target.value === "scroll" ? "scroll" : "page";
          setMode(next);
          try { localStorage.setItem(VIEW_PREFERENCE, next); } catch { /* Optional browser storage. */ }
          area.current?.scrollTo(0, 0);
        }}><option value="page">Single page</option><option value="scroll">Continuous scroll</option></select></label>
      <label className="reader-zoom">Zoom<select disabled={!pdf} value={zoom} onChange={(event) => setZoom(Number(event.target.value))}><option value="1">Fit page</option><option value="1.5">1.5×</option><option value="2">2×</option><option value="3">3×</option></select></label>
    </div>
    <div className="reader-body">
      <nav className="filmstrip" aria-label="Preview pages">
        {pdf && Array.from({ length: Math.min(6, total - first + 1) }, (_, i) => first + i).map((n) =>
          <button key={n} aria-label={`Go to page ${n}`} aria-current={n === page ? "page" : undefined} value={n} onClick={jumpFromThumbnail}><span className="mini-sheet"><PageCanvas pdf={pdf} page={n} width={65} height={82} /></span><span>{n}</span></button>)}
      </nav>
      <div className="reader-area" ref={area} onScroll={scrollPage} tabIndex={0} aria-label="PDF pages">
        {mode === "scroll" && pdf && space.width > 0
          ? <div className="reader-scroll">
            {Array.from({ length: total }, (_, index) => index + 1).map((number) => (
              <div className="reader-slot" key={number} style={{ height: slot }} aria-label={`Page ${number}`}>
                {Math.abs(page - number) <= 2 && <PageCanvas key={`${number}-${zoom}-${space.width}-${space.height}`}
                  pdf={pdf} page={number} width={space.width * zoom} height={space.height * zoom} />}
              </div>
            ))}
          </div>
          : <div className="reader-sheet" key={page}>
          {error ? <p className="error-box" role="alert">{error}</p> : pdf && space.width ? <PageCanvas key={`${page}-${zoom}-${space.width}-${space.height}`} pdf={pdf} page={page} width={space.width * zoom} height={space.height * zoom} /> : <p role="status">Loading PDF…</p>}
        </div>}
      </div>
    </div>
  </dialog>;
}
