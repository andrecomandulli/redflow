import { invoke } from "@tauri-apps/api/core";
import { toDay } from "../dates";
import { clock } from "../calendar";

const DAYS_AHEAD = 7;

/** Sets the phone's alarms over the next week, from the reminder choices: the daily task reminder,
 * and one before each calendar event. Times are worked out here because the phone knows its own
 * time zone. Returns how many daily task reminders were set. */
export async function scheduleReminders() {
  const choices = await invoke("reminder_choices");
  const times = [];
  if (choices.taskTime) {
    const [hour, minute] = choices.taskTime.split(":").map(Number);
    const now = new Date();
    for (let d = 0; d < DAYS_AHEAD; d++) {
      const at = new Date(now.getFullYear(), now.getMonth(), now.getDate() + d, hour, minute);
      if (at > now) times.push({ day: toDay(at), at: at.toISOString() });
    }
  }
  const calendar = choices.eventMinutes ? await invoke("google_status").catch(() => null) : null;
  const alarms = calendar?.signed_in ? eventAlarms(calendar.events, choices.eventMinutes, new Date()) : [];
  await invoke("schedule_phone_event_reminders", { alarms });
  return invoke("schedule_phone_reminders", { times });
}

/** One alarm `minutes` before each timed event in the next week, like the PC's reminders: not for
 * all-day events, events whose reminder time has passed, or invitations turned down. */
export function eventAlarms(events, minutes, now) {
  const until = now.getTime() + DAYS_AHEAD * 86_400_000;
  return events
    .filter((e) => !e.all_day && e.response !== "declined")
    .map((e) => ({ event: e, at: new Date(new Date(e.starts).getTime() - minutes * 60_000) }))
    .filter(({ at }) => at > now && at.getTime() <= until)
    .sort((a, b) => a.at - b.at)
    .map(({ event, at }) => ({
      at: at.toISOString(),
      title: event.title || "(No title)",
      body: `In ${minutes} minutes, at ${clock(event.starts)}${event.location ? ` · ${event.location}` : ""}`,
    }));
}

/** Asks Android for permission to show notifications, if it wasn't decided yet. True when allowed. */
export async function allowNotifications() {
  const state = await invoke("plugin:notification|request_permission");
  return state === "granted";
}
