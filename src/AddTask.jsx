import { useState } from "react";
import TaskFields, { EMPTY_TASK } from "./TaskFields";

/** The form for a new task. `simple` shows only the name. */
export default function AddTask({ inputRef, placeholder, simple, projects, projectId = null, onAdd }) {
  const empty = { ...EMPTY_TASK, projectId };
  const [values, setValues] = useState(empty);
  const [saving, setSaving] = useState(false);

  async function submit(event) {
    event.preventDefault();
    const title = values.title.trim();
    if (!title || saving) return;
    setSaving(true);
    if (await onAdd({ ...values, title })) setValues(empty);
    setSaving(false);
    inputRef.current?.focus();
  }

  return (
    <form onSubmit={submit}>
      <input
        ref={inputRef}
        className="title-input"
        aria-label="New task name"
        placeholder={placeholder}
        maxLength={500}
        value={values.title}
        onChange={(e) => setValues({ ...values, title: e.target.value })}
      />
      {!simple && <TaskFields values={values} projects={projects} onChange={setValues} />}
      <button className="secondary" type="submit" disabled={saving}>Add</button>
    </form>
  );
}
