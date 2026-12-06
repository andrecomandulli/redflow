import { useState } from "react";
import { addDays } from "./calendar";
import { dueLabel } from "./dates";

const detailsFor = (task, dueDate) => ({
  title: task.title,
  priority: task.priority,
  dueDate,
  projectId: task.project_id,
  repeat: task.repeat,
  repeatUntil: task.repeat_until,
  seasonal: task.seasonal,
});

function OverdueRow({ task, today, onMove }) {
  const [busy, setBusy] = useState(false);

  async function move(day) {
    if (!day || busy) return;
    setBusy(true);
    await onMove(task, day);
    setBusy(false);
  }

  return (
    <li>
      <div className="row plan-row">
        <span className="question">
          {task.title}
          <span className="details"><span className="overdue">{dueLabel(task, today)}</span></span>
        </span>
        <div className="plan-actions" role="group" aria-label={`New date for ${task.title}`}>
          <button className="quiet" disabled={busy} onClick={() => move(today)}>Today</button>
          <button className="quiet" disabled={busy} onClick={() => move(addDays(today, 1))}>Tomorrow</button>
          <input type="date" aria-label={`Another day for ${task.title}`} min={today} max="9999-12-31" disabled={busy}
            onChange={(e) => move(e.target.value)} />
        </div>
      </div>
    </li>
  );
}

/** Asks for a new date for each overdue task. Hidden when nothing is overdue. */
export default function OverduePlan({ tasks, today, onUpdate }) {
  const [movingAll, setMovingAll] = useState(false);
  const overdue = tasks.filter((t) => !t.done && !t.paused && t.due_date && t.due_date < today);
  if (overdue.length === 0) return null;

  const move = (task, day) => onUpdate(task, detailsFor(task, day));

  async function moveAll() {
    setMovingAll(true);
    for (const task of overdue) {
      if (!(await move(task, today))) break;
    }
    setMovingAll(false);
  }

  return (
    <section className="card" aria-labelledby="plan-heading">
      <div className="card-head">
        <h2 id="plan-heading">Plan overdue tasks</h2>
        <button className="secondary" disabled={movingAll} onClick={moveAll}>
          {movingAll ? "Moving…" : `Move ${overdue.length === 1 ? "it" : `all ${overdue.length}`} to today`}
        </button>
      </div>
      <div className="muted">Choose when to do each one. A repeating task keeps repeating from its new date.</div>
      <ul>
        {overdue.map((task) => <OverdueRow key={task.id} task={task} today={today} onMove={move} />)}
      </ul>
    </section>
  );
}
