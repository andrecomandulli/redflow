import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ConfirmDelete, useRowMode } from "./rows";

const SAVE_DELAY = 500;
const EMPTY_NOTE = { title: "", body: "", projectId: null, taskId: null };

// Saves run one at a time, and opening a note waits for them. This way a note
// that is closed and quickly reopened never shows, or saves, older text.
let queue = Promise.resolve();
function enqueue(action) {
  const result = queue.then(action);
  queue = result.catch(() => {});
  return result;
}

function LinkSelect({ values, linkName, projects, tasks, onChange }) {
  const { projectId, taskId } = values;
  const value = projectId ? `project:${projectId}` : taskId ? `task:${taskId}` : "";
  const openTasks = tasks.filter((t) => !t.done || t.id === taskId);
  // An older finished task may no longer be in the list.
  const missing = taskId && !openTasks.some((t) => t.id === taskId);

  function choose(event) {
    const [kind, id] = event.target.value.split(":");
    onChange({
      projectId: kind === "project" ? Number(id) : null,
      taskId: kind === "task" ? Number(id) : null,
    });
  }

  return (
    <select aria-label="Linked to" value={value} onChange={choose}>
      <option value="">Not linked</option>
      {projects.length > 0 && (
        <optgroup label="Projects">
          {projects.map((p) => <option key={p.id} value={`project:${p.id}`}>{p.name}</option>)}
        </optgroup>
      )}
      {(openTasks.length > 0 || missing) && (
        <optgroup label="Tasks">
          {missing && <option value={value}>{linkName ?? "Finished task"}</option>}
          {openTasks.map((t) => <option key={t.id} value={`task:${t.id}`}>{t.title}</option>)}
        </optgroup>
      )}
    </select>
  );
}

/** Edits one note and saves it automatically. A `noteId` of null starts a new note. */
export default function NoteEditor({ noteId, projects, tasks, onSaved, onDeleted, onError }) {
  const row = useRowMode();
  const [values, setValues] = useState(noteId ? null : EMPTY_NOTE);
  const [linkName, setLinkName] = useState(null);
  const [status, setStatus] = useState("");
  const id = useRef(noteId);
  const latest = useRef(EMPTY_NOTE);
  const saved = useRef(EMPTY_NOTE);
  const timer = useRef(null);
  const deleted = useRef(false);

  useEffect(() => {
    if (!noteId) return;
    let current = true;
    enqueue(() => invoke("get_note", { id: noteId }))
      .then((note) => {
        if (!current) return;
        const loaded = {
          title: note.title,
          body: note.body,
          projectId: note.project_id,
          taskId: note.task_id,
        };
        latest.current = saved.current = loaded;
        setLinkName(note.link_name);
        setValues(loaded);
      })
      .catch((e) => current && onError(`Could not open the note. ${e}`));
    return () => { current = false; };
  }, []);

  function save() {
    clearTimeout(timer.current);
    if (latest.current === saved.current) return;
    enqueue(async () => {
      const details = latest.current;
      if (deleted.current || details === saved.current) return;
      if (!id.current && !details.title.trim() && !details.body.trim()) return;
      try {
        if (id.current) await invoke("update_note", { id: id.current, details });
        else id.current = await invoke("add_note", { details });
        saved.current = details;
        if (latest.current === details) setStatus("Saved");
        onSaved(id.current);
      } catch (e) {
        setStatus("Not saved");
        onError(`Could not save the note. ${e}`);
      }
    });
  }

  // Saves at once when the note is closed, or when the app loses focus. Quitting
  // from the tray always takes focus away first.
  useEffect(() => {
    window.addEventListener("blur", save);
    return () => {
      window.removeEventListener("blur", save);
      save();
    };
  }, []);

  function edit(change) {
    latest.current = { ...latest.current, ...change };
    setValues(latest.current);
    setStatus("Saving…");
    clearTimeout(timer.current);
    timer.current = setTimeout(save, SAVE_DELAY);
  }

  function remove() {
    clearTimeout(timer.current);
    return enqueue(async () => {
      try {
        if (id.current) await invoke("delete_note", { id: id.current });
        deleted.current = true;
        onDeleted();
        return true;
      } catch (e) {
        onError(`Could not delete the note. ${e}`);
        return false;
      }
    });
  }

  if (!values) return <section className="card note-editor" aria-label="Note" />;

  return (
    <section className="card note-editor" aria-label="Note">
      <input
        className="note-title"
        aria-label="Note title"
        placeholder="Title"
        autoFocus={!noteId}
        maxLength={200}
        value={values.title}
        onChange={(e) => edit({ title: e.target.value })}
      />
      <textarea
        aria-label="Note text"
        placeholder="Write your note"
        value={values.body}
        onChange={(e) => edit({ body: e.target.value })}
      />
      {row.mode === "confirm" ? (
        <ConfirmDelete row={row} question="Delete this note? This can't be undone." onDelete={remove} />
      ) : (
        <div className="row">
          <LinkSelect values={values} linkName={linkName} projects={projects} tasks={tasks} onChange={edit} />
          <span className="muted note-status" role="status">{status}</span>
          <button ref={row.deleteButton} className="quiet" aria-label="Delete note" onClick={() => row.open("confirm")}>
            Delete
          </button>
        </div>
      )}
    </section>
  );
}
