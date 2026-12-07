import { useState } from "react";
import { addDays } from "../calendar";
import Checklist from "../Checklist";
import { EMPTY_TASK, PRIORITIES } from "../TaskFields";
import { Chips, Sheet } from "./parts";

/** Today, Tomorrow, In a week, No date, or any day from the date box. */
function WhenPicker({ today, value, onChange }) {
  const choices = [[today, "Today"], [addDays(today, 1), "Tomorrow"], [addDays(today, 7), "In a week"], ["", "No date"]];
  const other = value && !choices.some(([day]) => day === value);
  return (
    <div className="ph-field">
      <span className="ph-label">When</span>
      <Chips label="When" strong value={value ?? ""} onChange={(day) => onChange(day || null)} options={choices} />
      <label className={other ? "ph-date picked" : "ph-date"}>
        <span>Pick a date</span>
        <input type="date" max="9999-12-31" value={value ?? ""} onChange={(e) => onChange(e.target.value || null)} />
      </label>
    </div>
  );
}

function PriorityPicker({ value, onChange }) {
  return (
    <div className="ph-field">
      <span className="ph-label">Priority</span>
      <Chips label="Priority" strong value={String(value)} onChange={(p) => onChange(Number(p))}
        options={[3, 2, 1].map((p) => [String(p), PRIORITIES[p]])} />
    </div>
  );
}

/** Which project it belongs to, if any. An archived project stays listed only for a task already in it. */
function ProjectPicker({ projects, value, onChange }) {
  const shown = projects.filter((p) => !p.archived || p.id === value);
  if (shown.length === 0) return null;
  return (
    <label className="ph-field">
      <span className="ph-label">Project</span>
      <select className="ph-select" value={value ?? ""} onChange={(e) => onChange(e.target.value ? Number(e.target.value) : null)}>
        <option value="">No project</option>
        {shown.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
      </select>
    </label>
  );
}

/** Doesn't repeat, every (week)day, weekly or monthly, until a day if wanted. Weekly and monthly tasks
 * count from their date, so picking one gives the task today's date if it had none. */
function RepeatPicker({ today, values, onChange }) {
  const set = (change) => onChange({ ...values, ...change });
  const everyDay = ["daily", "weekdays"].includes(values.repeat) && !values.dueDate;
  const pick = (repeat) => {
    if (!repeat) set({ repeat: null, repeatUntil: null });
    else if (["weekly", "monthly"].includes(repeat)) set({ repeat, dueDate: values.dueDate ?? today });
    else set({ repeat });
  };
  return (
    <div className="ph-field">
      <span className="ph-label">Repeat</span>
      <Chips label="Repeat" strong value={values.repeat ?? ""} onChange={pick}
        options={[["", "Doesn't repeat"], ["daily", "Every day"], ["weekdays", "Weekdays"], ["weekly", "Weekly"], ["monthly", "Monthly"]]} />
      {values.repeat && (
        <label className={values.repeatUntil ? "ph-date picked" : "ph-date"}>
          <span>Until</span>
          <input type="date" max="9999-12-31" min={values.dueDate ?? undefined} value={values.repeatUntil ?? ""}
            onChange={(e) => set({ repeatUntil: e.target.value || null })} />
          {values.repeatUntil && <button type="button" className="ph-link" onClick={() => set({ repeatUntil: null })}>For good</button>}
        </label>
      )}
      {everyDay && (
        <label className="ph-check">
          <input type="checkbox" checked={!!values.seasonal} onChange={(e) => set({ seasonal: e.target.checked })} />
          <span>Pause in off season</span>
        </label>
      )}
    </div>
  );
}

/** A weekly or monthly task needs a date to count from: without one it stops repeating. */
function withDate(values, dueDate) {
  if (!dueDate && ["weekly", "monthly"].includes(values.repeat)) return { ...values, dueDate, repeat: null, repeatUntil: null };
  return { ...values, dueDate };
}

export function AddSheet({ today, projects, onAdd, onClose }) {
  const [values, setValues] = useState({ ...EMPTY_TASK, dueDate: today });
  const [saving, setSaving] = useState(false);

  async function submit(event) {
    event.preventDefault();
    const title = values.title.trim();
    if (!title || saving) return;
    setSaving(true);
    const added = await onAdd({ ...values, title });
    setSaving(false);
    if (added) onClose();
  }

  return (
    <Sheet label="New task" onClose={onClose}>
      <form className="ph-sheet-form" onSubmit={submit}>
        <h2>New task</h2>
        <label className="ph-field">
          <span className="ph-label">What needs doing?</span>
          <input className="ph-input" autoFocus maxLength={500} enterKeyHint="done" value={values.title}
            onChange={(e) => setValues({ ...values, title: e.target.value })} />
        </label>
        <WhenPicker today={today} value={values.dueDate} onChange={(dueDate) => setValues(withDate(values, dueDate))} />
        <PriorityPicker value={values.priority} onChange={(priority) => setValues({ ...values, priority })} />
        <RepeatPicker today={today} values={values} onChange={setValues} />
        <ProjectPicker projects={projects} value={values.projectId} onChange={(projectId) => setValues({ ...values, projectId })} />
        <button className="ph-button primary wide" disabled={saving || !values.title.trim()}>Add task</button>
      </form>
    </Sheet>
  );
}

/** A task's details: rename it, move its date, work through its checklist, or delete it. */
export function TaskSheet({ task, today, projects, steps, actions, onClose }) {
  const [values, setValues] = useState({
    title: task.title, priority: task.priority, dueDate: task.due_date, projectId: task.project_id,
    repeat: task.repeat, repeatUntil: task.repeat_until, seasonal: task.seasonal,
  });
  const [confirm, setConfirm] = useState(false);
  const [saving, setSaving] = useState(false);

  async function save(event) {
    event.preventDefault();
    const title = values.title.trim();
    if (!title || saving) return;
    setSaving(true);
    const saved = await actions.update(task, { ...values, title });
    setSaving(false);
    if (saved) onClose();
  }

  async function remove() {
    if (await actions.remove(task)) onClose();
  }

  return (
    <Sheet label={task.title} onClose={onClose}>
      <form className="ph-sheet-form" onSubmit={save}>
        <label className="ph-field">
          <span className="ph-label">Task</span>
          <input className="ph-input" maxLength={500} value={values.title}
            onChange={(e) => setValues({ ...values, title: e.target.value })} />
        </label>
        <WhenPicker today={today} value={values.dueDate} onChange={(dueDate) => setValues(withDate(values, dueDate))} />
        <PriorityPicker value={values.priority} onChange={(priority) => setValues({ ...values, priority })} />
        <RepeatPicker today={today} values={values} onChange={setValues} />
        <ProjectPicker projects={projects} value={values.projectId} onChange={(projectId) => setValues({ ...values, projectId })} />
        <button className="ph-button primary wide" disabled={saving || !values.title.trim()}>Save</button>
      </form>
      <div className="ph-field">
        <span className="ph-label">Checklist</span>
        <Checklist task={task} steps={steps} {...actions.steps} />
      </div>
      {confirm ? (
        <div className="ph-confirm" role="group" aria-label="Delete this task?">
          <span>Delete "{task.title}"? This can't be undone.</span>
          <div className="ph-pair-buttons">
            <button className="ph-button danger" onClick={remove}>Delete</button>
            <button className="ph-button quiet-fill" autoFocus onClick={() => setConfirm(false)}>Keep it</button>
          </div>
        </div>
      ) : (
        <button className="ph-button outline danger-text wide" onClick={() => setConfirm(true)}>Delete task…</button>
      )}
    </Sheet>
  );
}
