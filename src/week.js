// Where things go in the weekly view. Times are minutes since midnight on a local day.

import { addDays, eventDays } from "./calendar";
import { toDay } from "./dates";

const DAY = 24 * 60;
// Shorter events are drawn this long, so their name stays readable.
const SHORTEST = 30;

export const eventKey = (event) => `${event.calendar_id} ${event.id}`;

export function dateOf(day, minutes = 0) {
  const [year, month, date] = day.split("-").map(Number);
  return new Date(year, month - 1, date, 0, minutes);
}

/** The Sunday that starts the week of a day. */
export const weekStart = (day) => addDays(day, -dateOf(day).getDay());

export const minutesOf = (date) => date.getHours() * 60 + date.getMinutes();

/** Like Google, an event of a day or longer goes in the strip at the top. */
function isLong(event) {
  return event.all_day || new Date(event.ends) - new Date(event.starts) >= DAY * 60_000;
}

/** Puts items in the first lane where they fit. Items need `from` and `to`, and to be sorted. */
function assignLanes(items) {
  const laneEnds = [];
  for (const item of items) {
    const free = laneEnds.findIndex((end) => end <= item.from);
    item.lane = free === -1 ? laneEnds.length : free;
    laneEnds[item.lane] = item.to;
  }
  return laneEnds.length;
}

/** The strip at the top: long events as bars across days, then tasks on their due date. */
export function topStrip(events, tasks, days) {
  const bars = events.filter(isLong).flatMap((event) => {
    const [first, last] = eventDays(event);
    if (last < days[0] || first > days[6]) return [];
    const from = Math.max(0, days.indexOf(first));
    const to = last > days[6] ? 7 : days.indexOf(last) + 1;
    return [{ key: eventKey(event), event, from, to }];
  });
  bars.sort((a, b) => a.from - b.from || b.to - a.to);
  const due = tasks
    .filter((task) => days.includes(task.due_date))
    .map((task) => ({ key: `task ${task.id} ${task.due_date}`, task, from: days.indexOf(task.due_date), to: days.indexOf(task.due_date) + 1 }))
    .sort((a, b) => a.from - b.from);
  const items = [...bars, ...due];
  // Tasks come after the bars, so each lane has to be checked for overlap, not only its end.
  const lanes = [];
  for (const item of items) {
    let lane = lanes.findIndex((taken) => taken.every((t) => t.to <= item.from || t.from >= item.to));
    if (lane === -1) lane = lanes.push([]) - 1;
    lanes[lane].push(item);
    item.lane = lane;
  }
  return { items, lanes: lanes.length };
}

/** The blocks of one day. Blocks that overlap share the width: `lane` of `lanes`. */
export function dayBlocks(events, day) {
  const blocks = events
    .filter((event) => {
      const [first, last] = eventDays(event);
      return !isLong(event) && first <= day && day <= last;
    })
    .map((event) => {
      const start = new Date(event.starts);
      const end = new Date(event.ends);
      const from = toDay(start) < day ? 0 : Math.min(minutesOf(start), DAY - SHORTEST);
      const to = toDay(end) > day ? DAY : minutesOf(end);
      return { key: eventKey(event), event, from, to: Math.max(to, from + SHORTEST) };
    })
    .sort((a, b) => a.from - b.from || b.to - a.to);

  // A group is a run of blocks that touch each other.
  const groups = [];
  let groupEnd = -1;
  for (const block of blocks) {
    if (block.from >= groupEnd) groups.push([]);
    groups.at(-1).push(block);
    groupEnd = Math.max(groupEnd, block.to);
  }
  for (const group of groups) {
    const lanes = assignLanes(group);
    for (const block of group) block.lanes = lanes;
  }
  return blocks;
}

/** Black or white, whichever is easier to read on the color. */
export function textOn(color) {
  const hex = /^#([0-9a-f]{6})$/i.exec(color ?? "")?.[1];
  if (!hex) return undefined;
  const [r, g, b] = [0, 2, 4]
    .map((i) => parseInt(hex.slice(i, i + 2), 16) / 255)
    .map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.179 ? "#000000" : "#ffffff";
}

/** An hour as a label, such as "8 AM", in the given time zone. */
export function hourLabel(date, timeZone) {
  const halfHour = new Intl.DateTimeFormat("en-US", { minute: "numeric", timeZone }).format(date) !== "0";
  return date.toLocaleTimeString([], { hour: "numeric", minute: halfHour ? "2-digit" : undefined, timeZone });
}

const shortTime = (date) =>
  date.toLocaleTimeString([], { hour: "numeric", minute: date.getMinutes() ? "2-digit" : undefined });

/** The time in a block: "8 – 9 am", or only the start when there is little room. */
export function blockTime(event, day, startOnly) {
  const [start, end] = [new Date(event.starts), new Date(event.ends)];
  if (toDay(start) < day) return `Until ${shortTime(end)}`;
  if (startOnly) return shortTime(start);
  const [from, to] = [shortTime(start), shortTime(end)];
  const half = / ?[ap]\.?m\.?$/i;
  const sameHalf = half.test(from) && from.match(half)[0] === to.match(half)?.[0];
  return `${sameHalf ? from.replace(half, "") : from} – ${to}`;
}

/** Where the week opens: the hour of the earliest event, but not later than 7. */
export function firstHour(events, days) {
  const starts = days.flatMap((day) =>
    dayBlocks(events, day).filter((b) => toDay(new Date(b.event.starts)) === day).map((b) => Math.floor(b.from / 60)));
  return Math.min(7, ...starts);
}

/** "America/Sao_Paulo" becomes "Sao Paulo". */
export const zoneName = (zone) => zone.split("/").at(-1).replaceAll("_", " ");

export function weekTitle(days) {
  const [first, last] = [dateOf(days[0]), dateOf(days[6])];
  return new Intl.DateTimeFormat("en-US", { month: "short", day: "numeric", year: "numeric" }).formatRange(first, last);
}
