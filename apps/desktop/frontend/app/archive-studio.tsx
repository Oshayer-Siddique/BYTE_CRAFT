"use client";

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useEffectEvent, useRef, useState } from "react";
import { formatBytes } from "./pdf-result";
import { Icon, type IconName } from "./studio-icon";

type Selection = "files" | "folder" | "drop" | "archive";
type Format = "zip" | "tar" | "tar_gz" | "tar_bz2" | "tar_xz" | "tar_zst" | "seven_zip";
type Source = { name: string; directory: boolean; bytes: number | null };
type Result = { path: string; entries: number; input_bytes: number; output_bytes: number };

type ZipChange = { kind: "remove"; path: string } | { kind: "rename"; path: string; name: string };

type BatchResult = { destination: string; total: number; items: { name: string; path: string | null; error: string | null }[] };
type BatchProgress = { completed: number; total: number; name: string };

const tools = {
  create: { label: "Create", icon: "archive", hint: "Pack files and folders", heading: "Create archive", action: "Save archive" },
  extract: { label: "Extract", icon: "extract", hint: "Unpack an archive", heading: "Extract archive", action: "Extract to folder" },
  convert: { label: "Convert", icon: "reverse", hint: "Change archive format", heading: "Convert archive", action: "Save converted archive" },
  protect: { label: "Protect", icon: "protect", hint: "Add a password", heading: "Password protect", action: "Save protected archive" },
  inspect: { label: "Inspect", icon: "search", hint: "Browse files inside", heading: "Inspect archive", action: "Inspect archive" },
} as const satisfies Record<string, { label: string; icon: IconName; hint: string; heading: string; action: string }>;
type Tool = keyof typeof tools;
const toolEntries = Object.entries(tools) as [Tool, typeof tools[Tool]][];

const formats: { id: Format; label: string; hint: string }[] = [
  { id: "zip", label: "ZIP", hint: "A good default for sharing files." },
  { id: "seven_zip", label: "7Z", hint: "LZMA2 compression. Recipients need a reader that supports 7Z." },
  { id: "tar", label: "TAR", hint: "An uncompressed archive, commonly used on Linux." },
  { id: "tar_gz", label: "TAR.GZ", hint: "A TAR archive compressed with GZIP." },
  { id: "tar_bz2", label: "TAR.BZ2", hint: "A TAR archive compressed with BZIP2." },
  { id: "tar_xz", label: "TAR.XZ", hint: "A TAR archive compressed with XZ." },
  { id: "tar_zst", label: "TAR.ZST", hint: "A TAR archive compressed with Zstandard." },
];

function usesArchive(tool: Tool) {
  return tool === "extract" || tool === "convert" || tool === "inspect";
}

type Inspection = {
  format: string;
  input_bytes: number;
  checked: boolean;
  entries: {
    path: string; directory: boolean; bytes: number | null; compressed_bytes: number | null;
    modified: string | null; method: string; encrypted: boolean;
  }[];
};

type Preview = { kind: "text"; text: string } | { kind: "image"; png: string; width: number; height: number };

function canPreviewEntry(path: string, bytes: number | null) {
  const extension = path.split(".").at(-1)?.toLowerCase();
  const text = ["txt", "md", "csv", "tsv", "json", "log"].includes(extension ?? "");
  const image = ["jpg", "jpeg", "png", "webp", "bmp", "tif", "tiff", "gif"].includes(extension ?? "");
  return (text || image) && (bytes === null || bytes <= (text ? 256 * 1024 : 12 * 1024 * 1024));
}

function PreviewDialog({ path, value, close }: { path: string; value: Preview; close: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => { dialog.current?.showModal(); }, []);
  return <dialog ref={dialog} className="archive-preview-dialog" aria-labelledby="archive-preview-title" onClose={close}>
    <header><h2 id="archive-preview-title">{path}</h2><form method="dialog">
      <button className="icon-button" aria-label="Close preview"><Icon name="close" size={20} /></button>
    </form></header>
    {value.kind === "text" ? <pre tabIndex={0}>{value.text}</pre> : <figure>
      {/* eslint-disable-next-line @next/next/no-img-element -- native decoder returns a bounded PNG thumbnail */}
      <img src={`data:image/png;base64,${value.png}`} alt={`Preview of ${path}`} />
      <figcaption>{value.width} × {value.height} px</figcaption>
    </figure>}
  </dialog>;
}

