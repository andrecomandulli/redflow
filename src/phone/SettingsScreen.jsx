import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ScreenHead } from "./parts";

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

export default function SettingsScreen({ name, onName, offSeason, onOffSeason, hours, onBack }) {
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

      <p className="ph-muted ph-small ph-hint">
        Reminders, backups, Google Calendar and task types are set in Redflow on your PC.
      </p>

      <div className="ph-foot">
        {signedIn && <button className="ph-button outline danger-text wide" onClick={signOut}>Sign out</button>}
        {version && <span className="ph-muted ph-small ph-version">Redflow {version}</span>}
      </div>
    </main>
  );
}
