"use client";

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useEffectEvent, useRef, useState } from "react";
import { formatBytes } from "./pdf-result";
import { Icon } from "./studio-icon";

type Source = { name: string; bytes: number };
type ChecksumResult = { value: string; bytes: number; matches: boolean | null };
const algorithms = { sha256: "SHA-256", sha512: "SHA-512", blake3: "BLAKE3", md5: "MD5" };
type Algorithm = keyof typeof algorithms;

type Tool = "structured" | "table" | "checksum";
type StructuredFormat = "json" | "yaml" | "toml" | "xml";
const structuredFormats: StructuredFormat[] = ["json", "yaml", "toml", "xml"];
type TableFormat = "csv" | "tsv" | "json";
type ConvertedFile = { path: string; bytes: number; note: string | null };
const tableFormats: TableFormat[] = ["csv", "tsv", "json"];
const delimiters = [["", "Format default"], [",", "Comma"], ["\t", "Tab"], [";", "Semicolon"], ["|", "Pipe"]];
function tableFormat(file: Source | null): TableFormat {
  const extension = file?.name.split(".").at(-1)?.toLowerCase();
  return tableFormats.find(format => format === extension) ?? "csv";
}

function structuredFormat(file: Source | null): StructuredFormat {
  const extension = file?.name.split(".").at(-1)?.toLowerCase();
  return extension === "yml" ? "yaml" : structuredFormats.find(format => format === extension) ?? "json";
}

