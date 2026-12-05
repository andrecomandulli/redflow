import { useState } from "react";
import { dueLabel } from "./dates";
import { ConfirmDelete, RowButtons, useRowMode } from "./rows";
import TaskFields, { EMPTY_TASK, PRIORITIES } from "./TaskFields";

export default function TaskRow({ task, today, projects, showProject, notes, onOpenNote, onToggle, onUpdate, onDelete }) {
  const row = useRowMode();
  const [values, setValues] = useState(EMPTY_TASK);

  function startEdit() {
    setValues({
      title: task.title,
      priority: task.priority,
      dueDate: task.due_date,
      projectId: task.project_id,
      repeat: task.repeat,
    });
    row.open("edit");
  }

  function save(event) {
    event.preventDefault();
    const title = values.title.trim();
    if (title) row.run(() => onUpdate(task, { ...values, title }));
  }

  if (row.mode === "edit") {
    return (
      <li>
        <form className="row" onSubmit={save} onKeyDown={row.onKeyDown}>
          <input
            autoFocus
            className="title-input"
            aria-label="Task name"
            maxLength={500}
            value={values.title}
            onChange={(e) => setValues({ ...values, title: e.target.value })}
          />
          <TaskFields values={values} projects={projects} canRepeat={!task.done} onChange={setValues} />
          <button className="secondary" type="submit" disabled={row.busy || !values.title.trim()}>Save</button>
          <button className="quiet" type="button" onClick={row.cancel}>Cancel</button>
        </form>
      </li>
    );
  }

  if (row.mode === "confirm") {
    return (
      <li>
        <ConfirmDelete
          row={row}
          question={`Delete "${task.title}"? ${task.repeat ? "It stops repeating. " : ""}This can't be undone.`}
          onDelete={() => onDelete(task)}
        />
      </li>
    );
  }

  const due = dueLabel(task, today);
  const overdue = !task.done && task.due_date && task.due_date < today;
  const project = showProject && projects.find((p) => p.id === task.project_id)?.name;

  return (
    <li>
      <div className="row">
        <label className={task.done ? "done" : ""}>
          <input type="checkbox" checked={task.done} onChange={() => onToggle(task)} />
          <span>
            <span className="title">{task.title}</span>
            {(due || project || task.repeat) && (
              <span className="details">
                {due && <span className={overdue ? "overdue" : ""}>{due}</span>}
                {task.repeat && <span>Repeats {task.repeat}</span>}
                {project && <span>{project}</span>}
              </span>
            )}
          </span>
        </label>
        <span className={task.priority === 1 && !task.done ? "priority high" : "priority"}>
          {PRIORITIES[task.priority]}
        </span>
        {notes.length > 0 && (
          <button className="quiet" aria-label={`Open note for ${task.title}`} onClick={() => onOpenNote(notes[0].id)}>
            Note
          </button>
        )}
        <RowButtons row={row} name={task.title} onEdit={startEdit} />
      </div>
    </li>
  );
}
