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

export default function DataStudio({ desktop, onBusy }: {
  desktop: boolean;
  onBusy: (value: boolean) => void;
}) {
  const [source, setSource] = useState<Source | null>(null);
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
      file => { if (live && !interaction.current) setSource(file); },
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
    if (!checksum) return;
    result.current?.focus({ preventScroll: true });
    result.current?.scrollIntoView({ block: "nearest" });
  }, [checksum]);

  function submit() {
    void run(async () => {
      setRunning(true);
      setChecksum(null);
      setCopied(false);
      try {
        setChecksum(await invoke<ChecksumResult>("run_data_checksum", { algorithm, expected: expected.trim() || null }));
      } finally {
        setRunning(false);
        setCancelling(false);
      }
    });
  }

  return <div className="archive-studio data-studio">
    {dragging && <div className="drop-overlay"><div><Icon name="file" size={32} /><strong>Drop one file into Data Studio</strong></div></div>}
    <section className="archive-workbench" aria-labelledby="data-tool-title">
      <header className="archive-workflow"><span className="archive-tool-icon"><Icon name="shield" size={22} /></span>
        <div><h2 id="data-tool-title">File checksum</h2><p>Calculate a digest or compare it with an expected value.</p></div>
      </header>
      <div className="archive-layout">
        <section className="archive-input" aria-labelledby="data-input-title">
          <div className="archive-panel-heading"><h3 id="data-input-title">Source file</h3></div>
          {source ? <>
            <ul className="source-list"><li>
              <span className="archive-source-icon"><Icon name="file" size={18} /></span>
              <div className="archive-source-name"><span className="filename" title={source.name}>{source.name}</span><small>{formatBytes(source.bytes)}</small></div>
              <button className="icon-button" type="button" disabled={working} aria-label="Remove selected file" onClick={() => run(async () => {
                await invoke("clear_data_source"); setSource(null); setChecksum(null); setExpected("");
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
          <div className="archive-panel-heading"><h3>Checksum options</h3></div>
          <fieldset className="editor-fields" disabled={working}>
            <label>Algorithm<select value={algorithm} onChange={event => {
              setAlgorithm(event.target.value as Algorithm); setChecksum(null); setCopied(false);
            }}>{Object.entries(algorithms).map(([value, label]) => <option value={value} key={value}>{label}</option>)}</select></label>
            {algorithm === "md5" && <p className="archive-option-note">MD5 is for compatibility with existing checksums.</p>}
            <label>Expected checksum <input value={expected} placeholder="Optional" spellCheck={false} maxLength={256}
              onChange={event => { setExpected(event.target.value); setChecksum(null); setCopied(false); }} /></label>
          </fieldset>
          <div className="archive-submit">
            <button className="primary" type="submit" disabled={!desktop || working || !source}>{expected.trim() ? "Verify checksum" : "Calculate checksum"}<Icon name="arrow" size={16} /></button>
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
