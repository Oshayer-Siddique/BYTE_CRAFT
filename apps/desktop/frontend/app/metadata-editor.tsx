"use client";

import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { Icon } from "./studio-icon";

const fields = [
  ["title", "Title"],
  ["author", "Author"],
  ["subject", "Subject"],
  ["keywords", "Keywords"],
  ["creator", "Creator"],
  ["producer", "Producer"],
  ["created", "Created date"],
  ["modified", "Modified date"],
] as const;

type Key = typeof fields[number][0];
type Snapshot = { fields: (string | null)[]; has_xmp: boolean };
export type MetadataAction = { kind: "edit_metadata"; changes: { field: Key; value: string | null }[]; remove_xmp: boolean };

export default function MetadataEditor({ busy, run }: { busy: boolean; run: (action: MetadataAction) => void }) {
  const [loaded, setLoaded] = useState<Snapshot | null>(null);
  const [values, setValues] = useState<string[]>([]);
  const [removeXmp, setRemoveXmp] = useState(false);
  const [error, setError] = useState("");
  const [reload, setReload] = useState(0);
  useEffect(() => {
    let live = true;
    void Promise.resolve().then(async () => {
      if (!live) return;
      const metadata = await invoke<Snapshot>("read_pdf_metadata");
      if (!live) return;
      setLoaded(metadata);
      setValues(metadata.fields.map((value) => value ?? ""));
    }).catch((cause: unknown) => { if (live) setError(String(cause)); });
    return () => { live = false; };
  }, [reload]);

  const changes = loaded ? fields.flatMap(([field], index) => {
    const value = values[index] || null;
    return value === (loaded.fields[index] || null) ? [] : [{ field, value }];
  }) : [];
  const badDate = changes.some(({ field, value }) => (field === "created" || field === "modified") && value !== null
    && !/^\d{4}-\d{2}-\d{2}(?:T\d{2}:\d{2}:\d{2}Z)?$/.test(value));
  const ready = !busy && !!loaded && !badDate && (changes.length > 0 || removeXmp);

  return <section className="editor-panel" aria-label="Document properties">
    <h2>Document properties</h2>
    {error ? <><p className="error-box" role="alert">{error}</p>
      <button className="secondary" type="button" disabled={busy} onClick={() => { setError(""); setReload(reload + 1); }}>Retry</button>
    </> : !loaded ? <p className="crop-help" role="status">Reading document properties…</p> :
      <form onSubmit={(event) => {
        event.preventDefault();
        if (ready) run({ kind: "edit_metadata", changes, remove_xmp: removeXmp });
      }}>
        <fieldset className="editor-fields" disabled={busy}>
          {fields.map(([field, label], index) => <label key={field}>{label}
            <input maxLength={4096} value={values[index] ?? ""} onChange={(event) => {
              const value = event.target.value;
              setValues((previous) => previous.map((item, at) => at === index ? value : item));
            }} />
            {(field === "created" || field === "modified") && <small>Enter a new date as YYYY-MM-DD or YYYY-MM-DDTHH:MM:SSZ.</small>}
          </label>)}
          {loaded.has_xmp && <label className="check-option placement-text">
            <input type="checkbox" checked={removeXmp} onChange={(event) => setRemoveXmp(event.target.checked)} />
            <span>Remove embedded XMP metadata<small>Some PDF viewers read this separate metadata record.</small></span>
          </label>}
        </fieldset>
        <p className="crop-help">Clear a field to remove its value.</p>
        <div className="form-actions">
          <button className="primary" disabled={!ready} type="submit">Save PDF copy<Icon name="arrow" size={16} /></button>
          <button className="secondary" disabled={busy || !values.some(Boolean)} type="button" onClick={() => setValues(fields.map(() => ""))}>Clear all fields</button>
        </div>
      </form>}
  </section>;
}
