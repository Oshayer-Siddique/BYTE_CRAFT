"use client";

import type { MouseEvent, ReactNode } from "react";
import { PageCanvas, type Preview } from "./pdf-preview";

export function PageWorkspace({ pdf, page, onPage, busy, children, settings }: {
  pdf: Preview["pdf"]; page: number; onPage: (page: number) => void; busy: boolean;
  children: ReactNode; settings: ReactNode;
}) {
  const count = pdf?.numPages ?? 0;
  const first = Math.floor((page - 1) / 6) * 6 + 1;
  function choose(event: MouseEvent<HTMLButtonElement>) { onPage(Number(event.currentTarget.value)); }

  return <div className="pdf-workspace">
    {pdf && <nav className="workspace-filmstrip" aria-label="Pages">
      <button type="button" className="secondary small" disabled={busy || first <= 1} onClick={() => onPage(first - 1)}>Earlier pages</button>
      {Array.from({ length: Math.min(6, Math.max(0, count - first + 1)) }, (_, offset) => first + offset).map((number) =>
        <button key={number} type="button" value={number} aria-label={`Go to page ${number}`} aria-current={number === page ? "page" : undefined} disabled={busy} onClick={choose}>
          <span className="mini-sheet"><PageCanvas pdf={pdf} page={number} width={60} height={76} /></span>
          <span>{number}</span>
        </button>)}
      <button type="button" className="secondary small" disabled={busy || first + 6 > count} onClick={() => onPage(first + 6)}>Later pages</button>
    </nav>}
    <div className="workspace-preview">
      {pdf && <div className="crop-toolbar">
        <button type="button" className="secondary small" disabled={busy || page <= 1} onClick={() => onPage(page - 1)}>Previous page</button>
        <span>Page {page} of {count}</span>
        <button type="button" className="secondary small" disabled={busy || page >= count} onClick={() => onPage(page + 1)}>Next page</button>
      </div>}
      {children}
    </div>
    <div className="workspace-settings">{settings}</div>
  </div>;
}
