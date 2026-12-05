import { useEffect, useRef, useState } from "react";

/** One task. `mode` is "view", "edit" or "confirm" (asking before a delete). */
export default function TaskRow({ task, onToggle, onRename, onDelete }) {
  const [mode, setMode] = useState("view");
  const [title, setTitle] = useState(task.title);
  const [busy, setBusy] = useState(false);
  const editButton = useRef(null);
  const deleteButton = useRef(null);
  const returnFocusTo = useRef(null);

  // Puts keyboard focus back on the button that opened the edit or delete step.
  useEffect(() => {
    if (mode === "view") {
      returnFocusTo.current?.current?.focus();
      returnFocusTo.current = null;
    }
  }, [mode]);

  function startEdit() {
    setTitle(task.title);
    returnFocusTo.current = editButton;
    setMode("edit");
  }

  function startDelete() {
    returnFocusTo.current = deleteButton;
    setMode("confirm");
  }

  function cancelOnEscape(event) {
    if (event.key === "Escape" && !busy) setMode("view");
  }

  async function save(event) {
    event.preventDefault();
    const next = title.trim();
    if (!next || busy) return;
    if (next === task.title) return setMode("view");
    setBusy(true);
    const saved = await onRename(task, next);
    setBusy(false);
    if (saved) setMode("view");
  }

  async function confirmDelete() {
    if (busy) return;
    setBusy(true);
    const deleted = await onDelete(task);
    if (!deleted) setBusy(false);
  }

  if (mode === "edit") {
    return (
      <li>
        <form className="row" onSubmit={save} onKeyDown={cancelOnEscape}>
          <input
            autoFocus
            aria-label="Task name"
            maxLength={500}
            value={title}
            onChange={(e) => setTitle(e.target.value)}
          />
          <button className="secondary" type="submit" disabled={busy || !title.trim()}>Save</button>
          <button className="quiet" type="button" onClick={() => setMode("view")}>Cancel</button>
        </form>
      </li>
    );
  }

  if (mode === "confirm") {
    return (
      <li>
        <div key="confirm" className="row" role="group" aria-label="Confirm delete" onKeyDown={cancelOnEscape}>
          <span className="question">Delete "{task.title}"? This can't be undone.</span>
          <button className="quiet danger" onClick={confirmDelete} disabled={busy}>Delete</button>
          <button className="quiet" autoFocus onClick={() => setMode("view")}>Cancel</button>
        </div>
      </li>
    );
  }

  return (
    <li>
      <div key="view" className="row">
        <label className={task.done ? "done" : ""}>
          <input type="checkbox" checked={task.done} onChange={() => onToggle(task)} />
          <span>{task.title}</span>
        </label>
        <button ref={editButton} className="quiet" aria-label={`Edit ${task.title}`} onClick={startEdit}>Edit</button>
        <button ref={deleteButton} className="quiet" aria-label={`Delete ${task.title}`} onClick={startDelete}>Delete</button>
      </div>
    </li>
  );
}
