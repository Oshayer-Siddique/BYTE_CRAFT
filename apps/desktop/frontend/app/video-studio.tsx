"use client";

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useEffectEvent, useRef, useState } from "react";
import { formatBytes } from "./pdf-result";
import { Icon } from "./studio-icon";

type Source = { name: string; bytes: number; width: number; height: number; codec: string; duration: string | null };
type Result = { kind: "saved"; path: string; input_bytes: number; output_bytes: number; method: string }
  | { kind: "no_savings"; input_bytes: number };

function durationLabel(duration: string | null) {
  const seconds = Math.round(Number(duration));
  if (!duration || !Number.isFinite(seconds) || seconds < 0) return "";
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

export default function VideoStudio({ desktop, onBusy }: { desktop: boolean; onBusy: (busy: boolean) => void }) {
  const [source, setSource] = useState<Source | null>(null);
  const [result, setResult] = useState<Result | null>(null);
  const [activity, setActivity] = useState("");
  const [stage, setStage] = useState("");
  const [cancelling, setCancelling] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [error, setError] = useState("");
  const locked = useRef(false);

  async function run(label: string, action: () => Promise<void>) {
    if (locked.current || !desktop) return;
    locked.current = true;
    setActivity(label);
    setStage("");
    setError("");
    onBusy(true);
    try { await action(); }
    catch (cause) { setError(String(cause)); }
    finally {
      setActivity("");
      setStage("");
      setCancelling(false);
      locked.current = false;
      onBusy(false);
    }
  }

  function choose(dropped = false) {
    void run("Opening video…", async () => {
      const next = await invoke<Source | null>("select_video_source", { dropped });
      if (next) {
        setSource(next);
        setResult(null);
      }
    });
  }

  const onDrag = useEffectEvent((phase: string) => {
    setDragging(phase === "enter" && !locked.current);
    if (phase === "drop" && !locked.current) choose(true);
  });

  useEffect(() => {
    if (!desktop) return;
    let live = true;
    void invoke<Source | null>("video_source").then(
      value => { if (live && !locked.current) setSource(value); },
      cause => { if (live) setError(String(cause)); },
    );
    const subscriptions = [
      listen<string>("studio-file-drag", ({ payload }) => { if (live) onDrag(payload); }),
      listen<string>("video-job-stage", ({ payload }) => { if (live) setStage(payload); }),
    ].map(promise => promise.catch(() => undefined));
    return () => { live = false; for (const subscription of subscriptions) void subscription.then(stop => stop?.()); };
  }, [desktop]);

  return <div className="archive-studio video-studio">
    {dragging && <div className="drop-overlay"><div><Icon name="file" size={32} /><strong>Drop a video to open it</strong></div></div>}
    <section className="archive-workbench" aria-labelledby="video-compression">
      <header className="archive-workflow"><span className="archive-tool-icon"><Icon name="images" size={22} /></span>
        <div><h2 id="video-compression">Maximum Lossless</h2><p>Find a smaller MKV copy while preserving every video frame and the original audio.</p></div>
      </header>
      <div className="archive-layout">
        <section className="archive-input">
          <div className="archive-panel-heading"><h3>Source video</h3></div>
          {source ? <>
            <ul className="source-list"><li><span className="archive-source-icon"><Icon name="file" size={18} /></span><div className="archive-source-name">
              <span className="filename" title={source.name}>{source.name}</span>
              <small>{[formatBytes(source.bytes), `${source.width} × ${source.height}`, source.codec.toUpperCase(), durationLabel(source.duration)].filter(Boolean).join(" · ")}</small>
            </div></li></ul>
            <div className="archive-actions"><button type="button" className="secondary" disabled={Boolean(activity)} onClick={() => choose()}>Change video</button></div>
          </> : <div className="archive-drop-well">
            <span className="archive-tool-icon"><Icon name="file" size={24} /></span><strong>Drop a video here</strong>
            <button type="button" className="secondary" disabled={!desktop || Boolean(activity)} onClick={() => choose()}><Icon name="folder" size={16} />Choose video</button>
          </div>}
        </section>
        <section className="archive-settings">
          <div className="archive-panel-heading"><h3>Output</h3></div>
          <p>ByteCraft compares stream copy and FFV1. It saves a new file if a smaller copy passes verification.</p>
          <div className="archive-submit">
            <button type="button" className="primary" disabled={!source || Boolean(activity)} onClick={() => {
              void run("Choose where to save the copy.", async () => {
                setResult(await invoke<Result | null>("run_video_lossless"));
              });
            }}>Compress to MKV<Icon name="arrow" size={16} /></button>
            {stage && <button type="button" className="secondary" disabled={cancelling} onClick={async () => {
              try { setCancelling(await invoke<boolean>("cancel_video_job")); }
              catch (cause) { setError(String(cause)); }
            }}>Cancel job</button>}
          </div>
        </section>
      </div>
      <div className="archive-feedback" role="status">{cancelling ? "Cancelling…" : stage || activity}</div>
      {error && <p className="error-box" role="alert">{error}</p>}
    </section>
    {result && <section className="result-panel archive-result" aria-label="Compression result" role="status">
      <div className="result-heading"><span className="result-check"><Icon name="check" size={17} /></span>
        <h2>{result.kind === "saved" ? "Lossless copy saved" : "No lossless size savings"}</h2></div>
      {result.kind === "saved" && <>
        <div className="result-destination"><span>{formatBytes(result.input_bytes)} → {formatBytes(result.output_bytes)} · {((1 - result.output_bytes / result.input_bytes) * 100).toFixed(1)}% smaller</span><p>{result.path}</p></div>
        <p>{result.method} · Verified frames and audio</p>
        <button type="button" className="secondary" onClick={() => {
          void run("Opening folder…", () => invoke<void>("open_pdf_output", { containingFolder: true }));
        }}><Icon name="folder" size={16} />Show in folder</button>
      </>}
    </section>}
  </div>;
}
