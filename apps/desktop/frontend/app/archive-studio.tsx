"use client";

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useEffectEvent, useRef, useState } from "react";
import { formatBytes } from "./pdf-result";
import { Icon } from "./studio-icon";

type Selection = "files" | "folder" | "drop" | "archive";
type Format = "zip" | "tar" | "tar_gz" | "tar_bz2" | "tar_xz" | "tar_zst" | "seven_zip";
type Source = { name: string; directory: boolean };
type Result = { path: string; entries: number; input_bytes: number; output_bytes: number };

type Inspection = {
  format: string;
  input_bytes: number;
  checked: boolean;
  entries: {
    path: string; directory: boolean; bytes: number | null; compressed_bytes: number | null;
    modified: string | null; method: string; encrypted: boolean;
  }[];
};

function modifiedDate(value: string | null) {
  if (!value?.startsWith("unix:")) return value ?? "—";
  const date = new Date(Number(value.slice(5)) * 1000);
  return Number.isNaN(date.getTime()) ? "—" : date.toLocaleString();
}

export default function ArchiveStudio({ desktop, onBusy }: {
  desktop: boolean; onBusy: (value: boolean) => void;
}) {
  const [tool, setTool] = useState<"create" | "extract" | "convert" | "protect" | "inspect">("create");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [password, setPassword] = useState("");
  const [inspection, setInspection] = useState<Inspection | null>(null);
  const [integrity, setIntegrity] = useState(false);
  const [files, setFiles] = useState<Source[]>([]);
  const [format, setFormat] = useState<Format>("zip");
  const [result, setResult] = useState<Result | null>(null);
  const [error, setError] = useState("");
  const [working, setWorking] = useState(false);
  const [running, setRunning] = useState(false);
  const [cancelling, setCancelling] = useState(false);
  const [dragging, setDragging] = useState(false);
  const interaction = useRef(false);
  const singleArchive = tool === "extract" || tool === "convert" || tool === "inspect";
  const protect = tool === "protect";
  const usablePassword = [...password].length >= 8 && password === confirmPassword;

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

  function select(selection: Selection) {
    return run(async () => {
      const next = await invoke<Source[] | null>("select_archive_sources", { selection, singleArchive });
      if (next) {
        setFiles(next);
        setResult(null);
        setInspection(null);
      }
    });
  }

  const onDrag = useEffectEvent((phase: string) => {
    setDragging(phase === "enter" && !interaction.current);
    if (phase === "drop" && !interaction.current) void select("drop");
  });

  useEffect(() => {
    if (!desktop) return;
    let active = true;
    void invoke<Source[]>("archive_sources").then(
      value => { if (active && !interaction.current) setFiles(value); },
      cause => { if (active) setError(String(cause)); },
    );
    const subscription = listen<string>("studio-file-drag", ({ payload }) => {
      if (active) onDrag(payload);
    }, { target: "main" });
    const unsubscribe = subscription.catch(() => {
      if (active) setError("File drop is unavailable. Use Add files or Add folder.");
    });
    return () => { active = false; void unsubscribe.then(stop => stop?.()); };
  }, [desktop]);

  async function create() {
    await run(async () => {
      setRunning(true);
      try {
        if (tool === "inspect") {
          setInspection(null);
          setInspection(await invoke<Inspection>("run_archive_inspect", { password: password || null, integrity }));
          return;
        }
        const saved = tool === "extract"
          ? await invoke<Result | null>("run_archive_extract", { password: password || null })
          : await invoke<Result | null>("run_archive_create", { format, convertPassword: tool === "convert" ? password : null, protectPassword: protect ? password : null });
        if (saved) {
          setResult(saved);
          if (protect) { setPassword(""); setConfirmPassword(""); }
        }
      } finally {
        setRunning(false);
        setCancelling(false);
      }
    });
  }

  function switchTool(next: typeof tool) {
    if (next === tool) return;
    void run(async () => {
      const nextNeedsArchive = next === "extract" || next === "convert" || next === "inspect";
      if (singleArchive !== nextNeedsArchive) {
        await invoke("clear_archive_sources");
        setFiles([]);
      }
      setResult(null);
      setPassword("");
      setConfirmPassword("");
      if (next === "protect") setFormat("zip");
      setInspection(null);
      setIntegrity(false);
      setTool(next);
    });
  }

  return <>
    {dragging && <div className="drop-overlay"><div><Icon name="folder" size={32} /><strong>{singleArchive ? "Drop an archive" : "Drop to add files and folders"}</strong></div></div>}
    <div className="archive-actions" role="group" aria-label="Archive tools">
      <button className="secondary" aria-pressed={tool === "create"} disabled={working || !desktop} onClick={() => switchTool("create")}>Create</button>
      <button className="secondary" aria-pressed={tool === "extract"} disabled={working || !desktop} onClick={() => switchTool("extract")}>Extract</button>
      <button className="secondary" aria-pressed={tool === "convert"} disabled={working || !desktop} onClick={() => switchTool("convert")}>Convert</button>
      <button className="secondary" aria-pressed={protect} disabled={working || !desktop} onClick={() => switchTool("protect")}>Password protect</button>
      <button className="secondary" aria-pressed={tool === "inspect"} disabled={working || !desktop} onClick={() => switchTool("inspect")}>Inspect</button>
    </div>
    <div className="archive-layout">
      <section className="archive-input source-panel" aria-labelledby="archive-input-title">
        <div className="section-line"><h2 id="archive-input-title">Contents</h2>
          {files.length > 0 && <button type="button" className="clear-files" disabled={working} onClick={() => run(async () => {
            await invoke("clear_archive_sources");
            setFiles([]);
            setResult(null);
            setInspection(null);
          })}>Clear all</button>}
        </div>
        {files.length ? <ul className="source-list">
          {files.map((file, index) => <li key={index}><Icon name={file.directory ? "folder" : "file"} size={18} />
            <span className="filename" title={file.name}>{file.name}</span></li>)}
        </ul> : <div className="archive-drop-well"><Icon name="layers" size={28} /><p>{singleArchive ? "Drop an archive here" : "Drop files and folders here"}</p></div>}
        <div className="archive-actions">{singleArchive
          ? <button type="button" className="secondary" disabled={!desktop || working} onClick={() => select("archive")}><Icon name="archive" size={16} />Choose archive</button>
          : <>
          <button type="button" className="secondary" disabled={!desktop || working} onClick={() => select("files")}><Icon name="file" size={16} />Add files</button>
          <button type="button" className="secondary" disabled={!desktop || working} onClick={() => select("folder")}><Icon name="folder" size={16} />Add folder</button>
          </>}</div>
      </section>
      <form className="archive-settings source-panel" onSubmit={event => { event.preventDefault(); void create(); }}>
        <div className="section-line"><h2>{tool === "extract" ? "Extract archive" : tool === "convert" ? "Convert archive" : protect ? "Protect archive" : tool === "inspect" ? "Inspect archive" : "Create archive"}</h2></div>
        <fieldset className="editor-fields" disabled={working}>
          {singleArchive && <label>Password (if needed)<input type="password" value={password} onChange={event => setPassword(event.target.value)} maxLength={256} /></label>}
          {protect && <>
            <label>Password<input type="password" autoComplete="new-password" minLength={8} maxLength={256} required value={password} onChange={event => setPassword(event.target.value)} /></label>
            <label>Confirm password<input type="password" autoComplete="new-password" maxLength={256} required value={confirmPassword} onChange={event => setConfirmPassword(event.target.value)} /></label>
          </>}
          {tool === "inspect" && <label className="check-option"><input type="checkbox" checked={integrity}
            onChange={event => setIntegrity(event.target.checked)} /><span>Test integrity<small>Read entry data and check available checksums.</small></span></label>}
          {tool !== "extract" && tool !== "inspect" && <label>Archive format<select value={format} onChange={event => {
            setFormat(event.target.value as Format);
            setResult(null);
          }}>
            <option value="zip">ZIP</option><option value="seven_zip">7Z</option>{!protect && <><option value="tar">TAR</option><option value="tar_gz">TAR.GZ</option>
            <option value="tar_bz2">TAR.BZ2</option><option value="tar_xz">TAR.XZ</option><option value="tar_zst">TAR.ZST</option></>}
          </select></label>}
        </fieldset>
        <p className="crop-help">{tool === "inspect" ? "Review the archive contents without saving files." : tool === "extract" ? "Save the contents to a new folder." : protect ? "AES-256 encrypts file contents. File and folder names remain visible. Use at least 8 characters." : format === "zip" ? "Compressed archive for sharing across platforms." :
          format === "seven_zip" ? "LZMA2-compressed 7Z archive." : format === "tar" ? "Uncompressed archive for Unix and Linux workflows." : "Compressed TAR archive."}</p>
        <button className="primary" type="submit" disabled={!desktop || !files.length || working || (protect && !usablePassword)}>{tool === "extract" ? "Extract to folder" : tool === "inspect" ? "Inspect archive" : "Save archive"} <Icon name="arrow" size={16} /></button>
        {running && <button type="button" className="secondary" disabled={cancelling} onClick={async () => {
          try { setCancelling(await invoke<boolean>("cancel_archive_create")); }
          catch (cause) { setError(String(cause)); }
        }}>Cancel job</button>}
      </form>
    </div>
    <div className="feedback" role="status">{running ? cancelling ? "Cancelling…" : tool === "inspect" ? "Reading archive…" : "Choose a destination or wait for archive verification." : ""}</div>
    {error && <p className="error-box" role="alert">{error}</p>}
    {inspection && <section className="result-panel" aria-label="Archive contents">
      <div className="result-heading"><h2>{inspection.entries.length.toLocaleString()} archive entries</h2></div>
      <p className="crop-help">{inspection.format} · {formatBytes(inspection.input_bytes)}{inspection.checked && " · Integrity check passed"}</p>
      <div className="archive-table" tabIndex={0} role="region" aria-label="Archive entry details">
        <table>
          <thead><tr><th scope="col">Path</th><th scope="col">Size</th><th scope="col">Compressed</th><th scope="col">Modified</th><th scope="col">Method</th></tr></thead>
          <tbody>{inspection.entries.map(entry => <tr key={entry.path}>
            <td>{entry.directory ? entry.path + "/" : entry.path}</td>
            <td>{entry.bytes === null ? "—" : formatBytes(entry.bytes)}</td>
            <td>{entry.compressed_bytes === null ? "—" : formatBytes(entry.compressed_bytes)}</td>
            <td>{modifiedDate(entry.modified)}</td><td>{entry.method}{entry.encrypted && " · Encrypted"}</td>
          </tr>)}</tbody>
        </table>
      </div>
    </section>}
    {result && <section className="result-panel" aria-label="Saved archive">
      <div className="result-heading"><span className="result-check"><Icon name="check" size={17} /></span><h2>{tool === "extract" ? "Archive extracted" : "Archive saved"}</h2></div>
      <dl className="result-measures">
        <div><dt>Entries</dt><dd>{result.entries.toLocaleString()}</dd></div>
        <div><dt>Source size</dt><dd>{formatBytes(result.input_bytes)}</dd></div>
        <div><dt>Archive size</dt><dd>{formatBytes(result.output_bytes)}</dd></div>
      </dl>
      <div className="result-destination"><span>Saved file</span><p>{result.path}</p></div>
      <button className="secondary" disabled={working} onClick={() => run(() => invoke("open_pdf_output", { containingFolder: true }))}>Show in folder</button>
    </section>}
  </>;
}
