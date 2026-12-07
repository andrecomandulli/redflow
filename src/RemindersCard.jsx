import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

const MINUTES = [5, 10, 15, 30, 60];

/** When Redflow sends Windows notifications. */
export default function RemindersCard({ onError, calendarConnected }) {
  const [choices, setChoices] = useState(null);
  const [sent, setSent] = useState(false);
  const [shortcut, setShortcut] = useState(null);
  const [opens, setOpens] = useState(null);

  useEffect(() => {
    invoke("quick_add_status").then(setShortcut).catch(() => {});
    invoke("quick_add_opens").then(setOpens).catch(() => {});
    invoke("reminder_choices").then(setChoices).catch((e) => onError(`Could not read the reminder settings. ${e}`));
  }, []);

  async function save(change) {
    const next = { ...choices, ...change };
    setChoices(next);
    try {
      await invoke("save_reminder_choices", { choices: next });
      onError("");
    } catch (e) {
      onError(`Could not save the reminder settings. ${e}`);
    }
  }

  async function chooseOpens(tab) {
    setOpens(tab);
    try {
      await invoke("set_quick_add_opens", { tab });
      onError("");
    } catch (e) {
      onError(`Could not save the shortcut setting. ${e}`);
    }
  }

  async function test() {
    try {
      await invoke("test_reminder");
      setSent(true);
      onError("");
    } catch (e) {
      onError(`Could not show a reminder. ${e}`);
    }
  }

  if (!choices) return null;
  return (
    <section className="card" aria-labelledby="reminders-heading">
      <h2 id="reminders-heading">Reminders and quick add</h2>
      <div className="muted">
        Reminders come as Windows notifications while Redflow runs, also when its window is closed.
      </div>
      <div className="reminder-line">
        <label className="check">
          <input type="checkbox" checked={choices.taskTime !== null}
            onChange={(e) => save({ taskTime: e.target.checked ? "09:00" : null })} />
          Remind me of today's tasks at
        </label>
        <input type="time" aria-label="Time for the task reminder" disabled={choices.taskTime === null}
          value={choices.taskTime ?? "09:00"} required
          onChange={(e) => e.target.value && save({ taskTime: e.target.value })} />
      </div>
      <div className="reminder-line">
        <label htmlFor="event-minutes">Remind me before calendar events</label>
        <select id="event-minutes" value={choices.eventMinutes ?? ""}
          onChange={(e) => save({ eventMinutes: e.target.value ? Number(e.target.value) : null })}>
          <option value="">Never</option>
          {MINUTES.map((m) => <option key={m} value={m}>{m === 60 ? "1 hour" : `${m} minutes`} before</option>)}
        </select>
        {!calendarConnected && <span className="muted">Needs Google Calendar, below.</span>}
      </div>
      {shortcut && (
        <div className={shortcut.problem ? "warning" : "muted"}>
          {shortcut.problem
            ? `Quick add: another program already uses ${shortcut.keys}, so use "Quick add a task" in the Redflow tray menu instead.`
            : `Quick add: press ${shortcut.keys} in any program to paste a template, add a task or log hours.`}
        </div>
      )}
      {shortcut && opens && (
        <div className="reminder-line">
          <label htmlFor="shortcut-opens">{shortcut.keys} opens</label>
          <select id="shortcut-opens" value={opens} onChange={(e) => chooseOpens(e.target.value)}>
            <option value="templates">Templates</option>
            <option value="task">Task</option>
            <option value="hours">Hours</option>
          </select>
          <span className="muted">On this PC.</span>
        </div>
      )}
      <div className="calendar-bar">
        <button className="quiet" onClick={test}>Show a reminder now</button>
        {sent && <span className="muted" role="status">Sent. If nothing appeared, check that notifications are on for Redflow in Windows Settings.</span>}
      </div>
    </section>
  );
}
