// Working with events on local days. All-day events hold plain days (YYYY-MM-DD) and
// their end is the day after the last one. Other events hold exact moments.

import { toDay } from "./dates";

const HOUR = 3_600_000;

export function addDays(day, count) {
  const [year, month, date] = day.split("-").map(Number);
  return toDay(new Date(year, month - 1, date + count));
}

export function dayHeading(day, today) {
  if (day === today) return "Today";
  if (day === addDays(today, 1)) return "Tomorrow";
  const [year, month, date] = day.split("-").map(Number);
  const options = { weekday: "long", month: "long", day: "numeric" };
  if (day.slice(0, 4) !== today.slice(0, 4)) options.year = "numeric";
  return new Date(year, month - 1, date).toLocaleDateString("en-US", options);
}

/** The first and last day an event is on. */
export function eventDays(event) {
  if (event.all_day) return [event.starts, addDays(event.ends, -1)];
  const start = new Date(event.starts);
  // An event that ends at midnight is not on the next day.
  const end = new Date(Math.max(start.getTime(), new Date(event.ends).getTime() - 1));
  return [toDay(start), toDay(end)];
}

/** The events on one day: all-day events first, then by time. */
export function eventsOn(events, day) {
  return events
    .filter((event) => {
      const [first, last] = eventDays(event);
      return first <= day && day <= last;
    })
    .sort((a, b) => b.all_day - a.all_day || new Date(a.starts) - new Date(b.starts));
}

export function clock(moment) {
  return new Date(moment).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
}

/** When an event happens on the given day. */
export function timeLabel(event, day) {
  const [first, last] = eventDays(event);
  if (event.all_day || (first < day && day < last)) return "All day";
  if (first < day) return `Until ${clock(event.ends)}`;
  if (last > day) return `From ${clock(event.starts)}`;
  return `${clock(event.starts)} – ${clock(event.ends)}`;
}

/** The date after `day` for a repeating task, like `next_due` in db.rs. */
function nextRepeat(repeat, day, monthDay) {
  if (repeat === "daily") return addDays(day, 1);
  if (repeat === "weekdays") {
    const next = addDays(day, 1);
    const weekday = new Date(`${next}T12:00`).getDay();
    return weekday === 6 ? addDays(next, 2) : weekday === 0 ? addDays(next, 1) : next;
  }
  if (repeat === "weekly") return addDays(day, 7);
  const [year, month] = day.split("-").map(Number);
  const last = new Date(year, month + 1, 0).getDate();
  return toDay(new Date(year, month, Math.min(monthDay, last)));
}

/**
 * Open tasks with a due date, plus the later dates of repeating tasks up to `until` and their own end date.
 * A later date is a copy of its task with `repeatOf` set to the task's real due date.
 */
export function withRepeats(tasks, until) {
  return tasks.flatMap((task) => {
    const dates = [task];
    if (!task.repeat) return dates;
    const monthDay = task.repeat_day ?? Number(task.due_date.slice(8));
    const last = task.repeat_until && task.repeat_until < until ? task.repeat_until : until;
    for (let day = nextRepeat(task.repeat, task.due_date, monthDay); day <= last && dates.length < 400;
      day = nextRepeat(task.repeat, day, monthDay)) {
      dates.push({ ...task, due_date: day, repeatOf: task.due_date });
    }
    return dates;
  });
}

// --- The values of the event form ---

const toTime = (date) =>
  `${String(date.getHours()).padStart(2, "0")}:${String(date.getMinutes()).padStart(2, "0")}`;

const spread = (name, date) => ({ [`${name}Day`]: toDay(date), [`${name}Time`]: toTime(date) });

const startOf = (values) => new Date(`${values.startDay}T${values.startTime}`);
const endOf = (values) => new Date(`${values.endDay}T${values.endTime}`);

function nextHour() {
  const start = new Date();
  start.setHours(start.getHours() + 1, 0, 0, 0);
  return start;
}

/** A new event lasts one hour, and starts at the next full hour unless a start is given. */
export function newEventValues(calendarId, givenStart) {
  const start = givenStart ?? nextHour();
  return {
    title: "",
    location: "",
    calendarId,
    allDay: false,
    ...spread("start", start),
    ...spread("end", new Date(start.getTime() + HOUR)),
  };
}

export function eventValues(event) {
  const common = {
    title: event.title,
    location: event.location,
    calendarId: event.calendar_id,
    allDay: event.all_day,
  };
  if (event.all_day) {
    const [startDay, endDay] = eventDays(event);
    return { ...common, startDay, endDay, startTime: "09:00", endTime: "10:00" };
  }
  return { ...common, ...spread("start", new Date(event.starts)), ...spread("end", new Date(event.ends)) };
}

/** Changes the start, and moves the end along so the event stays as long as it was. */
export function moveStart(values, change) {
  const next = { ...values, ...change };
  const length = endOf(values) - startOf(values);
  const start = startOf(next);
  if (Number.isNaN(start.getTime()) || Number.isNaN(length) || length < 0) return next;
  return { ...next, ...spread("end", new Date(start.getTime() + length)) };
}

/** Returns what is wrong with the values, or an empty text when they are fine. */
export function eventProblem(values) {
  if (!values.title.trim()) return "The event needs a name.";
  if (!values.startDay || !values.endDay) return "Choose a start and end date.";
  if (values.allDay) return values.endDay < values.startDay ? "The end is before the start." : "";
  if (!values.startTime || !values.endTime) return "Choose a start and end time.";
  return endOf(values) < startOf(values) ? "The end is before the start." : "";
}

/** What to send. Times that did not change are left out, so Google keeps them exactly. */
export function eventDetails(values, original) {
  const timeFields = ["allDay", "startDay", "endDay", ...(values.allDay ? [] : ["startTime", "endTime"])];
  const same = original && timeFields.every((name) => values[name] === original[name]);
  const times = {
    allDay: values.allDay,
    start: values.allDay ? values.startDay : startOf(values).toISOString(),
    end: values.allDay ? addDays(values.endDay, 1) : endOf(values).toISOString(),
    timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone,
  };
  return { title: values.title.trim(), location: values.location.trim(), times: same ? null : times };
}
