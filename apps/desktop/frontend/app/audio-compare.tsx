"use client";

import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { formatBytes } from "./pdf-result";

export function pcmWave(bytes: ArrayBuffer, rate: number, channels: number) {
  const header = new ArrayBuffer(44);
  const view = new DataView(header);
  const text = (offset: number, value: string) => Array.from(value).forEach((letter, index) => view.setUint8(offset + index, letter.charCodeAt(0)));
  text(0, "RIFF"); view.setUint32(4, 36 + bytes.byteLength, true); text(8, "WAVEfmt ");
  view.setUint32(16, 16, true); view.setUint16(20, 1, true); view.setUint16(22, channels, true);
  view.setUint32(24, rate, true); view.setUint32(28, rate * channels * 2, true); view.setUint16(32, channels * 2, true);
  view.setUint16(34, 16, true); text(36, "data"); view.setUint32(40, bytes.byteLength, true);
  return new Blob([header, bytes], { type: "audio/wav" });
}

export type CompareSettings = { format: string; kbps: number; rate: number | null; channels: number | null };
type Sample = { original: string; compressed: string; sampleBytes: number; estimate: number; seconds: number };

export default function AudioCompare({ settings, start, duration, disabled, begin, finish }: {
  settings: CompareSettings; start: number; duration: number; disabled: boolean;
  begin: () => boolean; finish: () => void;
}) {
  const [sample, setSample] = useState<Sample | null>(null);
  const [side, setSide] = useState<"original" | "compressed">("original");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const player = useRef<HTMLAudioElement>(null);
  const resume = useRef<{ time: number; playing: boolean } | null>(null);

  useEffect(() => () => {
    if (sample) { URL.revokeObjectURL(sample.original); URL.revokeObjectURL(sample.compressed); }
  }, [sample]);

  async function create() {
    if (!begin()) return;
    setLoading(true);
    setError("");
    player.current?.pause();
    try {
      const bytes = await invoke<ArrayBuffer>("compare_audio_clip", { settings, start });
      const header = new DataView(bytes);
      const length = header.getUint32(0, true);
      if (!length || 28 + length >= bytes.byteLength) throw new Error("The listening sample is incomplete.");
      const candidate = {
        sampleBytes: Number(header.getBigUint64(4, true)),
        estimate: Number(header.getBigUint64(12, true)),
        seconds: header.getFloat64(20, true),
        original: URL.createObjectURL(pcmWave(bytes.slice(28, 28 + length), 48000, 2)),
        compressed: URL.createObjectURL(pcmWave(bytes.slice(28 + length), 48000, 2)),
      };
      resume.current = null;
      setSide("original");
      setSample(candidate);
    } catch (cause) { setError(String(cause)); }
    finally { setLoading(false); finish(); }
  }

  function select(next: typeof side) {
    if (next === side || !player.current) return;
    resume.current = { time: player.current.currentTime, playing: !player.current.paused };
    setSide(next);
  }

  return <section className="audio-comparison" aria-label="Compression comparison">
    <div className="section-line"><h3>Listen before exporting</h3>
      <button type="button" className="secondary" disabled={disabled || duration - start < 0.1}
        onClick={() => void create()}>{loading ? "Encoding sample…" : sample ? "Regenerate sample" : "Compare sample"}</button>
    </div>
    {!sample && <p className="crop-help">Compare up to eight seconds from the current preview position.</p>}
    {sample && <>
      <div className="result-actions">
        <button type="button" className="secondary" aria-pressed={side === "original"} onClick={() => select("original")}>Original</button>
        <button type="button" className="secondary" aria-pressed={side === "compressed"} onClick={() => select("compressed")}>Compressed</button>
      </div>
      <audio controls ref={player} src={sample[side]} aria-label="Compression sample" onLoadedMetadata={event => {
        if (!resume.current) return;
        const { time, playing } = resume.current;
        resume.current = null;
        event.currentTarget.currentTime = Math.min(time, event.currentTarget.duration);
        if (playing) void event.currentTarget.play().catch(() => {});
      }} />
      <p className="crop-help">{sample.seconds.toFixed(1)} s encoded · {formatBytes(sample.sampleBytes)} sample · estimated full output {formatBytes(sample.estimate)}. Actual size can vary.</p>
    </>}
    {error && <p className="error-box" role="alert">{error}</p>}
  </section>;
}
