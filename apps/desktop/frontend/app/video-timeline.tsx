"use client";

import { invoke } from "@tauri-apps/api/core";
import { type FormEvent, useEffect, useRef, useState } from "react";
import { attachVideo, displayTime, unpackMedia, videoSeconds, type RawMedia } from "./video-media";

type Segment = { info: { start: number; seconds: number; duration: number }; clips: Blob[] };
type Keyframes = { previous: number | null; next: number | null };

function inputTime(text: string, fallback: number) {
  try { return videoSeconds(text.trim()); } catch { return fallback; }
}

const formatTime = (time: number) => String(Number(time.toFixed(6)));

export function VideoTimeline({ duration, disabled, onPreview, onEdit }: {
  duration: number;
  disabled: boolean;
  onPreview: (form: HTMLFormElement | null) => void;
  onEdit: () => void;
}) {
  const [start, setStart] = useState("0");
  const [end, setEnd] = useState(duration > 0 ? formatTime(duration) : "");
  const [fast, setFast] = useState(false);
  const [keyframes, setKeyframes] = useState<Keyframes | "error" | null>(null);
  const [playhead, setPlayhead] = useState(0);
  const [segment, setSegment] = useState<Segment | null>(null);
  const [playing, setPlaying] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const request = useRef(0);
  const moving = useRef(false);
  const preview = useRef<HTMLVideoElement>(null);

  const left = Math.min(duration, Math.max(0, inputTime(start, 0)));
  const right = Math.min(duration, Math.max(0, inputTime(end, duration)));
  const valid = duration > 0 && left < right;
  const startPct = duration ? left * 100 / duration : 0;
  const endPct = duration ? right * 100 / duration : 100;
  const keyframeTime = inputTime(start, -1);
  const snap = keyframes !== "error" && keyframes ? keyframes.previous ?? keyframes.next : null;
  const onKeyframe = snap !== null && Math.abs(snap - left) < 0.0005;

  useEffect(() => () => { request.current++; }, []);

  useEffect(() => {
    if (!segment || !preview.current) return;
    const video = preview.current;
    const detach = attachVideo(video, segment.clips[0]);
    void video.play().catch(() => {});
    return detach;
  }, [segment]);

  useEffect(() => {
    if (!fast || !duration || keyframeTime < 0 || keyframeTime >= duration) return;
    let live = true;
    const timer = window.setTimeout(() => {
      void invoke<Keyframes>("video_trim_keyframes", { time: keyframeTime }).then(
        value => { if (live) setKeyframes(value); },
        () => { if (live) setKeyframes("error"); },
      );
    }, 300);
    return () => { live = false; window.clearTimeout(timer); };
  }, [duration, fast, keyframeTime]);

  function setBoundary(which: "start" | "end", value: string) {
    if (which === "start") { setStart(value); setKeyframes(null); }
    else setEnd(value);
    onEdit();
  }

  function onFast(event: FormEvent<HTMLSelectElement>) {
    setFast(event.currentTarget.value === "copy");
    setKeyframes(null);
    onEdit();
  }

  async function loadSegment(time: number) {
    if (disabled || !(time >= 0 && time < duration)) return;
    const version = ++request.current;
    preview.current?.pause();
    setLoading(true);
    setError("");
    setPlayhead(time);
    moving.current = false;
    try {
      const next = await invoke<RawMedia>("preview_video_segment", { time });
      if (version === request.current) setSegment(unpackMedia<Segment["info"]>(next, 1));
    } catch (cause) {
      if (version === request.current) setError(String(cause));
    } finally {
      if (version === request.current) setLoading(false);
    }
  }

  function toggle() {
    const video = preview.current;
    if (video && !video.paused) { video.pause(); return; }
    if (!segment || playhead < segment.info.start || playhead >= segment.info.start + segment.info.seconds - 0.05) {
      void loadSegment(playhead >= duration - 0.03 ? left : playhead);
    } else if (video) {
      video.currentTime = Math.max(0, playhead - segment.info.start);
      void video.play().catch(() => setError("This desktop webview could not play the video preview."));
    }
  }

  function movePlayhead(time: number) {
    moving.current = true;
    setPlayhead(time);
    const video = preview.current;
    if (video && segment && time >= segment.info.start && time < segment.info.start + segment.info.seconds) {
      video.currentTime = time - segment.info.start;
    } else {
      video?.pause();
    }
  }

  function finishSeek(time: number) {
    moving.current = false;
    if (time < duration && (!segment || time < segment.info.start || time >= segment.info.start + segment.info.seconds)) {
      void loadSegment(time);
    }
  }

  return <div className="video-timeline">
    {duration > 0 && <>
      <div className="video-timeline-screen">
        {segment ? <video ref={preview} controls muted playsInline preload="auto" aria-label="Trim video preview"
          onPlay={() => setPlaying(true)} onPause={() => setPlaying(false)}
          onError={() => setError("The video preview could not be played.")}
          onTimeUpdate={() => {
            if (!moving.current && !loading) setPlayhead(Math.min(duration, segment.info.start + (preview.current?.currentTime ?? 0)));
          }}
          onEnded={() => {
            const time = segment.info.start + segment.info.seconds;
            if (time < duration - 0.08 && !disabled) void loadSegment(time);
          }} /> : <button type="button" className="secondary" disabled={loading} onClick={() => void loadSegment(playhead)}>Play video preview</button>}
      </div>
      <div className="video-play-controls">
        <button type="button" className="secondary" disabled={loading} onClick={toggle}>{playing ? "Pause" : "Play"}</button>
        <input type="range" aria-label="Video playhead" min="0" max={duration} step="0.001" value={Math.min(playhead, duration)}
          onChange={event => movePlayhead(Number(event.target.value))}
          onPointerUp={event => finishSeek(Number(event.currentTarget.value))}
          onKeyUp={event => { if (moving.current) finishSeek(Number(event.currentTarget.value)); }} />
        <small>{displayTime(playhead)} / {displayTime(duration)}</small>
      </div>
      {loading && <p className="archive-option-note" role="status">Loading playback…</p>}
      <div className="video-trim-handles" aria-label="Trim range">
        <div className="video-trim-track"><i style={{ left: `${startPct}%`, width: `${Math.max(0, endPct - startPct)}%` }} /></div>
        <input className="start-handle" type="range" aria-label="Trim start handle" min="0" max={duration} step="0.001" value={left}
          onChange={event => setBoundary("start", formatTime(Math.max(0, Math.min(right - 0.001, Number(event.target.value)))))} />
        <input className="end-handle" type="range" aria-label="Trim end handle" min="0" max={duration} step="0.001" value={right}
          onChange={event => setBoundary("end", formatTime(Math.min(duration, Math.max(left + 0.001, Number(event.target.value)))))} />
      </div>
      <p className="archive-option-note">{valid ? `Selected length: ${(right - left).toFixed(2)}s` : "Choose an end after the start."}</p>
    </>}
    <div className="video-timeline-fields">
      <label>Start time<input name="start" value={start} required onChange={event => setBoundary("start", event.target.value)} /></label>
      <label>End time<input name="end" value={end} required onChange={event => setBoundary("end", event.target.value)} /></label>
    </div>
    <p className="archive-option-note">Enter seconds or a time like 1:24.5.</p>
    <button type="button" className="secondary" disabled={duration <= 0} onClick={event => onPreview(event.currentTarget.form)}>Preview start frame</button>
    <label>Trim method<select name="trim" value={fast ? "copy" : "accurate"} onChange={onFast}>
      <option value="accurate">Accurate · re-encode the selected range</option><option value="copy">Fast · start on a keyframe</option>
    </select></label>
    {fast && <div className="video-keyframe" role="status">
      {keyframes === "error" ? "Could not read keyframes for this start."
        : keyframes === null ? "Finding a nearby keyframe…"
        : onKeyframe ? `Fast trim can start at ${formatTime(left)}s.`
        : snap === null ? "No keyframe found nearby. Use Accurate trim or move the start."
        : <>
          <p>Fast trim can start at {formatTime(snap)}s.</p>
          <button type="button" className="secondary" onClick={() => setBoundary("start", formatTime(snap))}>Snap start to keyframe</button>
        </>}
    </div>}
    {error && <p className="error-box" role="alert">{error}</p>}
  </div>;
}
