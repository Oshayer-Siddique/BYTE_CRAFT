"use client";

import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import ImagePlacement from "./pdf-image-placement";
import type { Position } from "./pdf-placement";
import type { Preview } from "./pdf-preview";
import { Icon } from "./studio-icon";

type FieldValue = { kind: "text"; value: string } | { kind: "checked"; value: boolean };
type Field = { id: string; name: string; page: number; value: FieldValue };
type Edit = { id: string; value: FieldValue };
type Signature = { position: Position; base64: string; width_fraction: number };
export type FillAction = { kind: "fill_sign"; edits: Edit[]; signature: Signature | null };

export default function FormEditor({ busy, preview, run }: { busy: boolean; preview: Preview; run: (action: FillAction) => void }) {
  const [fields, setFields] = useState<Field[] | null>(null);
  const [values, setValues] = useState<Record<string, FieldValue>>({});
  const [signature, setSignature] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    let live = true;
    void Promise.resolve().then(async () => {
      if (!live) return;
      const data = await invoke<Field[]>("read_pdf_form");
      if (live) setFields(data);
    }).catch((cause: unknown) => { if (live) setError(String(cause)); });
    return () => { live = false; };
  }, []);
  const edits: Edit[] = (fields ?? []).flatMap((field) => {
    const value = values[field.id];
    return value && value.value !== field.value.value ? [{ id: field.id, value }] : [];
  });
  function change(id: string, value: FieldValue) { setValues((previous) => ({ ...previous, [id]: value })); }

  return <>
    <section className="editor-panel" aria-label="PDF form fields">
      <h2>Form fields</h2>
      {error ? <p className="error-box" role="alert">{error}</p> : !fields ? <p role="status">Reading form fields…</p> : <>
        {fields.length ? <fieldset disabled={busy} className="editor-fields">
          {fields.map((field) => {
            const value = values[field.id] ?? field.value;
            return value.kind === "checked"
              ? <label key={field.id} className="check-option"><input type="checkbox" checked={value.value}
                  onChange={(event) => change(field.id, { kind: "checked", value: event.target.checked })} />
                  <span>{field.name}<small>Page {field.page}</small></span></label>
              : <label key={field.id}>{field.name}<input value={value.value} maxLength={1000}
                  onChange={(event) => change(field.id, { kind: "text", value: event.target.value })} /><small>Page {field.page}</small></label>;
          })}
        </fieldset> : <p className="crop-help">This PDF has no supported text fields or checkboxes. You can still place a signature.</p>}
        <div className="form-actions">
          <button type="button" className="secondary" disabled={busy} onClick={() => setSignature(!signature)}>{signature ? "Hide signature placement" : "Place signature"}</button>
          {!signature && <button type="button" className="primary" disabled={busy || !edits.length}
            onClick={() => run({ kind: "fill_sign", edits, signature: null })}>Save filled copy<Icon name="arrow" size={16} /></button>}
        </div>
      </>}
    </section>
    {signature && <ImagePlacement signatureOnly preview={preview} busy={busy} run={(action) => {
      if (action.kind === "add_image") {
        run({ kind: "fill_sign", edits,
          signature: { position: action.position, base64: action.base64, width_fraction: action.width_fraction } });
      }
    }} />}
  </>;
}