export default function DataStudio({ desktop, onBusy }: {
  desktop: boolean;
  onBusy: (value: boolean) => void;
}) {
  const [source, setSource] = useState<Source | null>(null);
  const [tool, setTool] = useState<Tool>("structured");
  const [structuredFrom, setStructuredFrom] = useState<StructuredFormat>("json");
  const [structuredTo, setStructuredTo] = useState<StructuredFormat>("yaml");
  const [from, setFrom] = useState<TableFormat>("csv");
  const [to, setTo] = useState<TableFormat>("json");
  const [header, setHeader] = useState(true);
  const [inputDelimiter, setInputDelimiter] = useState("");
  const [outputDelimiter, setOutputDelimiter] = useState("");
  const [quote, setQuote] = useState('"');
  const [converted, setConverted] = useState<ConvertedFile | null>(null);
  const [algorithm, setAlgorithm] = useState<Algorithm>("sha256");
  const [expected, setExpected] = useState("");
  const [checksum, setChecksum] = useState<ChecksumResult | null>(null);
  const [copied, setCopied] = useState(false);
  const [working, setWorking] = useState(false);
  const [running, setRunning] = useState(false);
  const [cancelling, setCancelling] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [error, setError] = useState("");
  const interaction = useRef(false);
  const result = useRef<HTMLElement>(null);

  async function run(action: () => Promise<void>) {
    if (interaction.current) return;
    interaction.current = true;
    setWorking(true);
    onBusy(true);
    setError("");
    try { await action(); }
    catch (cause) { setError(String(cause)); }
    finally {
      interaction.current = false;
      setWorking(false);
      onBusy(false);
    }
  }

  function select(dropped = false) {
    void run(async () => {
      const next = await invoke<Source | null>("select_data_source", { dropped });
      if (next) {
        setSource(next);
        setFrom(tableFormat(next));
        const format = structuredFormat(next);
        setStructuredFrom(format);
        setStructuredTo(previous => previous === format ? (format === "json" ? "yaml" : "json") : previous);
        if (tableFormat(next) === "json") setTo(previous => previous === "json" ? "csv" : previous);
        setConverted(null);
        setChecksum(null);
        setCopied(false);
        setExpected("");
      }
    });
  }

  const onDrag = useEffectEvent((phase: string) => {
    setDragging(phase === "enter" && !interaction.current);
    if (phase === "drop" && !interaction.current) select(true);
  });
  useEffect(() => {
    if (!desktop) return;
    let live = true;
    void invoke<Source | null>("data_source").then(
      file => {
        if (live && !interaction.current) {
          setSource(file);
          setFrom(tableFormat(file));
          if (tableFormat(file) === "json") setTo(previous => previous === "json" ? "csv" : previous);
          const format = structuredFormat(file);
          setStructuredFrom(format);
          setStructuredTo(previous => previous === format ? (format === "json" ? "yaml" : "json") : previous);
        }
      },
      cause => { if (live) setError(String(cause)); },
    );
    const subscription = listen<string>("studio-file-drag", ({ payload }) => {
      if (live) onDrag(payload);
    }, { target: "main" }).catch(() => {
      if (live) setError("File drop is unavailable. Use Choose file.");
    });
    return () => { live = false; void subscription.then(stop => stop?.()); };
  }, [desktop]);

  useEffect(() => {
    if (!checksum && !converted) return;
    result.current?.focus({ preventScroll: true });
    result.current?.scrollIntoView({ block: "nearest" });
  }, [checksum, converted]);

  function submit() {
    void run(async () => {
      setRunning(true);
      setChecksum(null);
      setConverted(null);
      setCopied(false);
      try {
        if (tool === "table") {
          setConverted(await invoke<ConvertedFile | null>("run_data_table", {
            request: { from, to, header, input_delimiter: inputDelimiter || null, output_delimiter: outputDelimiter || null, quote },
          }));
        } else if (tool === "structured") {
          setConverted(await invoke<ConvertedFile | null>("run_data_structured", { from: structuredFrom, to: structuredTo }));
        } else {
          setChecksum(await invoke<ChecksumResult>("run_data_checksum", { algorithm, expected: expected.trim() || null }));
        }
      } finally {
        setRunning(false);
        setCancelling(false);
      }
    });
  }

  function switchTool(next: Tool) {
    setTool(next);
    setChecksum(null);
    setConverted(null);
    setError("");
  }

  return <div className="archive-studio data-studio">
    {dragging && <div className="drop-overlay"><div><Icon name="file" size={32} /><strong>Drop one file into Data Studio</strong></div></div>}
    <nav className="archive-tools data-tools" aria-label="Data tools">
      <button type="button" aria-pressed={tool === "structured"} disabled={working} onClick={() => switchTool("structured")}><span className="archive-tool-icon"><Icon name="document" size={19} /></span><span><strong>Structured data</strong><small>JSON, YAML, TOML, XML</small></span></button>
      <button type="button" aria-pressed={tool === "table"} disabled={working} onClick={() => switchTool("table")}><span className="archive-tool-icon"><Icon name="grid" size={19} /></span><span><strong>CSV, TSV &amp; JSON</strong><small>Convert rows and records</small></span></button>
      <button type="button" aria-pressed={tool === "checksum"} disabled={working} onClick={() => switchTool("checksum")}><span className="archive-tool-icon"><Icon name="shield" size={19} /></span><span><strong>Checksum</strong><small>Calculate or verify a digest</small></span></button>
    </nav>
    <section className="archive-workbench" aria-labelledby="data-tool-title">
      <header className="archive-workflow"><span className="archive-tool-icon"><Icon name={tool === "table" ? "grid" : tool === "structured" ? "document" : "shield"} size={22} /></span>
        <div><h2 id="data-tool-title">{tool === "table" ? "Convert tabular data" : tool === "structured" ? "Convert structured data" : "File checksum"}</h2><p>{tool === "table" ? "Convert UTF-8 tables between CSV, TSV, and JSON." : tool === "structured" ? "Convert configuration files and structured documents." : "Calculate a digest or compare it with an expected value."}</p></div>
      </header>
      <div className="archive-layout">
        <section className="archive-input" aria-labelledby="data-input-title">
          <div className="archive-panel-heading"><h3 id="data-input-title">Source file</h3></div>
          {source ? <>
            <ul className="source-list"><li>
              <span className="archive-source-icon"><Icon name="file" size={18} /></span>
              <div className="archive-source-name"><span className="filename" title={source.name}>{source.name}</span><small>{formatBytes(source.bytes)}</small></div>
              <button className="icon-button" type="button" disabled={working} aria-label="Remove selected file" onClick={() => run(async () => {
                await invoke("clear_data_source"); setSource(null); setChecksum(null); setConverted(null); setExpected("");
              })}><Icon name="close" size={16} /></button>
            </li></ul>
            <div className="archive-actions"><button className="secondary" type="button" disabled={working} onClick={() => select()}>Change file</button></div>
          </> : <div className="archive-drop-well">
            <span className="archive-tool-icon"><Icon name="file" size={24} /></span>
            <strong>Drop a file here</strong>
            <button className="secondary" type="button" disabled={!desktop || working} onClick={() => select()}><Icon name="folder" size={16} />Choose file</button>
          </div>}
        </section>
        <form className="archive-settings" onSubmit={event => { event.preventDefault(); submit(); }}>
          <div className="archive-panel-heading"><h3>{tool !== "checksum" ? "Conversion options" : "Checksum options"}</h3></div>
          {tool === "structured" ? <fieldset className="editor-fields" disabled={working} onChange={() => setConverted(null)}>
            <label>Input format<select value={structuredFrom} onChange={event => {
              const format = event.target.value as StructuredFormat;
              setStructuredFrom(format);
              if (structuredTo === format) setStructuredTo(format === "json" ? "yaml" : "json");
            }}>{structuredFormats.map(format => <option key={format} value={format}>{format.toUpperCase()}</option>)}</select></label>
            <label>Output format<select value={structuredTo} onChange={event => setStructuredTo(event.target.value as StructuredFormat)}>
              {structuredFormats.filter(format => format !== structuredFrom).map(format => <option key={format} value={format}>{format.toUpperCase()}</option>)}</select></label>
            {structuredFrom === "xml" && <p className="archive-option-note">XML becomes a tree of element names, attributes, and children. Comments are omitted.</p>}
            {structuredTo === "xml" && <p className="archive-option-note">Ordinary records become XML elements. Numbers and booleans become text.</p>}
            {structuredFrom === "toml" && <p className="archive-option-note">TOML dates and times are converted to text.</p>}
            {structuredTo === "toml" && <p className="archive-option-note">TOML requires a top-level object and has no null value.</p>}
          </fieldset> : tool === "table" ? <fieldset className="editor-fields" disabled={working} onChange={() => setConverted(null)}>
            <label>Input format<select value={from} onChange={event => {
              const format = event.target.value as TableFormat;
              setFrom(format);
              if (format === "json" && to === "json") setTo("csv");
            }}>
              {tableFormats.map(format => <option value={format} key={format}>{format.toUpperCase()}</option>)}</select></label>
            <label>Output format<select value={to} onChange={event => setTo(event.target.value as TableFormat)}>
              {tableFormats.filter(format => from !== "json" || format !== "json").map(format => <option value={format} key={format}>{format.toUpperCase()}</option>)}</select></label>
            <label className="check-option"><input type="checkbox" checked={header} onChange={event => setHeader(event.target.checked)} />
              <span>Column headers<small>Use the first row as names for JSON records.</small></span></label>
            <details className="archive-password"><summary>Delimiter and quote options</summary>
              {from !== "json" && <label>Input delimiter<select value={inputDelimiter} onChange={event => setInputDelimiter(event.target.value)}>
                {delimiters.map(([value, label]) => <option key={value} value={value}>{label}</option>)}</select></label>}
              {to !== "json" && <label>Output delimiter<select value={outputDelimiter} onChange={event => setOutputDelimiter(event.target.value)}>
                {delimiters.map(([value, label]) => <option key={value} value={value}>{label}</option>)}</select></label>}
              {(from !== "json" || to !== "json") && <label>Quote character<select value={quote} onChange={event => setQuote(event.target.value)}>
                <option value={'"'}>Double quote</option><option value={"'"}>Single quote</option></select></label>}
            </details>
            {from === "json" && to !== "json" && <p className="archive-option-note">CSV and TSV store values as text. JSON null becomes an empty field.</p>}
          </fieldset> : <fieldset className="editor-fields" disabled={working}>
            <label>Algorithm<select value={algorithm} onChange={event => {
              setAlgorithm(event.target.value as Algorithm); setChecksum(null); setCopied(false);
            }}>{Object.entries(algorithms).map(([value, label]) => <option value={value} key={value}>{label}</option>)}</select></label>
            {algorithm === "md5" && <p className="archive-option-note">MD5 is for compatibility with existing checksums.</p>}
            <label>Expected checksum <input value={expected} placeholder="Optional" spellCheck={false} maxLength={256}
              onChange={event => { setExpected(event.target.value); setChecksum(null); setCopied(false); }} /></label>
          </fieldset>}
          <div className="archive-submit">
            <button className="primary" type="submit" disabled={!desktop || working || !source}>{tool === "structured" ? "Save converted file" : tool === "table" ? "Save converted table" : expected.trim() ? "Verify checksum" : "Calculate checksum"}<Icon name="arrow" size={16} /></button>
            {running && <button type="button" className="secondary" disabled={cancelling} onClick={async () => {
              try { setCancelling(await invoke<boolean>("cancel_data_job")); }
              catch (cause) { setError(String(cause)); }
            }}>Cancel job</button>}
          </div>
        </form>
      </div>
      <div className="archive-feedback" role="status">{running ? cancelling ? "Cancelling…" : "Reading file…" : ""}</div>
      {error && <p className="error-box" role="alert">{error}</p>}
    </section>
    {converted && <section ref={result} tabIndex={-1} className="result-panel archive-result" aria-label="Conversion result">
      <div className="result-heading"><span className="result-check"><Icon name="check" size={17} /></span><h2>Converted file saved</h2></div>
      <div className="result-destination"><span>{formatBytes(converted.bytes)}</span><p>{converted.path}</p></div>
      {converted.note && <p className="crop-help">{converted.note}</p>}
      <button className="secondary" disabled={working} onClick={() => run(() => invoke("open_pdf_output", { containingFolder: true }))}><Icon name="folder" size={16} />Show in folder</button>
    </section>}
    {checksum && <section ref={result} tabIndex={-1} className="result-panel archive-result" aria-label="Checksum result">
      <div className="archive-panel-heading"><div><h3>{checksum.matches === null ? "Checksum calculated" : checksum.matches ? "Checksum matches" : "Checksum does not match"}</h3>
        <p>{algorithms[algorithm]} · {formatBytes(checksum.bytes)}</p></div>
        <button type="button" className="secondary" onClick={async () => {
          try { await navigator.clipboard.writeText(checksum.value); setCopied(true); }
          catch { setError("Clipboard access is unavailable. Select the checksum to copy it."); }
        }}>{copied ? "Copied" : "Copy checksum"}</button>
      </div>
      <input className="data-digest" aria-label="Calculated checksum" value={checksum.value} readOnly onFocus={event => event.currentTarget.select()} />
    </section>}
  </div>;
}
