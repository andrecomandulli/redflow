import { toDay } from "./dates";

export const PRIORITIES = { 1: "High", 2: "Medium", 3: "Low" };

const REPEATS = { daily: "Daily", weekly: "Weekly", monthly: "Monthly" };

export const EMPTY_TASK = { title: "", priority: 2, dueDate: null, projectId: null, repeat: null };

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
        // Weekly and monthly tasks need a date to count from. A daily task without one is for every day.
        onChange={(e) => set(e.target.value
          ? { dueDate: e.target.value }
          : { dueDate: null, repeat: values.repeat === "daily" ? "daily" : null })}
      />
      {canRepeat && (
        <select
          aria-label="Repeat"
          value={values.repeat ?? ""}
          onChange={(e) => set(e.target.value === "daily"
            ? { repeat: "daily" }
            : e.target.value
              ? { repeat: e.target.value, dueDate: values.dueDate ?? toDay(new Date()) }
              : { repeat: null })}
        >
          <option value="">Doesn't repeat</option>
          {Object.entries(REPEATS).map(([value, name]) => (
            <option key={value} value={value}>{value === "daily" && !values.dueDate ? "Every day" : name}</option>
          ))}
        </select>
      )}
    </>
  );
}