function modifiedDate(value: string | null) {
  if (!value?.startsWith("unix:")) return value ?? "—";
  const date = new Date(Number(value.slice(5)) * 1000);
  return Number.isNaN(date.getTime()) ? "—" : date.toLocaleString();
}

export default function ArchiveStudio({ desktop, onBusy }: {
  desktop: boolean; onBusy: (value: boolean) => void;
}) {
  const [tool, setTool] = useState<Tool>("create");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [password, setPassword] = useState("");
  const [preview, setPreview] = useState<{ path: string; value: Preview } | null>(null);
  const previewTrigger = useRef<HTMLButtonElement>(null);
  const [inspection, setInspection] = useState<Inspection | null>(null);
  const [editing, setEditing] = useState(false);
  const [changes, setChanges] = useState<ZipChange[]>([]);
  const [additions, setAdditions] = useState<Source[]>([]);
  const [rename, setRename] = useState<{ path: string; name: string } | null>(null);
  const [entryQuery, setEntryQuery] = useState("");
  const [integrity, setIntegrity] = useState(false);
  const [batch, setBatch] = useState(false);
  const [batchResult, setBatchResult] = useState<BatchResult | null>(null);
  const [batchProgress, setBatchProgress] = useState<BatchProgress | null>(null);
  const [files, setFiles] = useState<Source[]>([]);
  const [format, setFormat] = useState<Format>("zip");
  const [result, setResult] = useState<Result | null>(null);
  const [error, setError] = useState("");
  const [working, setWorking] = useState(false);
  const [running, setRunning] = useState(false);
  const [cancelling, setCancelling] = useState(false);
  const [dragging, setDragging] = useState(false);
  const interaction = useRef(false);
  const resultRegion = useRef<HTMLElement>(null);
  const singleArchive = usesArchive(tool);
  const current = tools[tool];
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
      const next = await invoke<Source[] | null>("select_archive_sources", { selection, singleArchive, batch });
      if (next) {
        setFiles(next);
        setEditing(false);
        setBatchResult(null);
        setResult(null);
        setInspection(null);
        setEntryQuery("");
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

  useEffect(() => {
    if (!desktop) return;
    let active = true;
    const subscription = listen<BatchProgress>("archive-batch-progress", ({ payload }) => {
      if (active) setBatchProgress(payload);
    }, { target: "main" }).catch(() => undefined);
    return () => { active = false; void subscription.then(stop => stop?.()); };
  }, [desktop]);

  useEffect(() => {
    if (!result && !inspection && !batchResult) return;
    resultRegion.current?.focus({ preventScroll: true });
    resultRegion.current?.scrollIntoView({ block: "nearest" });
  }, [result, inspection, batchResult]);

  async function runTool() {
    await run(async () => {
      setRunning(true);
      try {
        if (tool === "inspect") {
          setInspection(null);
          setEditing(false);
          setEntryQuery("");
          setInspection(await invoke<Inspection>("run_archive_inspect", { password: password || null, integrity }));
          return;
        }
        if (batch) {
          setBatchProgress(null);
          const saved = await invoke<BatchResult | null>("run_archive_batch", { password: password || null });
          if (saved) setBatchResult(saved);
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
        setBatchProgress(null);
      }
    });
  }

  function openPreview(path: string, button: HTMLButtonElement) {
    previewTrigger.current = button;
    void run(async () => {
      setRunning(true);
      try {
        const value = await invoke<Preview>("run_archive_preview", { path, password: password || null });
        setPreview({ path, value });
      } finally {
        setRunning(false);
        setCancelling(false);
      }
    });
  }

  function switchTool(next: Tool, loadSaved = false) {
    if (next === tool && !loadSaved) return;
    void run(async () => {
      const nextSingle = usesArchive(next);
      if (loadSaved) {
        setFiles(await invoke<Source[]>("use_saved_archive"));
      } else if (batch || singleArchive !== nextSingle) {
        setFiles(await invoke<Source[]>("archive_sources", { singleArchive: nextSingle }));
      }
      setResult(null);
      setPassword("");
      setConfirmPassword("");
      if (next === "protect") setFormat("zip");
      setInspection(null);
      setEntryQuery("");
      setIntegrity(false);
      setBatch(false);
      setBatchResult(null);
      setEditing(false);
      setTool(next);
    });
  }

  function switchExtractionMode(next: boolean) {
    if (next === batch) return;
    void run(async () => {
      setFiles(await invoke<Source[]>("archive_sources", { singleArchive: true, batch: next }));
      setBatch(next);
      setPassword("");
      setResult(null);
      setBatchResult(null);
    });
  }

  function remove(index: number | null) {
    void run(async () => {
      setFiles(await invoke<Source[]>("remove_archive_sources", { singleArchive, index, batch }));
      setEditing(false);
      setBatchResult(null);
      setResult(null);
      setInspection(null);
      setEntryQuery("");
    });
  }

  function startEdit() {
    void run(async () => {
      await invoke("remove_zip_additions", { index: null });
      setChanges([]);
      setAdditions([]);
      setRename(null);
      setResult(null);
      setEditing(true);
    });
  }

  function addZipFiles() {
    void run(async () => {
      const selected = await invoke<Source[] | null>("select_zip_additions");
      if (selected) setAdditions(selected);
    });
  }

  function saveZipEdit() {
    void run(async () => {
      setRunning(true);
      try {
        const saved = await invoke<Result | null>("run_zip_edit", { changes });
        if (saved) {
          setEditing(false);
          setInspection(null);
          setResult(saved);
        }
      } finally {
        setRunning(false);
        setCancelling(false);
      }
    });
  }

  function queueChange(change: ZipChange) {
    setChanges(previous => [...previous.filter(item => item.path !== change.path), change]);
    setRename(null);
  }

  const visibleEntries = inspection?.entries.filter(entry => entry.path.toLowerCase().includes(entryQuery.trim().toLowerCase())) ?? [];
  const inspect = tool === "inspect";
  const editableZip = inspection?.format === "ZIP" && inspection.entries.every(entry => !entry.encrypted);
  const editNames = new Map(changes.map(change => [change.path, change]));
  const renameAllowed = rename && rename.name.trim().length > 0 && !/[\\/]/.test(rename.name)
    && rename.name !== rename.path.split("/").at(-1);
  const extract = tool === "extract";
  const formatInfo = formats.find(item => item.id === format);
  const canChoose = desktop && !working;
  const inputActions = batch ? <button type="button" className="secondary" disabled={!canChoose} onClick={() => select("archive")}><Icon name="folder" size={16} />Add archives</button> : singleArchive
    ? <button type="button" className="secondary" disabled={!canChoose} onClick={() => select("archive")}><Icon name="folder" size={16} />{files.length ? "Change archive" : "Choose archive"}</button>
    : <>
      <button type="button" className="secondary" disabled={!canChoose} onClick={() => select("files")}><Icon name="file" size={16} />Add files</button>
      <button type="button" className="secondary" disabled={!canChoose} onClick={() => select("folder")}><Icon name="folder" size={16} />Add folder</button>
    </>;

  return <div className="archive-studio">
    {preview && <PreviewDialog path={preview.path} value={preview.value} close={() => {
      setPreview(null);
      requestAnimationFrame(() => previewTrigger.current?.focus());
    }} />}
    {dragging && <div className="drop-overlay"><div><Icon name="folder" size={32} /><strong>{batch ? "Drop archives to extract" : singleArchive ? "Drop an archive" : "Drop to add files and folders"}</strong></div></div>}
    <nav className="archive-tools" aria-label="Archive tools">
      {toolEntries.map(([id, item]) => <button key={id} type="button" aria-pressed={tool === id} disabled={!canChoose} onClick={() => switchTool(id)}>
        <span className="archive-tool-icon"><Icon name={item.icon} size={19} /></span>
        <span><strong>{item.label}</strong><small>{item.hint}</small></span>
      </button>)}
    </nav>
    <section className="archive-workbench" aria-labelledby="archive-workflow-title">
      <header className="archive-workflow">
        <span className="archive-tool-icon"><Icon name={current.icon} size={22} /></span>
        <div><h2 id="archive-workflow-title">{batch ? "Batch extraction" : current.heading}</h2>
          <p>{protect ? "Encrypt the contents of a new ZIP or 7Z archive."
            : inspect ? "See what’s inside and check for damage."
              : batch ? "Unpack each archive into its own folder." : extract ? "Unpack an archive into a new folder."
                : tool === "convert" ? "Save a copy in a different archive format."
                  : "Combine files and folders into one archive."}</p></div>
      </header>
      {extract && <div className="archive-extract-mode archive-actions" role="group" aria-label="Extraction mode">
        <button type="button" className="secondary" disabled={!canChoose} aria-pressed={!batch} onClick={() => switchExtractionMode(false)}>One archive</button>
        <button type="button" className="secondary" disabled={!canChoose} aria-pressed={batch} onClick={() => switchExtractionMode(true)}>Batch</button>
      </div>}
      <div className="archive-layout">
        <section className="archive-input" aria-labelledby="archive-input-title">
          <div className="archive-panel-heading"><h3 id="archive-input-title">{batch ? "Source archives" : singleArchive ? "Source archive" : "Files to include"}</h3>
            {(!singleArchive || batch) && files.length > 0 && <button type="button" className="clear-files" disabled={working} onClick={() => remove(null)}>Clear all</button>}
          </div>
          {files.length > 0 ? <>
            <ul className="source-list" aria-label="Selected items">
              {files.map((file, index) => <li key={index}>
                <span className="archive-source-icon"><Icon name={file.directory ? "folder" : singleArchive ? "archive" : "file"} size={18} /></span>
                <div className="archive-source-name"><span className="filename" title={file.name}>{file.name}</span>
                  <small>{file.directory ? "Folder" : file.bytes !== null ? formatBytes(file.bytes) : "File"}</small></div>
                <button className="icon-button" type="button" disabled={working} aria-label={`Remove ${file.name}`} title="Remove from selection" onClick={() => remove(index)}><Icon name="close" size={16} /></button>
              </li>)}
            </ul>
            <div className="archive-actions">{inputActions}</div>
          </> : <div className="archive-drop-well">
            <span className="archive-tool-icon"><Icon name={singleArchive ? "archive" : "folder"} size={27} /></span>
            <div><strong>{batch ? "Drop up to 32 archives here" : singleArchive ? "Drop an archive here" : "Drop files and folders here"}</strong>
              <p>{singleArchive ? "ZIP, 7Z, TAR and compressed files" : "Choose individual files or an entire folder."}</p></div>
            <div className="archive-actions">{inputActions}</div>
            {!desktop && <small>Open the desktop app to select local files.</small>}
          </div>}
        </section>
        <form className="archive-settings" onSubmit={event => { event.preventDefault(); void runTool(); }}>
          <div className="archive-panel-heading"><h3>{inspect ? "Inspection options" : extract ? "Extraction options" : "Output settings"}</h3></div>
          <fieldset className="editor-fields" disabled={working}>
            {!extract && !inspect && <label>Archive format<select value={format} onChange={event => {
              setFormat(event.target.value as Format);
              setResult(null);
            }}>{formats.filter(item => !protect || item.id === "zip" || item.id === "seven_zip").map(item =>
              <option value={item.id} key={item.id}>{item.label}</option>)}
            </select></label>}
            {!extract && !inspect && !protect && <p className="archive-option-note">{formatInfo?.hint}</p>}
            {singleArchive && <details className="archive-password">
              <summary><Icon name="protect" size={15} />Archive password <span>Optional</span></summary>
              <label>Password<input type="password" value={password} onChange={event => setPassword(event.target.value)} maxLength={256} /></label>
            </details>}
            {protect && <>
              <label>Password<input type="password" autoComplete="new-password" minLength={8} maxLength={256} required value={password} onChange={event => setPassword(event.target.value)} /></label>
              <label>Confirm password<input type="password" autoComplete="new-password" maxLength={256} required value={confirmPassword} onChange={event => setConfirmPassword(event.target.value)} /></label>
              {confirmPassword && password !== confirmPassword && <p className="archive-option-note" role="status">Passwords must match.</p>}
              <p className="archive-option-note">Use at least 8 characters. AES-256 encrypts file contents. File names stay visible.</p>
            </>}
            {inspect && <label className="check-option"><input type="checkbox" checked={integrity}
              onChange={event => { setIntegrity(event.target.checked); setInspection(null); setEditing(false); }} /><span>Test integrity<small>Read entry data and check available checksums.</small></span></label>}
            {extract && <p className="archive-option-note">{batch ? "Choose a shared destination. The optional password applies to all archives." : "Choose a destination next. ByteCraft creates a separate folder for the contents."}</p>}
          </fieldset>
          <div className="archive-submit">
            {!files.length && <p className="archive-option-note">{singleArchive ? "Choose an archive to continue." : "Add files or folders to continue."}</p>}
            <button className="primary" type="submit" disabled={!canChoose || !files.length || (protect && !usablePassword)}>{batch ? "Extract archives" : current.action}<Icon name="arrow" size={16} /></button>
            {running && <button type="button" className="secondary" disabled={cancelling} onClick={async () => {
              try { setCancelling(await invoke<boolean>("cancel_archive_create")); }
              catch (cause) { setError(String(cause)); }
            }}>Cancel job</button>}
          </div>
        </form>
      </div>
      <div className="archive-feedback" role="status">{running ? cancelling ? "Cancelling…" : batchProgress ? `Archive ${batchProgress.completed + 1} of ${batchProgress.total} · ${batchProgress.name}` : inspect ? "Reading archive…" : "Choose a destination or wait for verification." : ""}</div>
      {error && <p className="error-box" role="alert">{error}</p>}
    </section>
    {inspection && <section ref={resultRegion} tabIndex={-1} className="result-panel archive-result" aria-label="Archive contents">
      <div className="archive-panel-heading">
        <div><h3>{inspection.entries.length.toLocaleString()} {inspection.entries.length === 1 ? "entry" : "entries"}</h3>
          <p>{inspection.format} · {formatBytes(inspection.input_bytes)}{inspection.checked && " · Integrity check passed"}</p></div>
        <div className="archive-inspector-actions">
          {editableZip && !editing && <button className="secondary small" disabled={working} onClick={startEdit}><Icon name="edit" size={16} />Edit ZIP</button>}
          <label className="archive-entry-search"><Icon name="search" size={16} /><input type="search" aria-label="Filter by file name or path" placeholder="Filter by file name or path" value={entryQuery} onChange={event => setEntryQuery(event.target.value)} /></label>
        </div>
      </div>
      <div className="archive-table" tabIndex={0} role="region" aria-label="Archive entry details">
        <table>
          <thead><tr><th scope="col">Path</th><th scope="col">Size</th><th scope="col">Compressed</th><th scope="col">Modified</th><th scope="col">Method</th>{editing && <th scope="col">Edit</th>}</tr></thead>
          <tbody>{visibleEntries.map(entry => <tr key={entry.path}>
            <td>{!entry.directory && canPreviewEntry(entry.path, entry.bytes)
              ? <button type="button" className="archive-entry-link" disabled={working}
                aria-label={`Preview ${entry.path}`} onClick={event => openPreview(entry.path, event.currentTarget)}>{entry.path}</button>
              : entry.directory ? entry.path + "/" : entry.path}</td>
            <td>{entry.bytes === null ? "—" : formatBytes(entry.bytes)}</td>
            <td>{entry.compressed_bytes === null ? "—" : formatBytes(entry.compressed_bytes)}</td>
            <td>{modifiedDate(entry.modified)}</td><td>{entry.method}{entry.encrypted && " · Encrypted"}</td>
            {editing && <td><div className="archive-row-edits">
              {editNames.has(entry.path) ? <button className="text-button" disabled={working} onClick={() => setChanges(previous => previous.filter(item => item.path !== entry.path))}>Undo</button>
              : <>
                <button className="text-button" aria-label={`Rename ${entry.path}`} disabled={working} onClick={() => setRename({ path: entry.path, name: entry.path.split("/").at(-1) ?? "" })}>Rename</button>
                <button className="text-button" aria-label={`Remove ${entry.path} from ZIP`} disabled={working} onClick={() => queueChange({ kind: "remove", path: entry.path })}>Remove</button>
              </>}
            </div></td>}
          </tr>)}
            {!visibleEntries.length && <tr><td colSpan={editing ? 6 : 5}>{entryQuery.trim() ? "No paths match your search." : "This archive is empty."}</td></tr>}
          </tbody>
        </table>
      </div>
      {editing && <div className="archive-zip-editor" aria-label="Review ZIP changes">
        <div className="archive-panel-heading"><div><h3>ZIP changes</h3>
          <p>Save an updated copy. Added files go at the archive root.</p></div>
          <button className="secondary" disabled={working} onClick={addZipFiles}><Icon name="add-image" size={16} />Add files to ZIP</button>
        </div>
        {rename && <form className="archive-inline-rename" onSubmit={event => {
          event.preventDefault();
          if (renameAllowed) queueChange({ kind: "rename", path: rename.path, name: rename.name });
        }}>
          <label>New name for {rename.path}<input value={rename.name} onChange={event => setRename({ ...rename, name: event.target.value })} required maxLength={255} /></label>
          <button className="secondary" type="submit" disabled={working || !renameAllowed}>Apply name</button>
          <button className="secondary" type="button" disabled={working} onClick={() => setRename(null)}>Cancel rename</button>
        </form>}
        {(changes.length > 0 || additions.length > 0) && <ul className="archive-zip-changes">
          {changes.map(change => <li key={change.path}>{change.kind === "remove" ? `Remove ${change.path}` : `Rename ${change.path} to ${change.name}`}</li>)}
          {additions.map((file, index) => <li key={index}><span>Add {file.name}</span>
            <button type="button" className="icon-button" aria-label={`Undo adding ${file.name}`} disabled={working}
              onClick={() => run(async () => setAdditions(await invoke<Source[]>("remove_zip_additions", { index })))}><Icon name="close" size={15} /></button></li>)}
        </ul>}
        <div className="archive-actions">
          <button className="primary" disabled={working || !!rename || (!changes.length && !additions.length)} onClick={saveZipEdit}>Save updated ZIP<Icon name="arrow" size={16} /></button>
          <button className="secondary" disabled={working} onClick={() => setEditing(false)}>Cancel edits</button>
        </div>
      </div>}
    </section>}
    {batchResult && <section ref={resultRegion} tabIndex={-1} className="result-panel archive-result" aria-label="Batch extraction result">
      <div className="archive-panel-heading"><div><h3>Batch report</h3>
        <p>{batchResult.items.filter(item => item.path).length} of {batchResult.total} extracted
          {batchResult.total > batchResult.items.length && ` · ${batchResult.total - batchResult.items.length} skipped`}</p></div>
        <button className="secondary" disabled={working} onClick={() => run(() => invoke("open_pdf_output", { containingFolder: true }))}><Icon name="folder" size={16} />Open destination</button>
      </div>
      <ul className="archive-batch-report">
        {batchResult.items.map((item, index) => <li key={index}><strong>{item.name}</strong>
          <span>{item.path ?? item.error}</span></li>)}
      </ul>
    </section>}
    {result && <section ref={resultRegion} tabIndex={-1} className="result-panel archive-result" aria-label={extract ? "Extracted files" : "Saved archive"}>
      <div className="result-heading"><span className="result-check"><Icon name="check" size={17} /></span><h2>{extract ? "Archive extracted" : "Archive saved"}</h2></div>
      <dl className="result-measures">
        <div><dt>Entries</dt><dd>{result.entries.toLocaleString()}</dd></div>
        <div><dt>Source size</dt><dd>{formatBytes(result.input_bytes)}</dd></div>
        <div><dt>{extract ? "Extracted size" : "Archive size"}</dt><dd>{formatBytes(result.output_bytes)}</dd></div>
      </dl>
      <div className="result-destination"><span>{extract ? "Output folder" : "Saved file"}</span><p>{result.path}</p></div>
      <div className="archive-actions">
        <button className="secondary" disabled={working} onClick={() => run(() => invoke("open_pdf_output", { containingFolder: true }))}><Icon name="folder" size={16} />{extract ? "Open output folder" : "Show in folder"}</button>
        {!extract && <button className="secondary" disabled={working} onClick={() => switchTool("inspect", true)}><Icon name="search" size={16} />Inspect saved archive</button>}
      </div>
    </section>}
  </div>;
}
