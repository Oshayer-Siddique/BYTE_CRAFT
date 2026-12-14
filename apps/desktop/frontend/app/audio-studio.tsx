"use client";

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useEffectEvent, useRef, useState } from "react";
import { formatBytes } from "./pdf-result";
import AudioTimeline from "./audio-timeline";
import AudioCompare, { pcmWave } from "./audio-compare";
import { Icon } from "./studio-icon";

const tools = {
  convert: ["Convert", "Change audio format"],
  compress: ["Compress", "Make a smaller copy"],
  lossless: ["Maximum Lossless", "Verify every audio sample"],
  trim: ["Trim", "Keep the part you need"],
  polish: ["Fades & silence", "Clean up the ends"],
  merge: ["Merge", "Join clips in order"],
  normalize: ["Normalize", "Set a consistent loudness"],
  speed: ["Change speed", "Keep the original pitch"],
  metadata: ["Edit tags", "Update details and cover art"],
} as const;

type Tool = keyof typeof tools;
type Format = "mp3" | "wav" | "flac" | "aac" | "m4a" | "ogg" | "opus" | "aiff";
const formats: Format[] = ["mp3", "wav", "flac", "aac", "m4a", "ogg", "opus", "aiff"];
const compressed: Format[] = ["mp3", "aac", "m4a", "ogg", "opus"];
const tagFields = { title: "Title", artist: "Artist", album: "Album", track: "Track", date: "Year or date", genre: "Genre" };
type Tags = Record<keyof typeof tagFields, string>;
type Source = { name: string; bytes: number; seconds: number; codec: string; sample_rate: number; channels: number; tags: Tags; cover: boolean; tag_format: Format | null; copy_trim: boolean; lossless_eligible: boolean };
type AudioResult = { kind: "saved"; path: string; input_bytes: number; output_bytes: number } | { kind: "no_savings"; input_bytes: number };
type Progress = { percent: number; eta_seconds: number | null };
type Clip = { url: string; peaks: number[]; start: number; length: number; index: number };

function clock(seconds: number) {
  const whole = Math.max(0, Math.floor(seconds));
  const mins = Math.floor(whole / 60);
  return `${mins}:${String(whole % 60).padStart(2, "0")}`;
}

function previewClip(bytes: ArrayBuffer, start: number, index: number): Clip {
  const samples = new DataView(bytes);
  const count = Math.floor(bytes.byteLength / 2);
  const peaks = Array.from({ length: 72 }, (_, bar) => {
    let peak = 0;
    for (let i = Math.floor(count * bar / 72); i < Math.floor(count * (bar + 1) / 72); i++) {
      peak = Math.max(peak, Math.abs(samples.getInt16(i * 2, true)) / 32768);
    }
    return peak;
  });
  return { url: URL.createObjectURL(pcmWave(bytes, 24000, 1)), peaks, start, length: count / 24000, index };
}

