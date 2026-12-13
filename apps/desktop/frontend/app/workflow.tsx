"use client";

import { invoke } from "@tauri-apps/api/core";
import { useRef, useState } from "react";
import { formatBytes } from "./pdf-result";

const operations = {
  pdf_lossless: "PDF · Compress losslessly",
  pdf_balanced: "PDF · Balanced compression",
  image_png: "Image · Convert to PNG",
  image_jpeg: "Image · Convert to JPEG",
  video_lossless: "Video · Maximum lossless MKV",
  csv_json: "Data · Convert CSV with headers to JSON",
  archive_extract: "Archive · Extract without a password",
  audio_lossless: "Audio · Maximum Lossless FLAC",
  audio_wav: "Audio · Convert to WAV",
  audio_mp3: "Audio · Compress to MP3",
  audio_opus: "Audio · Compress to Opus",
} as const;

type Operation = keyof typeof operations;
type FileDetails = { format: string; properties: string[]; warning: string | null };
type Input = { name: string; bytes: number };
type Outcome = { status: string; output: string | null; detail: string | null };
type Item = Input & { index: number; status: string; output?: string | null; detail?: string | null };

type Recent = { id: string; input: string; operation: string; status: string; output: string | null; finished_at: number };
type Preset = { name: string; operation: Operation; quality: number; audioKbps?: number };
const presetKey = "bytecraft.batch-presets.v1";

function readPresets(): Preset[] {
  try {
    const value = JSON.parse(localStorage.getItem(presetKey) ?? "[]");
    if (!Array.isArray(value)) return [];
    return value.filter(item => item && typeof item.name === "string" && item.name.length <= 50
      && Object.hasOwn(operations, item.operation) && Number.isInteger(item.quality)
      && item.quality >= 1 && item.quality <= 100).slice(0, 20);
  } catch { return []; }
}

