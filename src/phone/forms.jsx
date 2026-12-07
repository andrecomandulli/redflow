import { useState } from "react";
import { Sheet } from "./parts";

/** Delete with a second tap to be sure. `onDelete` returns whether it worked. */
export function DeleteButton({ label = "Delete", question, onDelete }) {
  const [confirm, setConfirm] = useState(false);
  const [busy, setBusy] = useState(false);
  if (!confirm) {
    return <button type="button" className="ph-button outline danger-text wide" onClick={() => setConfirm(true)}>{label}…</button>;
  }
  return (
    <div className="ph-confirm" role="group" aria-label={question}>
      <span>{question}</span>
      <div className="ph-pair-buttons">
        <button type="button" className="ph-button danger" disabled={busy}
          onClick={async () => { setBusy(true); if (!(await onDelete())) setBusy(false); }}>{label}</button>
        <button type="button" className="ph-button quiet-fill" autoFocus onClick={() => setConfirm(false)}>Keep it</button>
      </div>
    </div>
  );
}

/** One field of a FormSheet, from its description: a box, a date, a list to pick from, or round choices. */
function Field({ field, value, onChange }) {
  const { key, label, type = "text", options, chips, placeholder, required, decimal, hint } = field;
  let input;
  if (chips) {
    input = (
      <div className="ph-chips" role="group" aria-label={label}>
        {chips.map(([id, text]) => (
          <button key={id} type="button" className={value === id ? "ph-chip strong" : "ph-chip"} aria-pressed={value === id}
            onClick={() => onChange(key, id)}>{text}</button>
        ))}
      </div>
    );
  } else if (options) {
    input = (
      <select className="ph-select" value={value ?? ""} onChange={(e) => onChange(key, e.target.value)}>
        {options.map(([id, text]) => <option key={id} value={id}>{text}</option>)}
      </select>
    );
  } else {
    input = (
      <input className="ph-input" type={type} required={required} placeholder={placeholder}
        inputMode={decimal ? "decimal" : undefined} max={type === "date" ? "9999-12-31" : undefined}
        value={value ?? ""} onChange={(e) => onChange(key, e.target.value)} />
    );
  }
  const Wrap = chips ? "div" : "label";
  return (
    <Wrap className="ph-field">
      <span className="ph-label">{label}</span>
      {input}
      {hint && <span className="ph-muted ph-small">{hint}</span>}
    </Wrap>
  );
}

/** A sheet with a form made from `fields`, or from `fields(values)` when they depend on what was typed. `onSave` gets the values and returns { error } or {}.
 * With `onDelete`, a Delete button sits under Save. */
export function FormSheet({ title, fields, initial, saveLabel = "Save", onSave, onClose, deleteQuestion, onDelete, children }) {
  const [values, setValues] = useState(initial);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const change = (key, value) => setValues((v) => ({ ...v, [key]: value }));

  async function submit(event) {
    event.preventDefault();
    if (busy) return;
    setBusy(true);
    const result = await onSave(values);
    setBusy(false);
    setError(result?.error ?? "");
    if (!result?.error) onClose();
  }

  return (
    <Sheet label={title} onClose={onClose}>
      <form className="ph-sheet-form" onSubmit={submit}>
        <h2>{title}</h2>
        {children}
        {(typeof fields === "function" ? fields(values) : fields).map((f) => <Field key={f.key} field={f} value={values[f.key]} onChange={change} />)}
        {error && <div className="ph-form-error" role="alert">{error}</div>}
        <button className="ph-button primary wide" disabled={busy}>{saveLabel}</button>
      </form>
      {onDelete && (
        <DeleteButton question={deleteQuestion} onDelete={async () => {
          const ok = await onDelete();
          if (ok) onClose();
          return ok;
        }} />
      )}
    </Sheet>
  );
}
