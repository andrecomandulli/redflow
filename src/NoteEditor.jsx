import { invoke } from "@tauri-apps/api/core";
import { ConfirmDelete, useRowMode } from "./rows";
import TextEditor from "./TextEditor";
import { useNote } from "./useNote";

function LinkSelect({ values, linkName, projects, tasks, onChange }) {
  const { projectId, taskId } = values;
  const value = projectId ? `project:${projectId}` : taskId ? `task:${taskId}` : "";
  const openTasks = tasks.filter((t) => !t.done || t.id === taskId);
  const shownProjects = projects.filter((p) => !p.archived || p.id === projectId);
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
      {shownProjects.length > 0 && (
        <optgroup label="Projects">
          {shownProjects.map((p) => <option key={p.id} value={`project:${p.id}`}>{p.name}</option>)}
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

/** Edits one note in the main app. A `noteId` of null starts a new note. On a `phone` there are no sticky notes. */
export default function NoteEditor({ noteId, projects, tasks, phone, onSaved, onDeleted, onError }) {
  const row = useRowMode();
  const { note, values, status, edit, finish, isBlank } = useNote(noteId, {
    updateCommand: "update_note",
    onSaved,
    onError,
  });

  const makeSticky = () =>
    finish((id) => invoke("open_sticky", { id }), "Could not open the sticky note.");

  async function remove() {
    const deleted = await finish((id) => invoke("delete_note", { id }), "Could not delete the note.", { discard: true });
    if (deleted) onDeleted();
    return deleted;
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
      <TextEditor values={values} onChange={edit} />
      {row.mode === "confirm" ? (
        <ConfirmDelete row={row} question="Delete this note? This can't be undone." onDelete={remove} />
      ) : (
        <div className="row">
          <LinkSelect values={values} linkName={note?.link_name} projects={projects} tasks={tasks} onChange={edit} />
          <span className="muted note-status" role="status">{status}</span>
          {!phone && <button className="quiet" disabled={isBlank && !noteId} onClick={makeSticky}>Make sticky</button>}
          <button ref={row.deleteButton} className="quiet" aria-label="Delete note" onClick={() => row.open("confirm")}>
            Delete
          </button>
        </div>
      )}
    </section>
  );
}

/** Shown instead of the editor while the note is out as a sticky, so only one copy is edited. */
export function StickyNotice({ note, onError }) {
  async function run(command) {
    try {
      await invoke(command, { id: note.id });
    } catch (e) {
      onError(`Could not reach the sticky note. ${e}`);
    }
  }

  return (
    <section className="card" aria-label="Note">
      <div>This note is open as a sticky note. Edit it there, or close it there to put it back here.</div>
      <div className="row">
        <button className="secondary" onClick={() => run("open_sticky")}>Show sticky</button>
      </div>
    </section>
  );
}
