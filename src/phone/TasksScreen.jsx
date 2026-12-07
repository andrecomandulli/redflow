import { useState } from "react";
import { dueLabel, repeatLabel } from "../dates";
import { Chips, PlusBig, ScreenHead } from "./parts";

/** One task: tick it off, or tap its name for the details. */
export function TaskItem({ task, today, steps, actions }) {
  const done = steps.filter((s) => s.done).length;
  const overdue = !task.done && task.due_date && task.due_date < today;
  const details = [
    task.due_date && task.due_date !== today ? dueLabel(task, today) : "",
    steps.length ? `${done} of ${steps.length} steps` : "",
    repeatLabel(task, today),
    // Marked "Pause in off season": says so all year, so it's clear which tasks the switch will pause.
    task.seasonal && !task.done ? (task.paused ? "Paused for off season" : "Pauses in off season") : "",
  ].filter(Boolean).join(" · ");
  return (
    <li className={task.done ? "ph-task done" : task.paused ? "ph-task paused" : "ph-task"}>
      <input type="checkbox" checked={task.done} aria-label={`Done: ${task.title}`} onChange={() => actions.toggle(task)} />
      <button className="ph-task-body" onClick={() => actions.openTask(task)}>
        <span className="ph-task-title">{task.title}</span>
        {details && <span className={overdue ? "ph-task-details warn" : "ph-task-details"}>{details}</span>}
      </button>
    </li>
  );
}

const FILTERS = [["today", "Today"], ["upcoming", "Upcoming"], ["all", "All"]];

export default function TasksScreen({ today, tasks, steps, forToday, actions, onBack, onAdd }) {
  const [filter, setFilter] = useState("today");
  const open = tasks.filter((t) => !t.done);
  const lists = {
    today: forToday.filter((t) => !t.done),
    upcoming: open.filter((t) => t.due_date > today).sort((a, b) => a.due_date.localeCompare(b.due_date)),
    all: open,
  };
  const shown = lists[filter];
  const doneToday = forToday.filter((t) => t.done);
  const item = (task) => (
    <TaskItem key={task.id} task={task} today={today} steps={steps.filter((s) => s.task_id === task.id)} actions={actions} />
  );

  return (
    <main className="ph-screen">
      <ScreenHead title="Tasks" onBack={onBack} />
      <Chips label="Show" strong value={filter} onChange={setFilter}
        options={FILTERS.map(([id, text]) => [id, id === "today" ? `${text} · ${lists.today.length}` : text])} />
      <ul className="ph-tasks">{shown.map(item)}</ul>
      {shown.length === 0 && (
        <p className="ph-muted ph-empty">
          {filter === "today" ? "Nothing left for today." : filter === "upcoming" ? "Nothing coming up." : "No open tasks."}
        </p>
      )}
      {filter === "today" && doneToday.length > 0 && (
        <details className="ph-done">
          <summary>Done today · {doneToday.length}</summary>
          <ul className="ph-tasks">{doneToday.map(item)}</ul>
        </details>
      )}
      <div className="ph-foot">
        <button className="ph-button primary wide" onClick={onAdd}><PlusBig />Add a task</button>
      </div>
    </main>
  );
}
