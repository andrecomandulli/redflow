export const PRIORITIES = { 1: "High", 2: "Medium", 3: "Low" };

export const EMPTY_TASK = { title: "", priority: 2, dueDate: null, projectId: null };

/** The project, priority and due date controls, shared by adding and editing. */
export default function TaskFields({ values, projects, onChange }) {
  const set = (change) => onChange({ ...values, ...change });
  return (
    <>
      {projects.length > 0 && (
        <select
          className="project-select"
          aria-label="Project"
          value={values.projectId ?? ""}
          onChange={(e) => set({ projectId: e.target.value ? Number(e.target.value) : null })}
        >
          <option value="">No project</option>
          {projects.map((project) => (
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
        onChange={(e) => set({ dueDate: e.target.value || null })}
      />
    </>
  );
}
