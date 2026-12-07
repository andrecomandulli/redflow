import { useState } from "react";
import Checklist from "./Checklist";
import { dueLabel, repeatLabel } from "./dates";
import { ConfirmDelete, RowButtons, useRowMode } from "./rows";
import TaskFields, { EMPTY_TASK, PRIORITIES } from "./TaskFields";

export default function TaskRow({
  task, today, projects, showProject, notes, steps = [], stepActions, onOpenNote, onToggle, onUpdate, onDelete,
}) {
  const row = useRowMode();
  const [values, setValues] = useState(EMPTY_TASK);
  const [showSteps, setShowSteps] = useState(false);
  const stepsDone = steps.filter((s) => s.done).length;

  function startEdit() {
    setValues({
      title: task.title,
      priority: task.priority,
      dueDate: task.due_date,
      projectId: task.project_id,
      repeat: task.repeat,
      repeatUntil: task.repeat_until,
      seasonal: task.seasonal,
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
  const overdue = !task.done && !task.paused && task.due_date && task.due_date < today;
  const project = showProject && projects.find((p) => p.id === task.project_id)?.name;

  return (
    <li className={task.paused && !task.done ? "paused" : undefined}>
      <div className="row">
        <label className={task.done ? "done" : ""}>
          <input type="checkbox" checked={task.done} onChange={() => onToggle(task)} />
          <span>
            <span className="title">{task.title}</span>
            {(due || project || task.repeat) && (
              <span className="details">
                {due && <span className={overdue ? "overdue" : ""}>{due}</span>}
                {task.repeat && <span>{repeatLabel(task, today)}</span>}
                {task.seasonal && !task.done && <span>{task.paused ? "Paused for off season" : "Pauses in off season"}</span>}
                {project && <span>{project}</span>}
              </span>
            )}
          </span>
        </label>
        <span className={task.priority === 1 && !task.done ? "priority high" : "priority"}>
          {PRIORITIES[task.priority]}
        </span>
        {stepActions && (
          <button className="quiet" aria-expanded={showSteps}
            aria-label={steps.length ? `Checklist for ${task.title}, ${stepsDone} of ${steps.length} done` : `Add a checklist to ${task.title}`}
            onClick={() => setShowSteps(!showSteps)}>
            {steps.length ? `${stepsDone}/${steps.length}` : "Checklist"}
          </button>
        )}
        {notes.length > 0 && (
          <button className="quiet" aria-label={`Open note for ${task.title}`} onClick={() => onOpenNote(notes[0].id)}>
            Note
          </button>
        )}
        <RowButtons row={row} name={task.title} onEdit={startEdit} />
      </div>
      {showSteps && stepActions && <Checklist task={task} steps={steps} {...stepActions} />}
    </li>
  );
}
