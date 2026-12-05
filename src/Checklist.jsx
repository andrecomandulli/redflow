import { useState } from "react";

/** The steps inside a task: tick them off, add more, or remove one. */
export default function Checklist({ task, steps, onAdd, onToggle, onDelete }) {
  const [text, setText] = useState("");
  const [saving, setSaving] = useState(false);

  async function submit(event) {
    event.preventDefault();
    const step = text.trim();
    if (!step || saving) return;
    setSaving(true);
    if (await onAdd(task, step)) setText("");
    setSaving(false);
  }

  return (
    <div className="checklist" role="group" aria-label={`Checklist for ${task.title}`}>
      {steps.length > 0 && (
        <ul>
          {steps.map((step) => (
            <li key={step.id} className="step">
              <label className={step.done ? "done" : ""}>
                <input type="checkbox" checked={step.done} onChange={() => onToggle(step)} />
                <span className="title">{step.text}</span>
              </label>
              <button className="quiet" aria-label={`Remove step ${step.text}`} onClick={() => onDelete(step)}>Remove</button>
            </li>
          ))}
        </ul>
      )}
      <form className="step-form" onSubmit={submit}>
        <input autoFocus={steps.length === 0} aria-label={`New step for ${task.title}`} placeholder="Add a step"
          maxLength={500} value={text} onChange={(e) => setText(e.target.value)} />
        <button className="quiet" type="submit" disabled={saving || !text.trim()}>Add step</button>
      </form>
    </div>
  );
}
