"use client";

import { useEffect, useRef, useState } from "react";
import { formatBytes } from "./pdf-result";

export type RawMedia = ArrayBuffer | number[];

export function unpackMedia<T>(response: RawMedia, clips: number) {
  const buffer = response instanceof ArrayBuffer ? response : Uint8Array.from(response).buffer;
  const view = new DataView(buffer);
  let offset = 0;
  function next() {
    if (offset + 4 > buffer.byteLength) throw new Error("The preview response is incomplete.");
    const length = view.getUint32(offset, true);
    offset += 4;
    if (offset + length > buffer.byteLength) throw new Error("The preview response is incomplete.");
    const data = buffer.slice(offset, offset + length);
    offset += length;
    return data;
  }
  const info = JSON.parse(new TextDecoder().decode(next())) as T;
  const data = Array.from({ length: clips }, () => next());
  if (offset !== buffer.byteLength) throw new Error("The preview response has unexpected data.");
  return { info, clips: data.map(clip => new Blob([clip], { type: "video/webm" })) };
}

export type SampleInfo = { start: number; seconds: number; sample_bytes: number; estimated_bytes: number };
export type Comparison = { id: number; info: SampleInfo; clips: Blob[] };

export function videoSeconds(text: string) {
  if (!/^\d+(?::[0-5]?\d){0,2}(?:\.\d{1,6})?$/.test(text)) throw new Error("Enter a time in seconds or in hours:minutes:seconds.");
  return text.split(":").reduce((total, part) => total * 60 + Number(part), 0);
}

export function displayTime(time: number) {
  const seconds = Math.floor(Math.max(0, time));
  const minutes = Math.floor(seconds / 60);
  return `${minutes}:${String(seconds % 60).padStart(2, "0")}`;
}

export function attachVideo(video: HTMLVideoElement, clip: Blob, comparison = false) {
  let url: string | undefined;
  let reader: FileReader | undefined;
  // WebKitGTK can misread overlapping ranges from two simultaneous Blob streams.
  // Comparison clips are small enough to hand to its media player as complete data.
  if (comparison && /Linux/.test(navigator.userAgent)) {
    reader = new FileReader();
    reader.addEventListener("load", () => { if (typeof reader?.result === "string") video.src = reader.result; }, { once: true });
    reader.addEventListener("error", () => video.dispatchEvent(new Event("error")), { once: true });
    reader.readAsDataURL(clip);
  } else {
    url = URL.createObjectURL(clip);
    video.src = url;
  }
  return () => {
    if (reader?.readyState === FileReader.LOADING) reader.abort();
    video.pause();
    video.removeAttribute("src");
    video.load();
    if (url) URL.revokeObjectURL(url);
  };
}

export function ComparisonPlayer({ sample }: { sample: Comparison }) {
  const before = useRef<HTMLVideoElement>(null);
  const after = useRef<HTMLVideoElement>(null);
  const [position, setPosition] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [beforeReady, setBeforeReady] = useState(false);
  const [afterReady, setAfterReady] = useState(false);
  const [playbackError, setPlaybackError] = useState("");

  useEffect(() => {
    if (!before.current || !after.current) return;
    const cleanBefore = attachVideo(before.current, sample.clips[0], true);
    const cleanAfter = attachVideo(after.current, sample.clips[1], true);
    return () => { cleanBefore(); cleanAfter(); };
  }, [sample]);

  function seek(time: number) {
    if (before.current) before.current.currentTime = time;
    if (after.current) after.current.currentTime = time;
    setPosition(time);
  }

  async function toggle() {
    if (!before.current || !after.current) return;
    if (!before.current.paused) {
      before.current.pause();
      after.current.pause();
      return;
    }
    if (before.current.ended || after.current.ended) seek(0);
    if (Math.abs(after.current.currentTime - before.current.currentTime) > 0.06) {
      after.current.currentTime = before.current.currentTime;
    }
    try {
      await Promise.all([before.current.play(), after.current.play()]);
      setPlaying(true);
    } catch (cause) {
      before.current.pause();
      after.current.pause();
      setPlaybackError(cause instanceof Error ? cause.message : String(cause));
    }
  }

  return <section className="video-comparison" aria-label="Compression sample">
    <div className="archive-panel-heading"><div><h3>Before and after</h3><p>{sample.info.seconds.toFixed(1)} seconds from {sample.info.start.toFixed(1)}s · picture preview</p></div></div>
    <div className="video-comparison-grid">
      <figure><video ref={before} muted playsInline preload="auto" aria-label="Original sample" onLoadedData={() => setBeforeReady(true)}
        onError={event => setPlaybackError(event.currentTarget.error?.message || "Media could not be decoded.")} onPause={() => { after.current?.pause(); setPlaying(false); }}
        onTimeUpdate={() => {
          const time = before.current?.currentTime ?? 0;
          setPosition(time);
          if (after.current && Math.abs(after.current.currentTime - time) > 0.14) after.current.currentTime = time;
        }} /><figcaption>Original</figcaption></figure>
      <figure><video ref={after} muted playsInline preload="auto" aria-label="Compressed sample" onLoadedData={() => setAfterReady(true)} onError={event => setPlaybackError(event.currentTarget.error?.message || "Media could not be decoded.")} /><figcaption>Compressed</figcaption></figure>
    </div>
    <div className="video-play-controls">
      <button type="button" className="secondary" onClick={() => void toggle()} disabled={Boolean(playbackError) || !beforeReady || !afterReady}>{playing ? "Pause comparison" : "Play comparison"}</button>
      <input type="range" aria-label="Comparison playhead" min="0" max={sample.info.seconds} step="0.02" value={Math.min(position, sample.info.seconds)}
        onChange={event => seek(Number(event.target.value))} disabled={Boolean(playbackError) || !beforeReady || !afterReady} />
    </div>
    <p className="video-estimate"><strong>Estimated full size: {formatBytes(sample.info.estimated_bytes)}</strong> · Encoded sample: {formatBytes(sample.info.sample_bytes)}. Other scenes can compress differently.</p>
    {playbackError && <p role="alert" className="error-box">Could not play the comparison. {playbackError}</p>}
  </section>;
}
