"use client";

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useEffectEvent, useRef, useState } from "react";
import { formatBytes } from "./pdf-result";
import { Icon, type IconName } from "./studio-icon";

const tasks = {
  word: { label: "Word documents", hint: "Word, OpenDocument, and rich text", icon: "office", accepts: ["docx", "doc", "odt", "rtf", "txt", "html"], outputs: ["docx", "odt", "doc", "rtf", "txt", "html", "pdf"] },
  spreadsheet: { label: "Spreadsheets", hint: "Workbooks and delimited tables", icon: "grid", accepts: ["xlsx", "xls", "ods", "csv", "tsv"], outputs: ["xlsx", "ods", "xls", "csv", "tsv", "pdf"] },
  presentation: { label: "Presentations", hint: "PowerPoint and OpenDocument slides", icon: "layers", accepts: ["pptx", "ppt", "odp"], outputs: ["pptx", "odp", "ppt", "pdf"] },
  markdown: { label: "Markdown", hint: "Publish or share a Markdown file", icon: "document", accepts: ["md"], outputs: ["html", "pdf", "docx", "txt"] },
  text: { label: "HTML & text", hint: "Prepare a web page or plain text", icon: "pdf-text", accepts: ["html", "txt", "rtf"], outputs: ["txt", "html", "rtf", "pdf"] },
} satisfies Record<string, { label: string; hint: string; icon: IconName; accepts: string[]; outputs: string[] }>;

type Task = keyof typeof tasks;
type Source = { name: string; bytes: number; format: string; preview: string | null; sheets: string[] };
type Result = { path: string; bytes: number };
const label: Record<string, string> = {
  docx: "Word document", doc: "Word 97–2003", odt: "OpenDocument Text", rtf: "Rich Text",
  html: "Web page", txt: "Plain text", pdf: "PDF document", xlsx: "Excel workbook",
  xls: "Excel 97–2003", ods: "OpenDocument Spreadsheet", csv: "Comma-separated values",
  tsv: "Tab-separated values", pptx: "PowerPoint presentation", ppt: "PowerPoint 97–2003", odp: "OpenDocument Presentation",
};

function available(task: Task, format: string) {
  return tasks[task].outputs.filter(output => output !== format
    && !(output === "pdf" && ["rtf", "csv", "tsv"].includes(format)));
}

function defaultTask(format: string): Task {
  if (format === "md") return "markdown";
  if (["txt", "html"].includes(format)) return "text";
  return (Object.keys(tasks) as Task[]).find(task => tasks[task].accepts.includes(format)) ?? "word";
}

function usesOffice(source: string, target: string) {
  return !((target === "pdf" && ["html", "txt", "md"].includes(source))
    || (source === "md" && ["html", "txt"].includes(target)) || (source === "txt" && target === "html"));
}