export default function AudioStudio({ desktop, onBusy }: { desktop: boolean; onBusy: (busy: boolean) => void }) {
  const [tool, setTool] = useState<Tool>("convert");
  const [sourceVersion, setSourceVersion] = useState(0);
  const [files, setFiles] = useState<Source[]>([]);
  const [order, setOrder] = useState<number[]>([]);
  const [step, setStep] = useState<"idle" | "opening" | "preview" | "export">("idle");
  const [stage, setStage] = useState("");
  const [progress, setProgress] = useState<Progress | null>(null);
  const [stopping, setStopping] = useState(false);
  const [error, setError] = useState("");
  const [previewError, setPreviewError] = useState("");
  const [result, setResult] = useState<AudioResult | null>(null);
  const [overview, setOverview] = useState<Uint8Array | null>(null);
  const [overviewStatus, setOverviewStatus] = useState("");
  const [loopTrim, setLoopTrim] = useState(false);
  const autoplay = useRef(false);
  const [clip, setClip] = useState<Clip | null>(null);
  const [playhead, setPlayhead] = useState(0);
  const [listenAt, setListenAt] = useState("0");
  const [start, setStart] = useState("0");
  const [end, setEnd] = useState("0");
  const [copy, setCopy] = useState(false);
  const [format, setFormat] = useState<Format>("mp3");
  const [effort, setEffort] = useState<"fast" | "maximum">("fast");
  const [kbps, setKbps] = useState(128);
  const [rate, setRate] = useState("");
  const [channels, setChannels] = useState("");
  const [fadeIn, setFadeIn] = useState("0");
  const [fadeOut, setFadeOut] = useState("0");
  const [silenceThreshold, setSilenceThreshold] = useState(-45);
  const [silenceRange, setSilenceRange] = useState<[number, number] | null>(null);
  const [lufs, setLufs] = useState(-16);
  const [speed, setSpeed] = useState(1);
  const [tags, setTags] = useState<Tags | null>(null);
  const [cover, setCover] = useState("");
  const [removeCover, setRemoveCover] = useState(false);
  const [dragging, setDragging] = useState(false);
  const lock = useRef(false);
  const audio = useRef<HTMLAudioElement>(null);
  const resultPanel = useRef<HTMLDivElement>(null);
  const source = files[0];
  const idle = step === "idle";
  const rangeTool = tool === "trim" || tool === "polish";
  const playingAt = (clip?.start ?? 0) + playhead;
  const trimValid = Boolean(source && start !== "" && end !== "" && Number(start) >= 0
    && Number(end) - Number(start) >= 0.02 && Number(end) <= source.seconds + 0.000001);

  useEffect(() => {
    if (!sourceVersion) return;
    let active = true;
    void invoke<ArrayBuffer>("inspect_audio_waveform").then(bytes => {
      if (active) { setOverview(new Uint8Array(bytes)); setOverviewStatus(""); }
    }, () => { if (active) setOverviewStatus("Full waveform unavailable. Clip playback still works."); });
    return () => { active = false; };
  }, [sourceVersion]);

  useEffect(() => () => { if (clip) URL.revokeObjectURL(clip.url); }, [clip]);
  useEffect(() => { if (result) resultPanel.current?.focus(); }, [result]);

  function startWork(action: typeof step) {
    if (lock.current) return false;
    lock.current = true;
    audio.current?.pause();
    setStep(action);
    onBusy(true);
    return true;
  }

  function finishWork() {
    lock.current = false;
    setStep("idle");
    onBusy(false);
  }

  async function loadPreview(position: number, index = 0) {
    setPreviewError("");
    try {
      const bytes = await invoke<ArrayBuffer>("preview_audio_clip", { index, start: position });
      setClip(previewClip(bytes, position, index));
      setPlayhead(0);
    } catch (cause) { setPreviewError(String(cause)); }
  }

  async function chooseFiles(dropped = false) {
    if (!startWork("opening")) return;
    setError("");
    try {
      const selection = await invoke<Source[] | null>("select_audio_files", { dropped, multiple: tool === "merge" || dropped });
      if (!selection?.length) return;
      setFiles(selection);
      setOverview(null);
      setOverviewStatus("Building full waveform…");
      setLoopTrim(false);
      setSourceVersion(version => version + 1);
      setOrder(selection.map((_, index) => index));
      if (selection.length > 1) setTool("merge");
      setStart("0");
      setSilenceRange(null);
      setEnd(String(selection[0].seconds));
      setCopy(false);
      setTags(selection[0].tags);
      setCover("");
      setRemoveCover(false);
      setResult(null);
      setClip(null);
      setListenAt("0");
      setStep("preview");
      await loadPreview(0);
    } catch (cause) { setError(String(cause)); }
    finally { finishWork(); }
  }

  const onDrag = useEffectEvent((phase: string) => {
    if (document.querySelector(".workflow-dialog[open]")) return;
    setDragging(phase === "enter" && !lock.current);
    if (phase === "drop") void chooseFiles(true);
  });

  useEffect(() => {
    if (!desktop) return;
    const subscriptions = [
      listen<string>("studio-file-drag", ({ payload }) => onDrag(payload)),
      listen<string>("audio-job-stage", ({ payload }) => { setStage(payload); setProgress(null); }),
      listen<Progress>("audio-job-progress", ({ payload }) => setProgress(payload)),
    ].map(subscription => subscription.catch(() => undefined));
    return () => { for (const subscription of subscriptions) void subscription.then(stop => stop?.()); };
  }, [desktop]);

  async function audition(position: number, index = 0, play = false) {
    if (!startWork("preview")) return;
    autoplay.current = play;
    setListenAt(String(position));
    try { await loadPreview(position, index); }
    finally { finishWork(); }
  }

  function changeTrim(edge: "start" | "end", value: number) {
    if (edge === "start") setStart(String(Math.max(0, Math.min(value, Number(end) - 0.02))));
    else setEnd(String(Math.max(Number(start) + 0.02, value)));
  }

  function advance() {
    if (!clip || clip.index !== 0 || tool === "merge" || !source || lock.current) return;
    const next = clip.start + clip.length;
    if (rangeTool && loopTrim && trimValid) {
      void audition(next >= Number(end) - 0.02 ? Number(start) : next, 0, true);
    } else if (next < source.seconds - 0.02) void audition(next, 0, true);
  }

  function chooseTool(next: Tool) {
    setTool(next);
    if (next !== "merge" && clip?.index) {
      setClip(null);
      setPlayhead(0);
      setListenAt("0");
    }
    setError("");
    setResult(null);
    if (next === "compress" && !compressed.includes(format)) setFormat("mp3");
  }

  async function pickCover() {
    if (!startWork("opening")) return;
    setError("");
    try {
      const file = await invoke<string | null>("select_audio_cover");
      if (file) { setCover(file); setRemoveCover(false); }
    } catch (cause) { setError(String(cause)); }
    finally { finishWork(); }
  }

  async function run() {
    if (!source || !startWork("export")) return;
    const action = (() => {
      switch (tool) {
        case "lossless": return { tool, effort };
        case "convert": return { tool, format };
        case "compress": return { tool, format, kbps, rate: format === "opus" ? 48000 : rate ? Number(rate) : null, channels: channels ? Number(channels) : null };
        case "polish": return { tool, start: Number(start), end: Number(end), fade_in: Number(fadeIn), fade_out: Number(fadeOut) };
        case "trim": return { tool, start: Number(start), end: Number(end), copy };
        case "merge": return { tool, format, order };
        case "normalize": return { tool, lufs };
        case "speed": return { tool, speed };
        case "metadata": return { tool, tags, remove_cover: removeCover };
      }
    })();
    setError("");
    setProgress(null);
    setStage("Choose where to save the audio");
    setResult(null);
    try { setResult(await invoke<AudioResult | null>("run_audio_job", { action, useCover: Boolean(cover) && !removeCover })); }
    catch (cause) { setError(String(cause)); }
    finally { setStopping(false); finishWork(); }
  }

  async function detectSilence() {
    if (!startWork("preview")) return;
    setError("");
    setSilenceRange(null);
    try { setSilenceRange(await invoke<[number, number]>("detect_audio_silence", { threshold: silenceThreshold })); }
    catch (cause) { setError(String(cause)); }
    finally { finishWork(); }
  }

  async function cancel() {
    try { setStopping(await invoke<boolean>("cancel_audio_job")); }
    catch (cause) { setError(String(cause)); }
  }

  function move(position: number, offset: number) {
    const reordered = [...order];
    const target = position + offset;
    if (target < 0 || target >= order.length) return;
    [reordered[position], reordered[target]] = [reordered[target], reordered[position]];
    setOrder(reordered);
    setResult(null);
  }

  const compareSettings = { format, kbps, rate: format === "opus" ? 48000 : rate ? Number(rate) : null, channels: channels ? Number(channels) : null };
  const compareStart = clip?.index === 0 ? clip.start : 0;
  const invalid = !source || (tool === "merge" && order.length < 2)
    || (tool === "lossless" && !source.lossless_eligible) || (rangeTool && !trimValid) || (tool === "polish" && (Number(fadeIn) + Number(fadeOut) > Number(end) - Number(start) + 0.000001)) || (tool === "metadata" && !source.tag_format);
  return <div className="audio-studio">
    {dragging && <div className="drop-overlay"><div><Icon name="folder" size={32} /><strong>Drop audio to open it</strong></div></div>}
    <div className="audio-tools" aria-label="Audio tools">
      {Object.entries(tools).map(([key, [label, description]]) => <button key={key} type="button"
        disabled={!idle} aria-pressed={tool === key} onClick={() => chooseTool(key as Tool)}>
        <strong>{label}</strong><small>{description}</small></button>)}
    </div>
    <div className="audio-workspace">
      <section className="audio-source" aria-label="Audio source and preview">
        <header><div><h2>{source && tool !== "merge" ? source.name : tool === "merge" ? "Audio clips" : "Source audio"}</h2>
          {source && tool !== "merge" && <p>{source.codec.toUpperCase()} · {source.sample_rate / 1000} kHz · {source.channels} {source.channels === 1 ? "channel" : "channels"} · {clock(source.seconds)} · {formatBytes(source.bytes)}</p>}
        </div>
          <button className="secondary" disabled={!desktop || !idle} onClick={() => void chooseFiles()}>
            <Icon name="folder" size={16} />{tool === "merge" ? "Choose clips" : source ? "Change audio" : "Choose audio"}
          </button>
        </header>
        {tool === "merge" && order.length > 0 && <ol className="audio-clips">
          {order.map((index, position) => <li key={index}><span><strong>{files[index].name}</strong><small>{clock(files[index].seconds)} · {files[index].codec.toUpperCase()}</small></span>
            <div className="result-actions">
              <button className="secondary" disabled={!idle} onClick={() => void audition(0, index)}>Preview</button>
              <button className="icon-button" disabled={!idle || position === 0} aria-label={`Move ${files[index].name} up`} onClick={() => move(position, -1)}><Icon name="up" size={16} /></button>
              <button className="icon-button" disabled={!idle || position + 1 === order.length} aria-label={`Move ${files[index].name} down`} onClick={() => move(position, 1)}><Icon name="down" size={16} /></button>
            </div></li>)}
        </ol>}
        {!source ? <div className="audio-empty"><Icon name="file" size={34} /><p>{tool === "merge" ? "Drop 2–8 audio files here" : "Drop an audio file here"}</p>
          <small>MP3, WAV, FLAC, AAC, M4A, Ogg, Opus, AIFF</small></div> : <>
          {overview && tool !== "merge" && <AudioTimeline key={sourceVersion} peaks={overview}
            duration={source.seconds} position={playingAt} trim={rangeTool ? [Number(start), Number(end)] : null}
            disabled={!idle} seek={position => void audition(position)} changeTrim={changeTrim} />}
          {overviewStatus && tool !== "merge" && <p className="crop-help" role="status">{overviewStatus}</p>}
          {clip && <div className="audio-preview">
            <div className="audio-waveform" aria-hidden="true">
              {clip.peaks.map((peak, index) => <i key={index} data-played={index / clip.peaks.length < playhead / clip.length}
                style={{ height: `${Math.max(4, Math.sqrt(peak) * 100)}%` }} />)}
            </div>
            <audio key={clip.url} ref={audio} controls src={clip.url} onLoadedMetadata={event => {
              if (autoplay.current) { autoplay.current = false; void event.currentTarget.play().catch(() => {}); }
            }} onEnded={advance} onTimeUpdate={event => {
              const time = event.currentTarget.currentTime;
              setPlayhead(time);
              if (rangeTool && loopTrim && trimValid && !event.currentTarget.paused && clip.start + time >= Number(end) && !lock.current) {
                void audition(Number(start), 0, true);
              }
            }}
              onError={() => setPreviewError("This desktop audio player could not play the preview.")} aria-label={`Audio preview of ${files[clip.index]?.name ?? "source"}`} />
            <small>{tool === "merge" ? `${files[clip.index]?.name} · ` : ""}Preview · {clock(clip.start)}–{clock(clip.start + clip.length)} · mono</small>
          </div>}
          {tool !== "merge" && <form className="audio-listen" onSubmit={event => { event.preventDefault(); void audition(Number(listenAt)); }}>
            <label>Preview from (s)<input type="number" required min="0" max={source.seconds} step="any" value={listenAt}
              disabled={!idle} onChange={event => setListenAt(event.target.value)} /></label>
            <button className="secondary" disabled={!idle || listenAt === "" || Number(listenAt) >= source.seconds}>Load preview</button>
            {clip && <button type="button" className="secondary" disabled={!idle || clip.start + clip.length >= source.seconds - 0.02}
              onClick={() => void audition(clip.start + clip.length)}>Next 12 seconds</button>}
          </form>}
          {step === "preview" && <p className="crop-help" role="status">Loading audio preview…</p>}
          {previewError && <p className="crop-help" role="status">{previewError}</p>}
        </>}
      </section>
      <form className="audio-settings" onSubmit={event => { event.preventDefault(); void run(); }}>
        <h2>{tools[tool][0]}</h2>
        <fieldset className="editor-fields" disabled={!idle || !source}>
          {["convert", "compress", "merge"].includes(tool) && <label>Output format<select value={format} onChange={event => {
            const next = event.target.value as Format;
            setFormat(next);
            if (next === "opus" && kbps > 256) setKbps(256);
          }}>
            {(tool === "compress" ? compressed : formats).map(value => <option key={value} value={value}>{value.toUpperCase()}</option>)}
          </select></label>}
          {tool === "lossless" && <>
            <label>Compression effort<select value={effort} onChange={(event) => setEffort(event.target.value === "maximum" ? "maximum" : "fast")}>
              <option value="fast">Fast lossless</option><option value="maximum">Maximum compression</option>
            </select></label>
            <p className="crop-help">{!source?.lossless_eligible
              ? "Choose compatible integer PCM (WAV or AIFF), FLAC, or ALAC audio."
              : effort === "maximum" ? "Compare three FLAC levels for the smallest verified copy." : "Encode once and verify every decoded sample."}</p>
          </>}
          {tool === "compress" && <>
            <label>Bitrate<select value={kbps} onChange={event => setKbps(Number(event.target.value))}>
              {[48, 64, 96, 128, 160, 192, 256, 320].map(value => <option key={value} value={value} disabled={format === "opus" && value > 256}>{value} kb/s{value === 64 ? " · voice" : value === 128 ? " · everyday" : ""}</option>)}
            </select></label>
            <label>Sample rate<select value={format === "opus" ? "48000" : rate} disabled={format === "opus"} onChange={event => setRate(event.target.value)}>
              <option value="">Keep source rate</option><option value="24000">24 kHz</option><option value="44100">44.1 kHz</option><option value="48000">48 kHz</option>
            </select></label>
            <label>Channels<select value={channels} onChange={event => setChannels(event.target.value)}>
              <option value="">Keep source channels</option><option value="1">Mono</option><option value="2">Stereo</option>
            </select></label>
            <p className="crop-help">Lower bitrates save space and can reduce detail. ByteCraft keeps the original if the result is larger.</p>
          </>}
          {rangeTool && source && <>
            <div className="audio-fields-pair">
              <label>Start (s)<input type="number" required min="0" max={source.seconds} step="any" value={start} onChange={event => setStart(event.target.value)} /></label>
              <label>End (s)<input type="number" required min="0" max={source.seconds} step="any" value={end} onChange={event => setEnd(event.target.value)} /></label>
            </div>
            {clip && <div className="result-actions">
              <button type="button" className="secondary" onClick={() => setStart(String(Math.min(playingAt, source.seconds)))}>Set start here</button>
              <button type="button" className="secondary" onClick={() => setEnd(String(Math.min(playingAt, source.seconds)))}>Set end here</button>
            </div>}
            <label className="check-option"><input type="checkbox" checked={loopTrim} disabled={!trimValid}
              onChange={event => setLoopTrim(event.target.checked)} />Loop selected range</label>
            <button type="button" className="secondary" disabled={!trimValid} onClick={() => void audition(Number(start), 0, true)}>Play from trim start</button>
            {tool === "trim" && source.copy_trim && <label className="check-option"><input type="checkbox" checked={copy} onChange={event => setCopy(event.target.checked)} />Fast MP3 packet copy</label>}
            <p className="crop-help">{tool === "trim" && copy ? "MP3 cuts align to packet boundaries." : "Saves the selected range as WAV."}{trimValid ? ` Selected: ${(Number(end) - Number(start)).toFixed(2)} s.` : " Select at least 0.02 seconds."}</p>
          </>}
          {tool === "polish" && source && <>
            <div className="audio-fields-pair">
              <label>Fade in (s)<input required type="number" min="0" max={source.seconds} step="any" value={fadeIn} onChange={event => setFadeIn(event.target.value)} /></label>
              <label>Fade out (s)<input required type="number" min="0" max={source.seconds} step="any" value={fadeOut} onChange={event => setFadeOut(event.target.value)} /></label>
            </div>
            <label>Silence threshold<select value={silenceThreshold} onChange={event => { setSilenceRange(null); setSilenceThreshold(Number(event.target.value)); }}>
              <option value={-55}>−55 dB · very quiet</option><option value={-45}>−45 dB · default</option><option value={-35}>−35 dB · noisy room</option>
            </select></label>
            <button type="button" className="secondary" onClick={() => void detectSilence()}>Detect silence at the ends</button>
            {silenceRange && <div className="audio-comparison">
              <p className="crop-help">Keep {silenceRange[0].toFixed(2)}–{silenceRange[1].toFixed(2)} s. Pauses inside the recording are kept.</p>
              <div className="result-actions">
                <button type="button" className="secondary" onClick={() => void audition(silenceRange[0], 0, true)}>Listen from this start</button>
                <button type="button" className="secondary" onClick={() => { setStart(String(silenceRange[0])); setEnd(String(silenceRange[1])); }}>Use this range</button>
              </div>
            </div>}
          </>}
          {tool === "merge" && <p className="crop-help">Choose 2–8 clips and use the arrows to arrange them. Export uses 48 kHz stereo to combine clips with different settings.</p>}
          {tool === "normalize" && <><label>Loudness target<select value={lufs} onChange={event => setLufs(Number(event.target.value))}>
            <option value={-23}>−23 LUFS · broadcast</option><option value={-18}>−18 LUFS · quieter</option><option value={-16}>−16 LUFS · spoken audio</option><option value={-14}>−14 LUFS · louder</option>
          </select></label><p className="crop-help">Uses integrated loudness with a −1.5 dB true peak limit. Saves WAV.</p></>}
          {tool === "speed" && <><label>Speed · {speed.toFixed(2)}×<input type="range" min=".5" max="2" step=".05" value={speed} onChange={event => setSpeed(Number(event.target.value))} /></label>
            <div className="result-actions">{[0.75, 1, 1.25, 1.5, 2].map(value => <button className="secondary" type="button" key={value} aria-pressed={speed === value} onClick={() => setSpeed(value)}>{value}×</button>)}</div>
            <p className="crop-help">Preserves pitch and saves WAV.{source ? ` Estimated duration: ${clock(source.seconds / speed)}.` : ""}</p></>}
          {tool === "metadata" && <>
            {source?.tag_format && tags ? <>
              <div className="audio-fields-pair">{Object.entries(tagFields).map(([key, label]) => <label key={key}>{label}
                <input maxLength={512} value={tags[key as keyof Tags]} onChange={event => setTags({ ...tags, [key]: event.target.value })} />
              </label>)}</div>
              <p className="crop-help">Clear a field to remove that tag. The audio stream is copied.</p>
              <div className="result-actions"><button type="button" className="secondary" onClick={() => void pickCover()}>Choose cover art</button>
                {cover && <button type="button" className="secondary" onClick={() => setCover("")}>Discard replacement</button>}</div>
              {cover ? <p className="crop-help">{cover}</p> : source.cover && <label className="check-option"><input type="checkbox" checked={removeCover} onChange={event => setRemoveCover(event.target.checked)} />Remove embedded cover art</label>}
            </> : <p className="crop-help">Choose an MP3, M4A, or FLAC file to edit tags and cover art.</p>}
          </>}
        </fieldset>
        {tool === "compress" && source && <AudioCompare key={JSON.stringify([sourceVersion, compareStart, compareSettings])}
          settings={compareSettings} start={compareStart} duration={source.seconds} disabled={!idle}
          begin={() => startWork("preview")} finish={finishWork} />}
        <button type="submit" className="primary" disabled={!idle || invalid}>{(tool === "compress" || tool === "lossless") ? "Save smaller copy" : tool === "metadata" ? "Save tagged copy" : "Export audio"}<Icon name="arrow" size={16} /></button>
      </form>
    </div>
    {step === "export" && <div className="audio-status" role="status">
      <span>{stopping ? "Cancelling…" : stage}{progress?.eta_seconds != null ? ` · about ${Math.ceil(progress.eta_seconds)} s left` : ""}</span>
      {progress && <progress className="batch-progress" value={progress.percent} max={100} aria-label="Audio export progress" />}
      <button className="secondary" disabled={stopping || !stage || stage.startsWith("Choose")} onClick={() => void cancel()}>Cancel export</button>
    </div>}
    {error && <p className="error-box" role="alert">{error}</p>}
    {result && <div ref={resultPanel} tabIndex={-1} className="result-panel" aria-label="Audio result">
      <h2>{result.kind === "saved" ? "Audio saved" : "Original retained"}</h2>
      {result.kind === "saved" ? <>
        <p>{formatBytes(result.input_bytes)} input · {formatBytes(result.output_bytes)} output</p>
        <p className="audio-path">{result.path}</p>
        <div className="result-actions"><button className="secondary" disabled={!idle} onClick={() => void invoke("open_pdf_output", { containingFolder: false }).catch(cause => setError(String(cause)))}>Open audio</button>
          <button className="secondary" disabled={!idle} onClick={() => void invoke("open_pdf_output", { containingFolder: true }).catch(cause => setError(String(cause)))}>Open output folder</button></div>
      </> : <p>The encoded audio did not save space. Your original is {formatBytes(result.input_bytes)}.</p>}
    </div>}
  </div>;
}
