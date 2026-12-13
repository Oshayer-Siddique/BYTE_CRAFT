"use client";

import Image from "next/image";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { type FormEvent, useEffect, useEffectEvent, useRef, useState } from "react";
import { formatBytes } from "./pdf-result";
import { Icon } from "./studio-icon";
import { ComparisonPlayer, displayTime, unpackMedia, videoSeconds as seconds, type Comparison, type RawMedia, type SampleInfo } from "./video-media";

import { VideoTimeline } from "./video-timeline";

const tools = [
  { id: "compress", title: "Compress", hint: "Smaller video files", icon: "compress", action: "Save compressed copy" },
  { id: "target", title: "Target size", hint: "Fit an upload limit", icon: "target", action: "Compress to target" },
  { id: "convert", title: "Convert", hint: "Change file format", icon: "insert", action: "Convert video" },
  { id: "trim", title: "Trim", hint: "Keep a section", icon: "edit", action: "Save trimmed clip" },
  { id: "merge", title: "Merge", hint: "Join videos in order", icon: "merge", action: "Merge clips" },
  { id: "audio", title: "Extract audio", hint: "Save a sound track", icon: "extract", action: "Extract audio" },
  { id: "gif", title: "Make a GIF", hint: "Create a short loop", icon: "images", action: "Save GIF" },
  { id: "frames", title: "Export frames", hint: "Save stills or thumbnails", icon: "grid", action: "Export frames" },
] as const;

type Tool = typeof tools[number]["id"];
type Mode = "padding" | "lossless" | "compress";
type Source = { name: string; bytes: number; width: number; height: number; codec: string; duration: string | null; audio: string[]; padding_supported: boolean };
type Result = { kind: "saved"; path: string; input_bytes: number; output_bytes: number; method: string; target_bytes: number | null }
  | { kind: "no_savings"; input_bytes: number; target_bytes: number | null };
type Advice = {
  video_bytes: number | null; audio_bytes: number | null;
  removable_video_fraction: number | null; samples: number;
  recommended: "padding" | "lossless" | "target" | "inspect";
};
type JobProgress = { percent: number; processed_seconds: number; duration_seconds: number; eta_seconds: number | null };
type Clip = { name: string; index: number };

