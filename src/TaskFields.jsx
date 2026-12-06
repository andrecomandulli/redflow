import { toDay } from "./dates";

export const PRIORITIES = { 1: "High", 2: "Medium", 3: "Low" };

const REPEATS = { daily: "Daily", weekdays: "Weekdays", weekly: "Weekly", monthly: "Monthly" };
// Without a date these are for every (week)day.
const NO_DATE_NAMES = { daily: "Every day", weekdays: "Every weekday" };

export const EMPTY_TASK = { title: "", priority: 2, dueDate: null, projectId: null, repeat: null, repeatUntil: null, seasonal: false };

/** The project, priority, due date and repeat controls, shared by adding and editing. */
export default function TaskFields({ values, projects, canRepeat = true, onChange }) {
  const set = (change) => onChange({ ...values, ...change });
  return (
    <>
      {/* An archived project stays listed only for a task that is already in it. */}
      {projects.some((p) => !p.archived || p.id === values.projectId) && (
        <select
          className="project-select"
          aria-label="Project"
          value={values.projectId ?? ""}
          onChange={(e) => set({ projectId: e.target.value ? Number(e.target.value) : null })}
        >
          <option value="">No project</option>
          {projects.filter((p) => !p.archived || p.id === values.projectId).map((project) => (
            <option key={project.id} value={project.id}>{project.name}</option>
          ))}
        </select>
      )}
      <select
        aria-label="Priority"
        value={values.priority}
        onChange={(e) => set({ priority: Number(e.target.value) })}
      >
        {Object.entries(PRIORITIES).map(([value, name]) => (
          <option key={value} value={value}>{name}</option>
        ))}
      </select>
      <input
        type="date"
        aria-label="Due date (optional)"
        max="9999-12-31"
        value={values.dueDate ?? ""}
        // Weekly and monthly tasks need a date to count from. A daily or weekday task without one
        // is for every (week)day.
        onChange={(e) => set(e.target.value
          ? { dueDate: e.target.value }
          : NO_DATE_NAMES[values.repeat] ? { dueDate: null } : { dueDate: null, repeat: null, repeatUntil: null })}
      />
      {canRepeat && (
        <select
          aria-label="Repeat"
          value={values.repeat ?? ""}
          onChange={(e) => set(NO_DATE_NAMES[e.target.value]
            ? { repeat: e.target.value }
            : e.target.value
              ? { repeat: e.target.value, dueDate: values.dueDate ?? toDay(new Date()) }
              : { repeat: null, repeatUntil: null })}
        >
          <option value="">Doesn't repeat</option>
          {Object.entries(REPEATS).map(([value, name]) => (
            <option key={value} value={value}>{!values.dueDate && NO_DATE_NAMES[value] ? NO_DATE_NAMES[value] : name}</option>
          ))}
        </select>
      )}
      {canRepeat && values.repeat && (
        <label className="repeat-until">
          until
          <input
            type="date"
            aria-label="Repeat until (optional)"
            title="Last day it repeats. Leave empty to repeat for good."
            min={values.dueDate ?? undefined}
            max="9999-12-31"
            value={values.repeatUntil ?? ""}
            onChange={(e) => set({ repeatUntil: e.target.value || null })}
          />
        </label>
      )}
      {canRepeat && NO_DATE_NAMES[values.repeat] && (
        <label className="seasonal-check check" title="While Off season is on (above Settings), this task is greyed out and gives no reminders.">
          <input type="checkbox" checked={!!values.seasonal} onChange={(e) => set({ seasonal: e.target.checked })} />
          Pause in off season
        </label>
      )}
    </>
  );
}
