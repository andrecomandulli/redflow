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

/** Saturday or Sunday. */
export function isWeekend(day) {
  const [year, month, date] = day.split("-").map(Number);
  return [0, 6].includes(new Date(year, month - 1, date).getDay());
}

/** A daily or weekday task without a date: ticked each day it's on, never overdue. */
export const isEveryDay = (task) => ["daily", "weekdays"].includes(task.repeat) && !task.due_date;

/** An every-day task with nothing to do today: a weekday task at the weekend, or one past its end date. */
export const restsToday = (task, today) => isEveryDay(task)
  && ((task.repeat === "weekdays" && isWeekend(today)) || (task.repeat_until != null && task.repeat_until < today));

/** Unfinished tasks without a future date, plus whatever was finished today.
 * Weekday tasks rest at the weekend, and every-day tasks stop after their end date. */
export function isForToday(task, today) {
  if (task.done) return task.completed_on === today;
  // Paused for off season: not part of today.
  if (task.paused) return false;
  return (!task.due_date || task.due_date <= today) && !restsToday(task, today);
}

/** "Every day", "Repeats weekly until Mar 31" and so on. Empty for a task that doesn't repeat. */
export function repeatLabel(task, today = toDay(new Date())) {
  if (!task.repeat) return "";
  const kind = isEveryDay(task)
    ? (task.repeat === "daily" ? "Every day" : "Every weekday")
    : (task.repeat === "weekdays" ? "Repeats on weekdays" : `Repeats ${task.repeat}`);
  if (!task.repeat_until) return kind;
  const until = shortDate(task.repeat_until, today);
  return task.repeat_until < today ? `${kind}, ended ${until}` : `${kind} until ${until}`;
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