export default function DocStudio({ desktop, onBusy }: { desktop: boolean; onBusy: (value: boolean) => void }) {
  const [task, setTask] = useState<Task>("word");
  const [source, setSource] = useState<Source | null>(null);
  const [target, setTarget] = useState("");
  const [sheet, setSheet] = useState("1");
  const [letter, setLetter] = useState(false);
  const [office, setOffice] = useState<boolean | null>(null);
  const [busy, setBusy] = useState(false);
  const [stage, setStage] = useState("");
  const [cancelled, setCancelled] = useState(false);
  const [drag, setDrag] = useState(false);
  const [error, setError] = useState("");
  const [result, setResult] = useState<Result | null>(null);
  const resultPanel = useRef<HTMLDivElement>(null);
  const lock = useRef(false);
  const options = source ? available(task, source.format) : [];
  const flat = target === "csv" || target === "tsv";
  const workbook = source && ["xlsx", "xls", "ods"].includes(source.format);
  const textPdf = target === "pdf" && source && ["md", "html", "txt"].includes(source.format);
  const requiresOffice = Boolean(source && target && usesOffice(source.format, target));
  const badSheet = flat && workbook && (!Number.isInteger(Number(sheet)) || Number(sheet) < 1 || Number(sheet) > (source.sheets.length || 256));

  function start(message: string) {
    if (lock.current) return false;
    lock.current = true;
    setBusy(true);
    setError("");
    setStage(message);
    onBusy(true);
    return true;
  }

  function finish() {
    lock.current = false;
    setBusy(false);
    setCancelled(false);
    onBusy(false);
  }

  async function open(dropped = false) {
    if (!start("Choose a source file")) return;
    try {
      const file = await invoke<Source | null>("select_doc_source", { dropped });
      if (!file) return;
      const next = tasks[task].accepts.includes(file.format) ? task : defaultTask(file.format);
      setSource(file);
      setTask(next);
      setTarget(available(next, file.format)[0] ?? "");
      setSheet("1");
      setResult(null);
    } catch (cause) { setError(String(cause)); }
    finally { finish(); }
  }

  const onDrag = useEffectEvent((phase: string) => {
    if (document.querySelector(".workflow-dialog[open]")) return;
    setDrag(phase === "enter" && !lock.current);
    if (phase === "drop") void open(true);
  });

  useEffect(() => {
    if (!desktop) return;
    let active = true;
    void invoke<boolean>("doc_office_available").then(value => { if (active) setOffice(value); }, () => { if (active) setOffice(false); });
    const subscriptions = [
      listen<string>("studio-file-drag", ({ payload }) => { if (active) onDrag(payload); }),
      listen<string>("doc-job-stage", ({ payload }) => { if (active) setStage(payload); }),
    ].map(subscription => subscription.catch(() => undefined));
    return () => { active = false; for (const subscription of subscriptions) void subscription.then(stop => stop?.()); };
  }, [desktop]);

  useEffect(() => { if (result) resultPanel.current?.focus(); }, [result]);

  function chooseTask(next: Task) {
    setTask(next);
    setResult(null);
    setError("");
    if (source && tasks[next].accepts.includes(source.format)) setTarget(available(next, source.format)[0] ?? "");
    else { setSource(null); setTarget(""); }
    setSheet("1");
  }

  async function convert() {
    if (!source || !target || !start("Choose where to save the copy")) return;
    setResult(null);
    try { setResult(await invoke<Result | null>("run_doc_job", { request: { target, sheet: flat ? Number(sheet) : null, letter } })); }
    catch (cause) { setError(String(cause)); }
    finally { finish(); }
  }

  async function cancel() {
    try { setCancelled(await invoke<boolean>("cancel_doc_job")); }
    catch (cause) { setError(String(cause)); }
  }

  return <div className="doc-studio">
    {drag && <div className="drop-overlay"><div><Icon name="folder" size={32} /><strong>Drop one document here</strong></div></div>}
    <nav className="doc-tools" aria-label="DOC Studio tools">
      {(Object.keys(tasks) as Task[]).map(key => <button key={key} disabled={busy} aria-pressed={key === task} onClick={() => chooseTask(key)}>
        <Icon name={tasks[key].icon} size={18} /><span><strong>{tasks[key].label}</strong><small>{tasks[key].hint}</small></span>
      </button>)}
    </nav>
    <div className="doc-workspace">
      <section className="doc-source" aria-label="Source document">
        {source ? <>
          <header><span className="doc-file-icon"><Icon name={tasks[task].icon} size={23} /></span>
            <div><h2>{source.name}</h2><p>{source.format.toUpperCase()} · {formatBytes(source.bytes)}{source.sheets.length ? ` · ${source.sheets.length} worksheets` : ""}</p></div>
            <button className="secondary" disabled={busy} onClick={() => void open()}>Change file</button>
          </header>
          {source.preview && <details className="doc-preview" open><summary>Source excerpt</summary><pre>{source.preview}</pre></details>}
          {source.sheets.length > 0 && <div className="doc-sheet-list"><h3>Worksheets</h3><ol>
            {source.sheets.map((name, index) => <li key={index}>{name}</li>)}
          </ol></div>}
          {!source.preview && !source.sheets.length && <p className="crop-help">Choose an output to review what the conversion supports.</p>}
        </> : <div className="doc-intake">
          <span className="doc-file-icon"><Icon name={tasks[task].icon} size={30} /></span>
          <h2>Open a document</h2><p>Drop a file here or pick one from your device.</p>
          <button className="primary" disabled={!desktop || busy} onClick={() => void open()}><Icon name="folder" size={16} />Choose file</button>
          <small>{tasks[task].accepts.map(value => value.toUpperCase()).join(" · ")}</small>
        </div>}
      </section>
      <form className="doc-settings" onSubmit={event => { event.preventDefault(); void convert(); }}>
        <h2>Save as</h2>
        {source ? <>
          <label>Output format<select value={target} disabled={busy} onChange={event => { setTarget(event.target.value); setResult(null); }}>
            {options.map(format => <option key={format} value={format}>{format.toUpperCase()} · {label[format]}</option>)}
          </select></label>
          {flat && workbook && <label>Worksheet to export
            {source.sheets.length > 0 ? <select value={sheet} disabled={busy} onChange={event => setSheet(event.target.value)}>
              {source.sheets.map((name, index) => <option key={index} value={index + 1}>{index + 1} · {name}</option>)}
            </select> : <input type="number" value={sheet} min={1} max={256} required disabled={busy} onChange={event => setSheet(event.target.value)} />}
          </label>}
          {textPdf && <label>Base page size<select value={letter ? "letter" : "a4"} disabled={busy} onChange={event => setLetter(event.target.value === "letter")}>
            <option value="a4">A4</option><option value="letter">US Letter</option>
          </select></label>}
          <div className="doc-notice" aria-live="polite">
            {flat ? "CSV and TSV save text and displayed values from one sheet. Formulas, charts, formatting, and other sheets are omitted."
              : target === "txt" ? "Plain text keeps readable content and removes layout, styling, and images."
              : target === "html" ? "HTML keeps basic structure and tables. Scripts, embedded images, and external resources are removed."
              : textPdf && source.format === "md" ? "Pages stay portrait. Wide tables wrap or stack and wide Mermaid flowcharts can run top to bottom."
              : textPdf ? "HTML tables and charts can use a wider page when needed."
              : target === "pdf" ? "PDF preserves the printed view rather than editable document elements."
              : ["doc", "xls", "ppt"].includes(target) ? "Older Office formats have fewer features. Review the copy for changes to layout and embedded content."
              : "Fonts, layout, or advanced features can change when converting between formats."}
          </div>
          {requiresOffice && office === false && <p className="error-box" role="status">Install LibreOffice to use this conversion. Markdown to HTML and plain text can run without it.</p>}
        </> : <p className="crop-help">Compatible outputs appear after you open a file.</p>}
        <button type="submit" className="primary" disabled={!desktop || busy || !source || !target || badSheet || (requiresOffice && office !== true)}>
          Save {target ? target.toUpperCase() : ""} copy <Icon name="arrow" size={15} />
        </button>
      </form>
    </div>
    {busy && <div className="doc-status" role="status"><span>{cancelled ? "Cancelling conversion…" : stage}</span>
      {stage.startsWith("Converting") && <button className="secondary" disabled={cancelled} onClick={() => void cancel()}>Cancel conversion</button>}
    </div>}
    {error && <p role="alert" className="error-box">{error}</p>}
    {result && <div className="result-panel" ref={resultPanel} tabIndex={-1} aria-label="Saved document">
      <div className="result-heading"><span className="result-check"><Icon name="check" size={17} /></span><h2>Document saved</h2></div>
      <div className="result-destination"><span>{formatBytes(result.bytes)}</span><p>{result.path}</p></div>
      <div className="result-actions">{[false, true].map(folder => <button className="secondary" key={String(folder)} disabled={busy}
        onClick={() => void invoke("open_pdf_output", { containingFolder: folder }).catch(cause => setError(String(cause)))}>
        {folder ? "Open output folder" : "Open output"}
      </button>)}</div>
    </div>}
  </div>;
}
