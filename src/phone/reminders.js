import { invoke } from "@tauri-apps/api/core";
import { toDay } from "../dates";

const DAYS_AHEAD = 7;

/** Sets the phone's alarms for the daily task reminder over the next week, from the reminder choice.
 * Times are worked out here because the phone knows its own time zone. Returns how many were set. */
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
  return invoke("schedule_phone_reminders", { times });
}

/** Asks Android for permission to show notifications, if it wasn't decided yet. True when allowed. */
export async function allowNotifications() {
  const state = await invoke("plugin:notification|request_permission");
  return state === "granted";
}
