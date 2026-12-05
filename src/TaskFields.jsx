export const PRIORITIES = { 1: "High", 2: "Medium", 3: "Low" };

/** The priority and due date controls, shared by adding and editing. */
export default function TaskFields({ priority, dueDate, onPriority, onDueDate }) {
  return (
    <>
      <select aria-label="Priority" value={priority} onChange={(e) => onPriority(Number(e.target.value))}>
        {Object.entries(PRIORITIES).map(([value, name]) => (
          <option key={value} value={value}>{name}</option>
        ))}
      </select>
      <input
        type="date"
        aria-label="Due date (optional)"
        max="9999-12-31"
        value={dueDate}
        onChange={(e) => onDueDate(e.target.value)}
      />
    </>
  );
}
