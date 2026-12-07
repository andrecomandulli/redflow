import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ScreenHead } from "./parts";
import { allowNotifications, scheduleReminders } from "./reminders";
import { UpdatesTile } from "./Updates";
import { CalendarTile } from "./CalendarScreens";

/** The daily reminder of today's tasks, as phone alarms that come even while Redflow is closed. */
function Reminders({ calendarConnected, onError }) {
  const [choices, setChoices] = useState(null);
  const [note, setNote] = useState("");

  useEffect(() => {
    invoke("reminder_choices").then(setChoices).catch((e) => onError(`Could not read the reminder settings. ${e}`));
  }, []);

  async function save(change) {
    const next = { ...choices, ...change };
    setChoices(next);
    setNote("");
    try {
      if ((next.taskTime || next.eventMinutes) && !(await allowNotifications())) {
        setNote("Notifications are off for Redflow. Turn them on in the phone's Settings, under Apps, Redflow, Notifications.");
      }
      await invoke("save_reminder_choices", { choices: next });
      await scheduleReminders();
      onError("");
    } catch (e) {
      onError(`Could not save the reminder settings. ${e}`);
    }
  }

  if (!choices) return null;
  const on = choices.taskTime !== null;
  return (
    <section className="ph-tile" aria-labelledby="ph-reminders">
      <h2 id="ph-reminders">Reminders</h2>
      <button className="ph-switch-row" role="switch" aria-checked={on} onClick={() => save({ taskTime: on ? null : "09:00" })}>
        <span className="ph-switch-text">
          <span>Remind me of today's tasks</span>
          <span className="ph-muted ph-small">Once a day, even when Redflow is closed.</span>
        </span>
        <span className="ph-switch" aria-hidden="true"><span /></span>
      </button>
      {on && (
        <label className="ph-date picked">
          <span>At</span>
          <input type="time" required value={choices.taskTime} onChange={(e) => e.target.value && save({ taskTime: e.target.value })} />
        </label>
      )}
      {calendarConnected && (
        <label className="ph-select-label">
          <span>Remind me before events</span>
          <select className="ph-select" value={choices.eventMinutes ?? ""}
            onChange={(e) => save({ eventMinutes: e.target.value ? Number(e.target.value) : null })}>
            <option value="">Off</option>
            {[5, 10, 15, 30, 60].map((m) => <option key={m} value={m}>{m === 60 ? "1 hour" : `${m} minutes`} before</option>)}
          </select>
        </label>
      )}
      {note && <span className="ph-muted ph-small" role="status">{note}</span>}
      <span className="ph-muted ph-small">Android may hold a reminder back a few minutes to save battery.{calendarConnected ? " Events added later show up once Redflow has opened and updated." : ""}</span>
    </section>
  );
}

/** A one-line form: a box and Save, with "Saved." or the problem under it. */
function SaveField({ label, hint, initial, inputMode, maxLength, onSave }) {
  const [draft, setDraft] = useState(initial);
  const [note, setNote] = useState({ text: "", error: false });
  useEffect(() => setDraft(initial), [initial]);

  async function save(event) {
    event.preventDefault();
    const result = await onSave(draft);
    setNote(result.error ? { text: result.error, error: true } : { text: "Saved.", error: false });
  }

  return (
    <form className="ph-setting" onSubmit={save}>
      <label className="ph-field">
        <span className="ph-label">{label}</span>
        <span className="ph-inline">
          <input className="ph-input" inputMode={inputMode} maxLength={maxLength} placeholder={hint} value={draft}
            onChange={(e) => { setDraft(e.target.value); setNote({ text: "", error: false }); }} />
          <button className="ph-button quiet-fill" disabled={draft.trim() === String(initial)}>Save</button>
        </span>
      </label>
      {note.text && <span className={note.error ? "ph-form-error" : "ph-muted ph-small"} role={note.error ? "alert" : "status"}>{note.text}</span>}
    </form>
  );
}

export default function SettingsScreen({ name, onName, offSeason, onOffSeason, hours, update, calendar, onBack, onOpen, onError }) {
  const [account, setAccount] = useState(null);
  const [version, setVersion] = useState("");

  useEffect(() => {
    invoke("account_status").then(setAccount).catch(() => {});
    invoke("app_version").then(setVersion).catch(() => {});
  }, []);

  async function signOut() {
    await invoke("account_sign_out").catch(() => {});
    window.location.reload();
  }

  async function saveName(draft) {
    try {
      onName(await invoke("set_your_name", { name: draft }));
      return {};
    } catch (e) {
      return { error: String(e) };
    }
  }

  const signedIn = account?.enabled && account.signedIn;
  return (
    <main className="ph-screen">
      <ScreenHead title="Settings" onBack={onBack} />
      {signedIn && (
        <section className="ph-tile ph-account" aria-label="Account">
          <span className="ph-avatar" aria-hidden="true">{(name || account.email || "?").slice(0, 1).toUpperCase()}</span>
          <span className="ph-account-text">
            <span className="ph-strong">{name || "Signed in"}</span>
            <span className="ph-muted ph-small ph-clip">{account.email}</span>
          </span>
        </section>
      )}

      <section className="ph-tile" aria-label="Your settings">
        <SaveField label="Your name" hint="What should Redflow call you?" maxLength={40} initial={name} onSave={saveName} />
        {hours.report && (
          <SaveField label="Weekly hours goal" inputMode="decimal" initial={String(hours.report.target_hours)}
            onSave={(draft) => hours.change("set_weekly_target", { hours: draft })} />
        )}
        <button className="ph-switch-row" role="switch" aria-checked={offSeason} onClick={onOffSeason}>
          <span className="ph-switch-text">
            <span>Off season</span>
            <span className="ph-muted ph-small">Pauses the daily tasks marked for it, with no reminders.</span>
          </span>
          <span className="ph-switch" aria-hidden="true"><span /></span>
        </button>
      </section>

      <CalendarTile calendar={calendar} />

      <Reminders calendarConnected={calendar.connected} onError={onError} />

      <section className="ph-links" aria-label="More settings">
        <button className="ph-list-button" onClick={() => onOpen("kinds")}><span>Shift LOBs</span><span className="ph-muted">›</span></button>
        {signedIn && account.isAdmin && (
          <button className="ph-list-button" onClick={() => onOpen("admin")}><span>Admin</span><span className="ph-muted">›</span></button>
        )}
      </section>

      {version && <UpdatesTile update={update} version={version} />}

      <p className="ph-muted ph-small ph-hint">Backups are set in Redflow on your PC.</p>

      <div className="ph-foot">
        {signedIn && <button className="ph-button outline danger-text wide" onClick={signOut}>Sign out</button>}
      </div>
    </main>
  );
}