function durationLabel(duration: string | null) {
  const seconds = Math.round(Number(duration));
  if (!duration || !Number.isFinite(seconds) || seconds < 0) return "";
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

export default function VideoStudio({ desktop, onBusy }: { desktop: boolean; onBusy: (busy: boolean) => void }) {
  const [source, setSource] = useState<Source | null>(null);
  const [clips, setClips] = useState<Clip[]>([]);
  const [tool, setTool] = useState<Tool>("compress");
  const [advice, setAdvice] = useState<Advice | "unavailable" | null>(null);
  const [mode, setMode] = useState<Mode>("lossless");
  const [rate, setRate] = useState("quality");
  const [audioMode, setAudioMode] = useState("aac");
  const [audioFormat, setAudioFormat] = useState("m4a");
  const [audioTrack, setAudioTrack] = useState(0);
  const [frameMode, setFrameMode] = useState("single");
  const [sample, setSample] = useState<Comparison | null>(null);
  const [preview, setPreview] = useState<{ url: string; time: string } | null>(null);
  const [result, setResult] = useState<Result | null>(null);
  const [activity, setActivity] = useState("");
  const [stage, setStage] = useState("");
  const [progress, setProgress] = useState<JobProgress | null>(null);
  const [cancelling, setCancelling] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [error, setError] = useState("");
  const locked = useRef(false);
  const sampleId = useRef(0);
  const resultPanel = useRef<HTMLElement>(null);
  const selected = tools.find((entry) => entry.id === tool)!;
  const padding = source?.padding_supported;
  const duration = Number(source?.duration) || 0;

  async function run(label: string, action: () => Promise<void>) {
    if (locked.current || !desktop) return;
    locked.current = true;
    setActivity(label);
    setStage("");
    setProgress(null);
    setError("");
    onBusy(true);
    try { await action(); }
    catch (cause) { setError(cause instanceof Error ? cause.message : String(cause)); }
    finally {
      setActivity("");
      setStage("");
      setProgress(null);
      setCancelling(false);
      locked.current = false;
      onBusy(false);
    }
  }

  function choose(dropped = false) {
    void run(tool === "merge" ? "Opening clips…" : "Opening video…", async () => {
      if (tool === "merge") {
        const next = await invoke<string[] | null>("select_video_clips", { dropped });
        if (next) {
          setClips(next.map((name, index) => ({ name, index })));
          setResult(null);
        }
      } else {
        const next = await invoke<Source | null>("select_video_source", { dropped });
        if (next) {
          setAdvice(null);
          setSource(next);
          setPreview(null);
          setSample(null);
          setMode(next.padding_supported ? "padding" : "lossless");
          setAudioTrack(0);
          if (next.audio.some(codec => codec !== "aac")) setAudioMode("aac");
          setResult(null);
        }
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
      value => {
        if (!live || locked.current) return;
        setSource(value);
        if (value?.padding_supported) setMode("padding");
      },
      cause => { if (live) setError(String(cause)); },
    );
    const subscriptions = [
      listen<string>("studio-file-drag", ({ payload }) => { if (live) onDrag(payload); }),
      listen<string>("video-job-stage", ({ payload }) => {
        if (live) { setStage(payload); setProgress(null); }
      }),
      listen<JobProgress>("video-job-progress", ({ payload }) => {
        if (live) setProgress(payload);
      }),
    ].map(promise => promise.catch(() => undefined));
    return () => { live = false; for (const subscription of subscriptions) void subscription.then(stop => stop?.()); };
  }, [desktop]);

  useEffect(() => {
    if (!source || !desktop) return;
    let live = true;
    void invoke<Advice>("video_compression_advice").then(
      value => { if (live) setAdvice(value); },
      () => { if (live) setAdvice("unavailable"); },
    );
    return () => { live = false; };
  }, [desktop, source]);

  useEffect(() => {
    if (!result) return;
    resultPanel.current?.focus({ preventScroll: true });
    resultPanel.current?.scrollIntoView({ block: "nearest" });
  }, [result]);

  function moveClip(index: number, offset: number) {
    setClips(current => {
      const next = [...current];
      [next[index], next[index + offset]] = [next[index + offset], next[index]];
      return next;
    });
  }

  function showPreview(form: HTMLFormElement | null) {
    if (!form) return;
    const value = String(new FormData(form).get("start") ?? "").trim();
    void run("Loading frame preview…", async () => {
      const url = await invoke<string>("preview_video_frame", { time: seconds(value) });
      setPreview({ url, time: value });
    });
  }

  function encodingOptions(values: FormData) {
    return {
      codec: values.get("codec"),
      height: Number(values.get("height")) || null,
      fps: Number(values.get("fps")) || null,
      audio: { mode: audioMode, kbps: Number(values.get("audio-kbps")) },
    };
  }

  function encodingRate(values: FormData) {
    return { mode: rate, crf: Number(values.get("crf")), kbps: Number(values.get("video-kbps")) };
  }

  function showComparison(form: HTMLFormElement | null) {
    if (!form || !form.reportValidity()) return;
    const values = new FormData(form);
    void run("Preparing a comparison…", async () => {
      const response = await invoke<RawMedia>("sample_video_compression", {
        start: seconds(String(values.get("sample-start") ?? "").trim()),
        options: encodingOptions(values),
        goal: tool === "target"
          ? { kind: "target", bytes: Math.round(Number(values.get("megabytes")) * 1_000_000) }
          : { kind: "quality", rate: encodingRate(values) },
      });
      setSample({ id: ++sampleId.current, ...unpackMedia<SampleInfo>(response, 2) });
    });
  }

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const values = new FormData(event.currentTarget);
    const value = (key: string) => String(values.get(key) ?? "");
    const number = (key: string) => Number(value(key));
    const time = (key: string) => seconds(value(key).trim());
    const range = () => ({ start: time("start"), end: time("end") });
    const options = () => encodingOptions(values);
    const request = () => {
      switch (tool) {
        case "compress": return mode === "compress"
          ? { tool, options: options(), rate: encodingRate(values) }
          : { tool: mode };
        case "target": return { tool, options: options(), bytes: Math.round(number("megabytes") * 1_000_000) };
        case "convert": return { tool, format: value("container"), copy: value("conversion") === "copy" };
        case "trim": return { tool, range: range(), fast: value("trim") === "copy" };
        case "merge": return { tool, order: clips.map(clip => clip.index), copy: value("merge") === "copy" };
        case "audio": return { tool, options: { format: audioFormat, track: audioTrack, copy: value("audio-copy") === "on", kbps: number("extract-kbps") } };
        case "gif": return { tool, options: { range: range(), width: number("gif-width"), fps: number("gif-fps") } };
        case "frames": return { tool, options: { start: time("start"), end: frameMode === "sequence" ? time("end") : 0, interval: frameMode === "sequence" ? number("interval") : 0, width: number("thumbnail") || null } };
      }
    };
    void run("Choose where to save the output.", async () => {
      const next = await invoke<Result | null>("run_video_job", { request: request() });
      if (next) setResult(next);
    });
  }

  const ready = tool === "merge" ? clips.length >= 2 : Boolean(source) && (tool !== "audio" || Boolean(source?.audio.length));
  const encode = tool === "target" || (tool === "compress" && mode === "compress");
  const rangeNeeded = tool === "gif" || (tool === "frames" && frameMode === "sequence");
  const endTime = tool === "gif" ? Math.min(8, duration) : duration;
  const defaultTarget = source ? Math.max(0.066, Math.floor(source.bytes / 2e6)) : 25;
  const action = tool === "compress" && mode === "padding" ? "Optimize MP4"
    : tool === "compress" && mode === "lossless" ? "Compress to MKV" : selected.action;

  return <div className="archive-studio video-studio">
    {dragging && <div className="drop-overlay"><div><Icon name="file" size={32} /><strong>{tool === "merge" ? "Drop two to eight clips" : "Drop a video to open it"}</strong></div></div>}
    <nav className="archive-tools video-tools" aria-label="Video tools">
      {tools.map(entry => <button key={entry.id} type="button" aria-pressed={tool === entry.id} disabled={Boolean(activity)}
        onClick={() => { setTool(entry.id); setResult(null); setSample(null); setPreview(null); setError(""); }}>
        <span className="archive-tool-icon"><Icon name={entry.icon} size={18} /></span>
        <span><strong>{entry.title}</strong><small>{entry.hint}</small></span>
      </button>)}
    </nav>
    <section className="archive-workbench" aria-labelledby="video-task-heading">
      <header className="archive-workflow">
        <span className="archive-tool-icon"><Icon name={selected.icon} size={22} /></span>
        <div><h2 id="video-task-heading">{selected.title}</h2><p>{selected.hint}</p></div>
      </header>
      <div className="archive-layout">
        <section className="archive-input">
          <div className="archive-panel-heading"><h3>{tool === "merge" ? "Clip order" : "Source video"}</h3></div>
          {tool === "merge" && clips.length > 0 ? <>
            <ol className="source-list video-clips">{clips.map((clip, index) => <li key={clip.index}>
              <span className="archive-source-icon">{index + 1}</span>
              <span className="filename" title={clip.name}>{clip.name}</span>
              <button className="icon-button" type="button" disabled={index === 0 || Boolean(activity)} aria-label={`Move ${clip.name} up`} onClick={() => moveClip(index, -1)}><Icon name="up" size={16} /></button>
              <button className="icon-button" type="button" disabled={index === clips.length - 1 || Boolean(activity)} aria-label={`Move ${clip.name} down`} onClick={() => moveClip(index, 1)}><Icon name="down" size={16} /></button>
            </li>)}</ol>
            <div className="archive-actions"><button type="button" className="secondary" disabled={Boolean(activity)} onClick={() => choose()}>Change clips</button></div>
          </> : tool !== "merge" && source ? <>
            <ul className="source-list"><li><span className="archive-source-icon"><Icon name="file" size={18} /></span>
              <div className="archive-source-name"><span className="filename" title={source.name}>{source.name}</span>
                <small>{[formatBytes(source.bytes), `${source.width} × ${source.height}`, source.codec.toUpperCase(), durationLabel(source.duration)].filter(Boolean).join(" · ")}</small>
              </div></li></ul>
            <div className="archive-actions"><button type="button" className="secondary" disabled={Boolean(activity)} onClick={() => choose()}>Change video</button></div>
            {(tool === "compress" || tool === "target") && <div className="video-advice" aria-label="Compression recommendation">
              {advice === null ? <p>Checking the video and audio tracks…</p> : advice === "unavailable" ? <p>Could not estimate the track sizes for this file.</p> : <>
                {(advice.video_bytes !== null || advice.audio_bytes !== null) && <p>Estimated track sizes · Video {advice.video_bytes === null ? "unknown" : formatBytes(advice.video_bytes)} · Audio {advice.audio_bytes === null ? "unknown" : formatBytes(advice.audio_bytes)}</p>}
                {advice.recommended === "padding" && <>
                  <strong>Try Optimize MP4 first</strong>
                  <p>About {Math.round((advice.removable_video_fraction ?? 0) * 100)}% of the sampled video bytes were removable padding. The full file may differ.</p>
                  {tool === "target" || mode !== "padding" ? <button type="button" className="secondary" disabled={Boolean(activity)} onClick={() => { setTool("compress"); setMode("padding"); setResult(null); }}>Use Optimize MP4</button> : null}
                </>}
                {advice.recommended === "lossless" && <>
                  <strong>Try Maximum Lossless first</strong>
                  <p>This source codec can be a good fit for lossless compression. ByteCraft checks the result before saving.</p>
                  {tool === "target" || mode !== "lossless" ? <button type="button" className="secondary" disabled={Boolean(activity)} onClick={() => { setTool("compress"); setMode("lossless"); setResult(null); }}>Use Maximum Lossless</button> : null}
                </>}
                {advice.recommended === "target" && <>
                  <strong>{tool === "target" ? "Choose your upload limit" : "Try Target Size if the file must be smaller"}</strong>
                  <p>This source is already compressed. Try Maximum Lossless to preserve the picture, or allow re-encoding to aim for a specific size.</p>
                  {tool === "compress" && <button type="button" className="secondary" disabled={Boolean(activity)} onClick={() => { setTool("target"); setResult(null); }}>Open Target Size</button>}
                </>}
                {advice.recommended === "inspect" && <p>The file uses tracks or settings that the compression presets cannot verify yet.</p>}
              </>}
            </div>}
            {preview && <figure className="video-preview">
              <Image src={preview.url} alt={`Video still at ${preview.time}`} width={480} height={270} unoptimized />
              <figcaption>Preview at {preview.time}</figcaption>
            </figure>}
          </> : <div className="archive-drop-well">
            <span className="archive-tool-icon"><Icon name="file" size={24} /></span>
            <strong>{tool === "merge" ? "Drop two to eight clips" : "Drop a video here"}</strong>
            <button type="button" className="secondary" disabled={!desktop || Boolean(activity)} onClick={() => choose()}><Icon name="folder" size={16} />{tool === "merge" ? "Choose clips" : "Choose video"}</button>
          </div>}
        </section>
        <form className="archive-settings" key={[tool, source?.name, source?.bytes, source?.duration].join(":")} onSubmit={submit}>
          <div className="archive-panel-heading"><h3>Settings</h3></div>
          <fieldset className="editor-fields video-fields" disabled={Boolean(activity)} onChange={() => { setResult(null); setSample(null); }}>
            {tool === "compress" && <>
              <label>Compression method<select value={mode} onChange={e => setMode(e.target.value as Mode)}>
                {padding && <option value="padding">Optimize MP4 · keep original quality</option>}
                <option value="lossless">Maximum Lossless · MKV</option>
                <option value="compress">Smaller MP4 · adjust quality</option>
              </select></label>
              {mode !== "compress" && <p className="archive-option-note">{mode === "padding" ? "Removes bitrate padding while keeping the original video and audio." : "Compares stream copy and FFV1, then verifies every frame and the original audio."}</p>}
            </>}
            {tool === "target" && <>
              <label>Target size (MB)<input name="megabytes" type="number" min="0.066" max="17179" step="0.001" required defaultValue={defaultTarget} /></label>
              <p className="archive-option-note">ByteCraft budgets space for audio and checks the actual size after encoding.</p>
            </>}
            {encode && <>
              <label>Video codec<select name="codec"><option value="h264">H.264 · wider playback support</option><option value="hevc">HEVC · smaller files on supported players</option></select></label>
              {tool === "compress" && <>
                <label>Optimize for<select value={rate} onChange={e => setRate(e.target.value)}><option value="quality">Visual quality</option><option value="bitrate">Video bitrate</option></select></label>
                {rate === "quality" ? <label>Quality<select name="crf" defaultValue="23"><option value="18">High detail</option><option value="23">Balanced</option><option value="28">Smaller file</option><option value="33">Smallest preset</option></select></label>
                  : <label>Video bitrate (kb/s)<input name="video-kbps" type="number" min="64" max="200000" defaultValue="1800" required /></label>}
              </>}
              <label>Audio<select value={audioMode} onChange={e => setAudioMode(e.target.value)}>
                <option value="aac">Encode as AAC</option>
                <option value="copy" disabled={Boolean(source?.audio.some(codec => codec !== "aac"))}>Keep original AAC</option>
                <option value="remove">Remove audio</option>
              </select></label>
              {audioMode === "aac" && <label>Audio bitrate per track (kb/s)<input name="audio-kbps" type="number" min="32" max="320" defaultValue="96" required /></label>}
              <details className="archive-password"><summary>Resolution and frame rate</summary>
                <label>Video height<select name="height"><option value="">Keep original</option>{[360,480,720,1080,1440,2160].filter(height => !source || height < source.height).map(height => <option key={height} value={height}>{height}p</option>)}</select></label>
                <label>Frame rate<select name="fps"><option value="">Keep original</option>{[15,24,25,30,60].map(fps => <option key={fps} value={fps}>{fps} fps</option>)}</select></label>
              </details>
              <label>Comparison start (seconds or time)<input name="sample-start" defaultValue={Math.max(0, Math.floor((duration - 5) / 2))} /></label>
              <button type="button" className="secondary" disabled={!source} onClick={event => showComparison(event.currentTarget.form)}>Compare a sample</button>
            </>}
            {tool === "convert" && <>
              <label>Output format<select name="container"><option value="mp4">MP4</option><option value="mkv">MKV</option><option value="mov">MOV</option><option value="webm">WebM</option><option value="avi">AVI</option></select></label>
              <label>Conversion method<select name="conversion"><option value="copy">Keep original tracks</option><option value="encode">Re-encode for this format</option></select></label>
              <p className="archive-option-note">Keeping the original tracks requires a compatible container. MKV supports more track combinations.</p>
            </>}
            {tool === "frames" && <label>Export<select value={frameMode} onChange={e => setFrameMode(e.target.value)}><option value="single">One still frame</option><option value="sequence">Frames at intervals</option></select></label>}
            {(rangeNeeded || tool === "frames") && <>
              <label>{rangeNeeded ? "Start time" : "Frame timestamp"}<input name="start" defaultValue="0" onChange={() => setPreview(null)} required /></label>
              {rangeNeeded && <label>End time<input name="end" defaultValue={endTime ? String(endTime) : ""} required /></label>}
              <p className="archive-option-note">Enter seconds or a time like 1:24.5.</p>
              <button type="button" className="secondary" disabled={!source} onClick={event => showPreview(event.currentTarget.form)}>Preview frame</button>
            </>}
            {tool === "trim" && <VideoTimeline duration={duration} disabled={Boolean(activity)} onPreview={showPreview}
              onEdit={() => { setPreview(null); setResult(null); }} />}
            {tool === "merge" && <>
              <label>Merge method<select name="merge"><option value="normalize">Match clips and re-encode</option><option value="copy">Fast merge · matching tracks only</option></select></label>
              <p className="archive-option-note">Match clips makes a 720p, 30 fps MP4 and pads different aspect ratios.</p>
            </>}
            {tool === "audio" && <>
              {source?.audio.length === 0 && <p className="archive-option-note">This video has no audio track.</p>}
              <label>Audio track<select value={audioTrack} onChange={e => setAudioTrack(Number(e.target.value))}>
                {source?.audio.map((codec, i) => <option key={i} value={i}>Track {i + 1} · {codec.toUpperCase()}</option>)}
              </select></label>
              <label>Audio format<select value={audioFormat} onChange={e => setAudioFormat(e.target.value)}>
                <option value="m4a">M4A</option><option value="mp3">MP3</option><option value="wav">WAV</option><option value="flac">FLAC</option><option value="opus">Opus</option>
              </select></label>
              {["m4a", "mp3", "opus"].includes(audioFormat) && <label>Audio bitrate (kb/s)<input name="extract-kbps" type="number" min="32" max="320" defaultValue="160" required /></label>}
              {audioFormat === "m4a" && source?.audio[audioTrack] === "aac" && <label className="check-option"><input key={audioTrack} name="audio-copy" type="checkbox" defaultChecked /><span>Keep the original AAC track</span></label>}
            </>}
            {tool === "gif" && <>
              <label>Width (pixels)<input name="gif-width" type="number" min="64" max="960" defaultValue="480" required /></label>
              <label>Frame rate (fps)<input name="gif-fps" type="number" min="2" max="24" defaultValue="12" required /></label>
            </>}
            {tool === "frames" && <>
              {frameMode === "sequence" && <label>Seconds between frames<input name="interval" type="number" min="0.1" step="0.1" defaultValue="1" required /></label>}
              <label>Thumbnail width (optional)<input name="thumbnail" type="number" min="64" max={Math.min(1920, source?.width ?? 1920)} placeholder="Full size" /></label>
            </>}
          </fieldset>
          <div className="archive-submit">
            <button type="submit" className="primary" disabled={!desktop || !ready || Boolean(activity)}>{action}<Icon name="arrow" size={16} /></button>
            {stage && <button type="button" className="secondary" disabled={cancelling} onClick={async () => {
              try { setCancelling(await invoke<boolean>("cancel_video_job")); }
              catch (cause) { setError(String(cause)); }
            }}>Cancel job</button>}
          </div>
        </form>
      </div>
      <div className="archive-feedback" role="status">{cancelling ? "Cancelling…" : stage || activity}</div>
      {stage && progress && !cancelling && <div className="video-job-progress">
        <progress value={progress.percent} max={100} aria-label="Current step progress" />
        <div><span>{progress.percent}% · {displayTime(progress.processed_seconds)} of {displayTime(progress.duration_seconds)}</span>
          {progress.eta_seconds !== null && <span>About {displayTime(progress.eta_seconds)} left in this step</span>}</div>
      </div>}
      {error && <p className="error-box" role="alert">{error}</p>}
    </section>
    {sample && encode && <ComparisonPlayer key={sample.id} sample={sample} />}
    {result && <section className="result-panel archive-result" aria-label="Video result" ref={resultPanel} tabIndex={-1}>
      <div className="result-heading"><span className="result-check"><Icon name="check" size={17} /></span>
        <h2>{result.kind === "saved" ? "Output saved" : result.target_bytes && result.input_bytes <= result.target_bytes ? "Original already meets the target" : "No smaller copy found"}</h2>
      </div>
      {result.kind === "saved" && <>
        <div className="result-destination">
          <span>{(tool === "compress" || tool === "target") ? `${formatBytes(result.input_bytes)} → ${formatBytes(result.output_bytes)} · ${((1 - result.output_bytes / result.input_bytes) * 100).toFixed(1)}% smaller` : formatBytes(result.output_bytes)}</span>
          <p>{result.path}</p>
        </div>
        <p>{result.method}{result.target_bytes ? ` · Target ${formatBytes(result.target_bytes)} ${result.output_bytes <= result.target_bytes ? "met" : "exceeded"}` : ""}</p>
        <button type="button" className="secondary" onClick={() => {
          void run("Opening folder…", () => invoke<void>("open_pdf_output", { containingFolder: true }));
        }}><Icon name="folder" size={16} />Show in folder</button>
      </>}
    </section>}
  </div>;
}
