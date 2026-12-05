// Due dates are plain local days written as YYYY-MM-DD, so they compare as text.

export function toDay(date) {
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${date.getFullYear()}-${month}-${day}`;
}

function shortDate(day, today) {
  const [year, month, date] = day.split("-").map(Number);
  const options = { month: "short", day: "numeric" };
  if (day.slice(0, 4) !== today.slice(0, 4)) options.year = "numeric";
  return new Date(year, month - 1, date).toLocaleDateString("en-US", options);
}

export function dayLabel(day, today) {
  return day === today ? "Today" : shortDate(day, today);
}

export function dueLabel(task, today) {
  if (!task.due_date) return "";
  if (task.due_date === today) return "Due today";
  const date = shortDate(task.due_date, today);
  return !task.done && task.due_date < today ? `Overdue, ${date}` : `Due ${date}`;
}
