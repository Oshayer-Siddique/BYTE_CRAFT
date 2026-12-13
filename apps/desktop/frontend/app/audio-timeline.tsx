"use client";

import { useState } from "react";

const BAR_COUNT = 120;
function seconds(value: number) { return `${Math.floor(value / 60)}:${(value % 60).toFixed(1).padStart(4, "0")}`; }

export default function AudioTimeline({ peaks, duration, position, trim, disabled, seek, changeTrim }: {
  peaks: Uint8Array; duration: number; position: number; trim: [number, number] | null; disabled: boolean;
  seek: (time: number) => void; changeTrim: (edge: "start" | "end", time: number) => void;
}) {
  const [zoom, setZoom] = useState(1);
  const [center, setCenter] = useState<number | null>(null);
  const span = duration / zoom;
  const first = Math.max(0, Math.min(duration - span, (center ?? position) - span / 2));
  const last = first + span;
  const barPeaks = Array.from({ length: BAR_COUNT }, (_, index) => {
    const start = Math.floor((first + span * index / BAR_COUNT) / duration * peaks.length);
    const end = Math.ceil((first + span * (index + 1) / BAR_COUNT) / duration * peaks.length);
    let peak = 0;
    for (let sample = start; sample < end && sample < peaks.length; sample++) peak = Math.max(peak, peaks[sample]);
    return peak;
  });
  function marker(time: number) { return Math.max(0, Math.min(100, (time - first) / span * 100)); }
  const [drag, setDrag] = useState<number | null>(null);

  return <section className="audio-timeline" aria-label="Full audio timeline">
    <div className="section-line"><h3>Full timeline</h3>
      <label>Zoom <select value={zoom} onChange={event => { setCenter(position); setZoom(Number(event.target.value)); }}>
        {[1, 2, 4, 8, 16].map(level => <option key={level} value={level}>{level}×</option>)}
      </select></label>
    </div>
    <div className="audio-overview">
      {trim && <div className="audio-selection" aria-hidden="true"
        style={{ left: `${marker(trim[0])}%`, width: `${Math.max(0, marker(trim[1]) - marker(trim[0]))}%` }} />}
      <div className="audio-waveform" aria-hidden="true">{barPeaks.map((peak, index) => <i key={index}
        style={{ height: `${Math.max(4, Math.sqrt(peak / 255) * 100)}%` }} />)}</div>
      <div className="audio-cursor" aria-hidden="true" style={{ left: `${marker(drag ?? position)}%` }} />
      <input type="range" className="audio-scrubber" aria-label="Seek in audio" disabled={disabled}
        min={first} max={last} step={Math.min(0.05, span / 100)} value={Math.min(last, Math.max(first, drag ?? position))}
        onChange={event => setDrag(Number(event.target.value))}
        onPointerUp={() => { if (drag !== null) seek(Math.min(drag, duration - 0.001)); setDrag(null); }}
        onPointerCancel={() => setDrag(null)}
        onKeyUp={() => { if (drag !== null) seek(Math.min(drag, duration - 0.001)); setDrag(null); }} />
    </div>
    <div className="audio-time-labels"><span>{seconds(first)}</span><span>{seconds(drag ?? position)}</span><span>{seconds(last)}</span></div>
    {zoom > 1 && <label className="audio-pan">Pan timeline <input type="range" min={0} max={duration} step={Math.min(1, duration / 100)}
      value={center ?? position} onChange={event => setCenter(Number(event.target.value))} /></label>}
    {trim && <div className="audio-fields-pair">{(["start", "end"] as const).map((edge, index) =>
      <label key={edge}>{edge === "start" ? "Trim start" : "Trim end"}
        <input type="range" aria-label={edge === "start" ? "Trim start handle" : "Trim end handle"}
          min={0} max={duration} step={Math.min(0.01, duration / 100)} value={trim[index]} disabled={disabled}
          onChange={event => changeTrim(edge, Number(event.target.value))} />
      </label>)}</div>}
  </section>;
}