export default function Workflow({ disabled }: { disabled: boolean }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const stop = useRef(false);
  const [remember, setRemember] = useState(true);
  const [selectedDetails, setSelectedDetails] = useState<{ index: number; value?: FileDetails } | null>(null);
  const [history, setHistory] = useState<Recent[]>([]);
  const [tab, setTab] = useState<"batch" | "recent">("batch");
  const [items, setItems] = useState<Item[]>([]);
  const [operation, setOperation] = useState<Operation>("pdf_lossless");
  const [audioKbps, setAudioKbps] = useState(128);
  const [quality, setQuality] = useState(85);
  const [presets, setPresets] = useState<Preset[]>([]);
  const [presetName, setPresetName] = useState("");
  const [selectedPreset, setSelectedPreset] = useState("");
  const validQuality = Number.isInteger(quality) && quality >= 1 && quality <= 100;
  const [destination, setDestination] = useState("");
  const [picking, setPicking] = useState(false);
  const [running, setRunning] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [error, setError] = useState("");
  const queued = items.filter(item => item.status === "Queued");
  const failed = items.filter(item => item.status === "Failed" || item.status === "Cancelled");

  function savePresets(next: Preset[]) {
    try {
      localStorage.setItem(presetKey, JSON.stringify(next));
      setPresets(next);
      setError("");
      return true;
    } catch {
      setError("Could not save presets on this device.");
      return false;
    }
  }

  function applyPreset(name: string) {
    setSelectedPreset(name);
    const preset = presets.find(item => item.name === name);
    if (preset) {
      setOperation(preset.operation);
      setSelectedDetails(null);
      setQuality(preset.quality);
      setAudioKbps([48, 64, 96, 128, 160, 192, 256].includes(preset.audioKbps ?? 0) ? preset.audioKbps! : 128);
      setPresetName(preset.name);
    }
  }

  async function showRecent() {
    setTab("recent");
    setError("");
    try { setHistory(await invoke<Recent[]>("recent_workflow_jobs")); }
    catch (cause) { setError(String(cause)); }
  }

  async function historyAction(command: string, args?: { id: string }) {
    setError("");
    try {
      await invoke(command, args);
      if (command === "clear_workflow_history") setHistory([]);
    } catch (cause) { setError(String(cause)); }
  }

  async function inspect(index: number) {
    if (selectedDetails?.index === index) { setSelectedDetails(null); return; }
    setSelectedDetails({ index });
    setPicking(true);
    setError("");
    try {
      const value = await invoke<FileDetails>("inspect_workflow_file", { index, operation });
      setSelectedDetails({ index, value });
    } catch (cause) {
      setSelectedDetails(null);
      setError(String(cause));
    } finally { setPicking(false); }
  }

  async function pick(folder: boolean) {
    setPicking(true);
    setError("");
    try {
      if (folder) {
        const path = await invoke<string | null>("pick_workflow_destination");
        if (path) setDestination(path);
      } else {
        const files = await invoke<Input[] | null>("pick_workflow_inputs");
        if (files) {
          setSelectedDetails(null);
          setItems(files.map((file, index) => ({ ...file, index, status: "Queued" })));
        }
      }
    } catch (cause) {
      setError(String(cause));
    } finally {
      setPicking(false);
    }
  }

  async function chooseSourceFolder() {
    const first = queued[0];
    if (!first) return;
    setError("");
    setPicking(true);
    try { setDestination(await invoke<string>("use_workflow_source_folder", { index: first.index })); }
    catch (cause) { setError(String(cause)); }
    finally { setPicking(false); }
  }

  async function run() {
    stop.current = false;
    setRunning(true);
    setError("");
    function update(index: number, change: Partial<Item>) {
      setItems(previous => previous.map(item => item.index === index ? { ...item, ...change } : item));
    }
    try {
      for (const item of queued) {
        if (stop.current) break;
        update(item.index, { status: "Running" });
        try {
          const result = await invoke<Outcome>("run_workflow_file", { index: item.index, operation, quality, remember, audioKbps });
          update(item.index, result);
        } catch (cause) {
          update(item.index, { status: "Failed", detail: String(cause) });
        }
      }
    } finally {
      setRunning(false);
      setStopping(false);
    }
  }

  async function cancel() {
    stop.current = true;
    setStopping(true);
    try { await invoke("cancel_workflow_file"); }
    catch (cause) { setError(String(cause)); }
  }

  return <>
    <button type="button" className="secondary" disabled={disabled} onClick={() => {
      setPresets(readPresets());
      try { setRemember(localStorage.getItem("bytecraft.batch-history") !== "off"); } catch {}
      dialog.current?.showModal();
    }}>Jobs</button>
    <dialog ref={dialog} className="workflow-dialog" aria-labelledby="workflow-title"
      onCancel={event => { if (running || picking) event.preventDefault(); }}>
      <header className="section-line">
        <div><h2 id="workflow-title">Batch jobs</h2><p>Apply one operation to up to 32 files. Files run in order.</p></div>
        <button type="button" className="secondary" disabled={running || picking} onClick={() => dialog.current?.close()}>Close</button>
      </header>
      <nav className="result-actions workflow-tabs" aria-label="Jobs views">
        <button className="secondary" aria-pressed={tab === "batch"} onClick={() => { setError(""); setTab("batch"); }}>Batch queue</button>
        <button className="secondary" disabled={running || picking} aria-pressed={tab === "recent"}
          onClick={() => void showRecent()}>Recent jobs</button>
      </nav>
      {tab === "recent" ? <>
        <p className="crop-help">This device keeps up to 50 batch results.</p>
        <label className="workflow-history-option"><input type="checkbox" checked={remember} onChange={event => {
          const checked = event.target.checked;
          setRemember(checked);
          try { localStorage.setItem("bytecraft.batch-history", checked ? "on" : "off"); } catch {}
        }} /> Remember batch results on this device</label>
        {history.length ? <ul className="workflow-items" aria-label="Recent batch jobs">
          {history.map(entry => <li key={entry.id}>
            <div><strong>{entry.input}</strong>
              <small>{entry.operation} · {entry.status} · {new Date(entry.finished_at * 1000).toLocaleString()}</small>
            </div>
            {entry.output && <button className="secondary" onClick={() => void historyAction("open_workflow_output_folder", { id: entry.id })}>Open output folder</button>}
          </li>)}
        </ul> : <p>No recent jobs.</p>}
        <button className="secondary" disabled={!history.length} onClick={() => void historyAction("clear_workflow_history")}>Clear history</button>
      </> : <>
      <div className="workflow-controls">
        <label>Operation<select disabled={running || picking} value={operation}
          onChange={event => { setSelectedDetails(null); setOperation(event.target.value as Operation); }}>
          {Object.entries(operations).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
        </select></label>
        {operation === "image_jpeg" && <label>JPEG quality
          <input type="number" min="1" max="100" value={quality || ""} disabled={running || picking}
            onChange={event => setQuality(Number(event.target.value))} />
        </label>}
        {(operation === "audio_mp3" || operation === "audio_opus") && <label>Audio bitrate
          <select value={audioKbps} disabled={running || picking} onChange={event => setAudioKbps(Number(event.target.value))}>
            {[48, 64, 96, 128, 160, 192, 256].map(rate => <option key={rate} value={rate}>{rate} kb/s</option>)}
          </select>
        </label>}
        <details className="workflow-presets">
          <summary>Saved presets</summary>
          <label>Apply preset<select value={selectedPreset} disabled={running || picking}
            onChange={event => applyPreset(event.target.value)}>
            <option value="">Choose a preset</option>
            {presets.map(item => <option key={item.name}>{item.name}</option>)}
          </select></label>
          <form className="result-actions" onSubmit={event => {
            event.preventDefault();
            const name = presetName.trim();
            if (!name || !validQuality) return;
            const next = [{ name, operation, quality, audioKbps }, ...presets.filter(item => item.name !== name)].slice(0, 20);
            if (savePresets(next)) setSelectedPreset(name);
          }}>
            <label>Preset name<input maxLength={50} required value={presetName} disabled={running || picking}
              onChange={event => setPresetName(event.target.value)} /></label>
            <button className="secondary" disabled={running || picking || !presetName.trim() || !validQuality}>
              {presets.some(item => item.name === presetName.trim()) ? "Update preset" : "Save preset"}
            </button>
            {selectedPreset && <button type="button" className="secondary" disabled={running || picking}
              onClick={() => {
                if (savePresets(presets.filter(item => item.name !== selectedPreset))) {
                  setSelectedPreset("");
                  setPresetName("");
                }
              }}>Delete preset</button>}
          </form>
        </details>
        <div className="result-actions">
          <button type="button" className="secondary" disabled={running || picking} onClick={() => void pick(false)}>Choose files</button>
          <button type="button" className="secondary" disabled={running || picking} onClick={() => void pick(true)}>Choose output folder</button>
          <button type="button" className="secondary" disabled={running || picking || !queued.length}
            onClick={() => void chooseSourceFolder()}>Use first file’s folder</button>
        </div>
        <p className="crop-help">{destination || "Choose where to save results. Existing outputs are preserved."}</p>
      </div>
      {items.length > 0 && <ul className="workflow-items" aria-label="Files in this batch">
        {items.map(item => <li key={item.index}>
          <div><strong>{item.name}</strong><small>{formatBytes(item.bytes)} · {item.status}</small>
          {item.detail && <p>{item.detail}</p>}{item.output && <small>{item.output}</small>}
          {selectedDetails?.index === item.index && <div className="workflow-file-details" role="status">
            {selectedDetails.value ? <>
              <strong>{selectedDetails.value.format}</strong>
              {selectedDetails.value.properties.map((property, index) => <small key={index}>{property}</small>)}
              {selectedDetails.value.warning && <p>{selectedDetails.value.warning}</p>}
            </> : "Inspecting file…"}
          </div>}</div>
          <div className="result-actions">
          <button type="button" className="secondary" disabled={running || picking}
            aria-expanded={selectedDetails?.index === item.index} onClick={() => void inspect(item.index)}>File details</button>
          {item.status === "Queued" && <button type="button" className="secondary" disabled={running || picking}
            aria-label={`Remove ${item.name}`} onClick={() => setItems(previous => previous.filter(row => row.index !== item.index))}>Remove</button>}
          </div>
        </li>)}
      </ul>}
      <footer className="result-actions">
        <button type="button" className="primary" disabled={running || picking || !destination || !queued.length || !validQuality} onClick={() => void run()}>Run {queued.length || ""} {queued.length === 1 ? "file" : "files"}</button>
        {running && <button type="button" className="secondary" disabled={stopping} onClick={() => void cancel()}>Cancel batch</button>}
        {!running && failed.length > 0 && <button type="button" className="secondary" disabled={picking}
          onClick={() => setItems(previous => previous.map(item => failed.includes(item) ? { ...item, status: "Queued", detail: null } : item))}>Requeue failed or cancelled</button>}
        {items.some(item => !["Queued", "Running"].includes(item.status)) && <button type="button" className="secondary" disabled={running || picking}
          onClick={() => setItems(previous => previous.filter(item => item.status === "Queued"))}>Clear finished</button>}
        <span role="status">{stopping ? "Stopping batch…" : running ? `${queued.length} waiting` : ""}</span>
      </footer>
      </>}
      {error && <p role="alert" className="error-box">{error}</p>}
    </dialog>
  </>;
}
