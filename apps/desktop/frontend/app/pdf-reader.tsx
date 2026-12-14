"use client";

import { useEffect, useLayoutEffect, useMemo, useRef, useState, type MouseEvent } from "react";
import { PageCanvas, type Preview } from "./pdf-preview";
import { findPageMatches, maxMatches, type PdfMatch } from "./pdf-find";
import { Icon } from "./studio-icon";

const VIEW_PREFERENCE = "bytecraft.pdf-reader.view";
const HISTORY_KEY = "bytecraft.pdf-reader.positions";
const GAP = 36;
type Zoom = "page" | "width" | "1.5" | "2" | "3";
type Position = { key: string; page: number };

function positions(): Position[] {
  try {
    const value: unknown = JSON.parse(localStorage.getItem(HISTORY_KEY) ?? "[]");
    if (Array.isArray(value)) return value.filter((row) => row && typeof row.key === "string" && Number.isInteger(row.page) && row.page > 0);
  } catch { /* Browser storage is optional. */ }
  return [];
}

function preferredView(): "page" | "scroll" {
  try { return localStorage.getItem(VIEW_PREFERENCE) === "scroll" ? "scroll" : "page"; }
  catch { return "page"; }
}

export default function PdfReader({ name, readerKey, preview: { pdf, error }, onClose }: { name: string; readerKey: string | null; preview: Preview; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const area = useRef<HTMLDivElement>(null);
  const searchField = useRef<HTMLInputElement>(null);
  const searchButton = useRef<HTMLButtonElement>(null);
  const searchRun = useRef(0);
  const [storedPage, setStoredPage] = useState(() => positions().find((item) => item.key === readerKey)?.page ?? 1);
  const activePage = useRef(storedPage);
  const [jump, setJump] = useState<string | null>(null);
  const [mode, setMode] = useState(preferredView);
  const [zoom, setZoom] = useState<Zoom>("page");
  const [ratios, setRatios] = useState<{ doc: NonNullable<Preview["pdf"]>; values: Record<number, number> } | null>(null);
  const [space, setSpace] = useState({ width: 0, height: 0 });
  const [searchOpen, setSearchOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [matches, setMatches] = useState<PdfMatch[]>([]);
  const [matchIndex, setMatchIndex] = useState(0);
  const [findStatus, setFindStatus] = useState("");
  const total = pdf?.numPages ?? 0;
  const page = total ? Math.min(storedPage, total) : storedPage;
  const first = Math.floor((page - 1) / 6) * 6 + 1;
  const scale = zoom === "page" || zoom === "width" ? 1 : Number(zoom);
  const width = space.width * scale;
  const pageSizes = zoom === "width" && ratios?.doc === pdf ? ratios.values : null;
  const { heights, offsets } = useMemo(() => {
    const heights = Array.from({ length: total }, (_, index) => zoom === "width"
      ? Math.min(5200, Math.ceil(width * (pageSizes?.[index] || Math.SQRT2)))
      : Math.ceil(space.height * scale));
    const offsets = [0];
    for (const height of heights) offsets.push(offsets[offsets.length - 1] + height + GAP);
    return { heights, offsets };
  }, [total, zoom, width, pageSizes, space.height, scale]);
  const pageOffset = offsets[Math.max(0, page - 1)] ?? 0;
  const layoutKey = `${mode}-${zoom}-${space.width}-${space.height}-${total}`;

  useEffect(() => {
    const modal = dialog.current;
    modal?.showModal();
    return () => { if (modal?.open) modal.close(); };
  }, []);
  useEffect(() => {
    const element = area.current;
    if (!element) return;
    const observer = new ResizeObserver(([entry]) => {
      setSpace({ width: Math.max(1, Math.floor(entry.contentRect.width - GAP)), height: Math.max(1, Math.floor(entry.contentRect.height - GAP)) });
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  useEffect(() => {
    if (!pdf || zoom !== "width") return;
    let live = true;
    const radius = mode === "scroll" ? 2 : 0;
    const missing = Array.from({ length: 2 * radius + 1 }, (_, i) => page - radius + i)
      .filter(n => n >= 1 && n <= total && pageSizes?.[n - 1] === undefined);
    if (missing.length) {
      void Promise.all(missing.map(async (number) => {
        try {
          const { width, height } = (await pdf.getPage(number)).getViewport({ scale: 1 });
          return [number - 1, width > 0 && height > 0 ? height / width : Math.SQRT2];
        } catch { return [number - 1, Math.SQRT2]; }
      })).then((items) => {
        if (live) setRatios(current => ({ doc: pdf, values: {
          ...(current?.doc === pdf ? current.values : {}),
          ...Object.fromEntries(items),
        } }));
      });
    }
    return () => { live = false; };
  }, [pdf, zoom, mode, page, total, pageSizes]);
  const previousLayout = useRef({ key: "", sizes: pageSizes, offsets });
  useLayoutEffect(() => {
    const previous = previousLayout.current;
    previousLayout.current = { key: layoutKey, sizes: pageSizes, offsets };
    const element = area.current;
    if (!element) return;
    if (previous.key !== layoutKey || activePage.current !== page) {
      activePage.current = page;
      element.scrollTo(0, mode === "scroll" ? pageOffset : 0);
    } else if (mode === "scroll" && previous.sizes !== pageSizes) {
      const previousOffset = previous.offsets[page - 1] ?? pageOffset;
      if (previousOffset !== pageOffset) element.scrollTop += pageOffset - previousOffset;
    }
  }, [layoutKey, pageSizes, mode, page, pageOffset, offsets]);
  useLayoutEffect(() => { if (searchOpen) searchField.current?.focus(); }, [searchOpen]);
  useEffect(() => {
    if (!readerKey || !total) return;
    try {
      const history = positions().filter((item) => item.key !== readerKey).slice(0, 79);
      localStorage.setItem(HISTORY_KEY, JSON.stringify([{ key: readerKey, page }, ...history]));
    } catch { /* Reader remains available without storage. */ }
  }, [page, readerKey, total]);
  useEffect(() => () => { searchRun.current++; }, []);

  function scrollPage() {
    if (mode !== "scroll" || !area.current || !total) return;
    const element = area.current;
    const cursor = element.scrollTop + Math.min(element.clientHeight / 2, (heights[activePage.current - 1] ?? 0) / 2 + GAP / 2);
    let current = total;
    for (let number = 1; number <= total; number++) {
      if (cursor < offsets[number]) { current = number; break; }
    }
    if (current === activePage.current) return;
    activePage.current = current;
    setStoredPage(current);
    setJump(null);
  }

  function go(next: number) {
    setJump(null);
    if (!Number.isInteger(next) || next < 1 || next > total) return;
    activePage.current = next;
    setStoredPage(next);
    const element = area.current;
    if (!element) return;
    const slot = element.querySelector(`[data-reader-page="${next}"]`);
    const top = slot ? element.scrollTop + slot.getBoundingClientRect().top - element.getBoundingClientRect().top : 0;
    element.scrollTo(0, top);
  }

  function goThumbnail(event: MouseEvent<HTMLButtonElement>) { go(Number(event.currentTarget.value)); }

  function selectMatch(next: number) {
    if (!matches.length) return;
    const index = (next + matches.length) % matches.length;
    setMatchIndex(index);
    go(matches[index].page);
  }

  function closeFind() {
    searchRun.current++;
    setSearchOpen(false);
    setMatches([]);
    setFindStatus("");
    searchButton.current?.focus();
  }

  async function search() {
    if (!pdf) return;
    const term = query.trim().toLocaleLowerCase().replace(/\s/gu, " ");
    if (!term) return;
    const request = ++searchRun.current;
    setMatches([]);
    setMatchIndex(0);
    setFindStatus("Searching…");
    const found: PdfMatch[] = [];
    try {
      for (let number = 1; request === searchRun.current && number <= pdf.numPages && found.length < maxMatches; number++) {
        const source = await pdf.getPage(number);
        found.push(...await findPageMatches(source, term, maxMatches - found.length));
      }
      if (request !== searchRun.current) return;
      setMatches(found);
      setFindStatus(found.length ? "" : "No matches. Scanned pages may need OCR.");
      if (found.length) {
        const index = found.findIndex((match) => match.page >= activePage.current);
        const selected = Math.max(0, index);
        setMatchIndex(selected);
        go(found[selected].page);
      }
    } catch {
      if (request === searchRun.current) setFindStatus("Could not finish searching this PDF.");
    }
  }

  function renderPage(number: number) {
    if (!pdf) return null;
    return <PageCanvas key={`${number}-${layoutKey}-${heights[number - 1]}`} pdf={pdf} page={number} priority width={width} height={heights[number - 1]}
      overlay={<div className="reader-highlights" aria-hidden="true">
        {matches.map((match, index) => match.page === number && match.rectangles.map((rect, part) => (
          <span className={index === matchIndex ? "current" : ""} key={`${index}-${part}`} style={{
            left: `${rect.x * 100}%`, top: `${rect.y * 100}%`, width: `${rect.width * 100}%`, height: `${rect.height * 100}%`,
          }} />
        )))}
      </div>} />;
  }
  useLayoutEffect(() => {
    if (!matches.length) return;
    const frame = area.current;
    if (!frame) return;
    function reveal() {
      const target = frame?.querySelector(".reader-highlights .current");
      if (!target || !frame) return;
      const viewport = frame.getBoundingClientRect();
      const bounds = target.getBoundingClientRect();
      if (bounds.height && (bounds.top < viewport.top || bounds.bottom > viewport.bottom)) {
        frame.scrollTop += bounds.top - viewport.top - viewport.height / 3;
      }
    }
    reveal();
    const observer = new MutationObserver(reveal);
    observer.observe(frame, { subtree: true, attributes: true, attributeFilter: ["hidden"] });
    return () => observer.disconnect();
  }, [matchIndex, matches, page, layoutKey]);

  return <dialog ref={dialog} className="reader" aria-labelledby="reader-title"
    onClose={() => { if (!dialog.current?.open) onClose(); }}
    onKeyDown={(event) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "f") {
        event.preventDefault();
        setSearchOpen(true);
        searchField.current?.focus();
        return;
      }
      if (event.key === "Escape" && searchOpen) { event.preventDefault(); closeFind(); return; }
      if (event.altKey || event.ctrlKey || event.metaKey || event.target instanceof HTMLInputElement || event.target instanceof HTMLSelectElement) return;
      const forward = event.key === "ArrowRight" || (mode === "page" && event.key === "PageDown");
      const back = event.key === "ArrowLeft" || (mode === "page" && event.key === "PageUp");
      if (forward || back) { event.preventDefault(); go(page + (forward ? 1 : -1)); }
    }}>
    <header className="reader-title"><Icon name="file" size={18} /><h2 id="reader-title">{name}</h2><button className="icon-button" aria-label="Close preview" onClick={() => dialog.current?.close()}><Icon name="close" size={20} /></button></header>
    <div className="reader-tools">
      <button className="icon-button" disabled={page <= 1} onClick={() => go(page - 1)} aria-label="Previous page"><Icon name="back" size={16} /></button>
      <form onSubmit={(event) => { event.preventDefault(); go(Number(jump ?? page)); }}><label>Page <input aria-label="Page number" type="number" min="1" max={total || 1} disabled={!pdf} value={jump ?? page} onChange={(e) => setJump(e.target.value)} onBlur={() => { if (jump !== null) go(Number(jump)); }} /></label><span>of {total || "…"}</span></form>
      <button className="icon-button" disabled={!pdf || page >= total} onClick={() => go(page + 1)} aria-label="Next page"><Icon name="arrow" size={16} /></button>
      <label>View<select aria-label="Page view" disabled={!pdf} value={mode} onChange={(event) => {
        const next = event.target.value === "scroll" ? "scroll" : "page";
        setMode(next);
        try { localStorage.setItem(VIEW_PREFERENCE, next); } catch { /* Browser storage is optional. */ }
      }}><option value="page">Single page</option><option value="scroll">Continuous scroll</option></select></label>
      <button ref={searchButton} className="secondary small" disabled={!pdf} aria-keyshortcuts="Control+F Meta+F" aria-expanded={searchOpen} onClick={() => searchOpen ? closeFind() : setSearchOpen(true)}><Icon name="search" size={16} />Find</button>
      <label className="reader-zoom">Zoom<select disabled={!pdf} value={zoom} onChange={(event) => setZoom(event.target.value as Zoom)}><option value="page">Fit page</option><option value="width">Fit width</option><option value="1.5">1.5×</option><option value="2">2×</option><option value="3">3×</option></select></label>
    </div>
    {searchOpen && <form className="reader-find" onSubmit={(event) => { event.preventDefault(); if (matches.length) selectMatch(matchIndex + 1); else void search(); }}>
      <input ref={searchField} aria-label="Find in PDF" type="search" maxLength={200} value={query} onChange={(event) => {
        searchRun.current++;
        setQuery(event.target.value); setMatches([]); setFindStatus("");
      }} placeholder="Find in PDF" />
      <button className="secondary small" type="submit" disabled={!query.trim() || !pdf}>{matches.length ? "Next match" : "Search"}</button>
      <button className="secondary small" type="button" disabled={!matches.length} onClick={() => selectMatch(matchIndex - 1)}>Previous match</button>
      <span role="status">{findStatus || (matches.length ? `${matchIndex + 1} of ${matches.length}${matches.length === maxMatches ? "+" : ""}` : "")}</span>
      <button className="icon-button" type="button" aria-label="Close Find" onClick={closeFind}><Icon name="close" size={16} /></button>
    </form>}
    <div className="reader-body">
      <nav className="filmstrip" aria-label="Preview pages">
        {pdf && Array.from({ length: Math.min(6, total - first + 1) }, (_, i) => first + i).map((n) =>
          <button key={n} aria-label={`Go to page ${n}`} aria-current={n === page ? "page" : undefined} value={n} onClick={goThumbnail}><span className="mini-sheet"><PageCanvas pdf={pdf} page={n} width={65} height={82} /></span><span>{n}</span></button>)}
      </nav>
      <div className="reader-area" ref={area} onScroll={scrollPage} tabIndex={0} aria-label="PDF pages">
        {mode === "scroll" && pdf && space.width > 0
          ? <div className="reader-scroll">
            {heights.map((height, index) => (
              <div className="reader-slot" key={index + 1} style={{ height: height + GAP }} data-reader-page={index + 1} aria-label={`Page ${index + 1}`}>
                {Math.abs(page - index - 1) <= 1 && renderPage(index + 1)}
              </div>
            ))}
          </div>
          : <div className="reader-sheet" key={page}>
          {error ? <p className="error-box" role="alert">{error}</p> : pdf && space.width ? renderPage(page) : <p role="status">Loading PDF…</p>}
        </div>}
      </div>
    </div>
  </dialog>;
}
