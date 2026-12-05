import { useEffect, useRef, useState } from "react";
import { dueLabel } from "./dates";
import TaskFields, { PRIORITIES } from "./TaskFields";

/** One task. `mode` is "view", "edit" or "confirm" (asking before a delete). */
export default function TaskRow({ task, today, onToggle, onUpdate, onDelete }) {
  const [mode, setMode] = useState("view");
  const [title, setTitle] = useState("");
  const [priority, setPriority] = useState(2);
  const [dueDate, setDueDate] = useState("");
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
    setPriority(task.priority);
    setDueDate(task.due_date ?? "");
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
    setBusy(true);
    const saved = await onUpdate(task, { title: next, priority, dueDate: dueDate || null });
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
            className="title-input"
            aria-label="Task name"
            maxLength={500}
            value={title}
            onChange={(e) => setTitle(e.target.value)}
          />
          <TaskFields priority={priority} dueDate={dueDate} onPriority={setPriority} onDueDate={setDueDate} />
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

  const due = dueLabel(task, today);
  const overdue = !task.done && task.due_date && task.due_date < today;

  return (
    <li>
      <div key="view" className="row">
        <label className={task.done ? "done" : ""}>
          <input type="checkbox" checked={task.done} onChange={() => onToggle(task)} />
          <span>
            <span className="title">{task.title}</span>
            {due && <span className={overdue ? "due overdue" : "due"}>{due}</span>}
          </span>
        </label>
        <span className={task.priority === 1 && !task.done ? "priority high" : "priority"}>
          {PRIORITIES[task.priority]}
        </span>
        <button ref={editButton} className="quiet" aria-label={`Edit ${task.title}`} onClick={startEdit}>Edit</button>
        <button ref={deleteButton} className="quiet" aria-label={`Delete ${task.title}`} onClick={startDelete}>Delete</button>
      </div>
    </li>
  );
}
