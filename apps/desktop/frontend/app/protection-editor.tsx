"use client";

import { useState } from "react";
import { Icon } from "./studio-icon";

type Printing = "none" | "low" | "full";
export type ProtectionAction = { kind: "protect"; settings: { open_password: string; owner_password: string; printing: Printing; allow_copy: boolean; allow_changes: boolean } };

export default function ProtectionEditor({ id, busy, run }: { id: "protect"; busy: boolean; run: (action: ProtectionAction) => void }) {
  const [password, setPassword] = useState("");
  const [owner, setOwner] = useState("");
  const [printing, setPrinting] = useState<Printing>("full");
  const [copy, setCopy] = useState(true);
  const [changes, setChanges] = useState(true);
  const [visible, setVisible] = useState(false);
  const equal = password !== "" && password === owner;
  const tooLong = [password, owner].some((value) => new TextEncoder().encode(value).length > 127);
  const disabled = busy || equal || tooLong || !password || !owner;
  const type = visible ? "text" : "password";
  const title = id === "protect" ? "Password protection" : "Security settings";

  return <section className="editor-panel" aria-label={title}>
    <h2>{title}</h2>
    <form onSubmit={(event) => {
      event.preventDefault();
      if (!disabled) run({ kind: "protect", settings: { open_password: password, owner_password: owner, printing, allow_copy: copy, allow_changes: changes } });
    }}>
      <fieldset className="editor-fields" disabled={busy}>
        <label>Opening password<input type={type} value={password} onChange={(event) => setPassword(event.target.value)} autoComplete="new-password" required />
          <small>Required to open the secured copy.</small></label>
        <label>Owner password<input type={type} value={owner} onChange={(event) => setOwner(event.target.value)} autoComplete="new-password" required />
          <small>Use a different password to manage permissions.</small></label>
        <label>Printing<select value={printing} onChange={(event) => setPrinting(event.target.value as Printing)}>
          <option value="full">Full quality</option><option value="low">Low resolution</option><option value="none">Disallowed</option>
        </select></label>
        <div className="option-list">
          <label className="check-option"><input type="checkbox" checked={copy} onChange={(event) => setCopy(event.target.checked)} />Allow copying text and images</label>
          <label className="check-option"><input type="checkbox" checked={changes} onChange={(event) => setChanges(event.target.checked)} />Allow document changes</label>
          <label className="check-option"><input type="checkbox" checked={visible} onChange={(event) => setVisible(event.target.checked)} />Show passwords</label>
        </div>
      </fieldset>
      {equal && <p className="crop-help">Use different opening and owner passwords.</p>}
      {tooLong && <p className="crop-help">Each password must fit in 127 UTF-8 bytes.</p>}
      <p className="crop-help">The copy uses AES-256. Printing, copying, and editing permissions depend on the PDF reader.</p>
      <div className="form-actions"><button className="primary" disabled={disabled} type="submit">Save protected copy<Icon name="arrow" size={16} /></button></div>
    </form>
  </section>;
}
