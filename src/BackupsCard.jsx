import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ConfirmDelete, useRowMode } from "./rows";

const KINDS = { daily: "Daily", manual: "Made by you", "before-restore": "Before a restore", "before-move": "Before moving online" };

/** "2026-12-04" or "2026-12-04T15:30:05" as words. */
function when(made) {
  const [day, time] = made.split("T");
  const [year, month, date] = day.split("-").map(Number);
  const [hour, minute] = (time ?? "").split(":").map(Number);
  const value = new Date(year, month - 1, date, hour || 0, minute || 0);
  const options = { weekday: "short", month: "short", day: "numeric" };
  if (year !== new Date().getFullYear()) options.year = "numeric";
  const text = value.toLocaleDateString("en-US", options);
  return time ? `${text}, ${value.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}` : text;
}

const size = (bytes) => (bytes < 1_000_000 ? `${Math.max(1, Math.round(bytes / 1000))} kB` : `${(bytes / 1_000_000).toFixed(1)} MB`);

function BackupRow({ backup, onRestore }) {
  const row = useRowMode();
  if (row.mode === "confirm") {
    return (
      <li>
        <ConfirmDelete
          row={row}
          label="Restore"
          question={`Replace all your data with the copy from ${when(backup.made)}? What you have now is backed up first. Redflow then restarts.`}
          onDelete={() => onRestore(backup)}
        />
      </li>
    );
  }
  return (
    <li>
      <div className="row">
        <span className="question">
          {when(backup.made)}
          <span className="details"><span>{KINDS[backup.kind]}</span><span>{size(backup.bytes)}</span></span>
        </span>
        <button ref={row.deleteButton} className="quiet" aria-label={`Restore the copy from ${when(backup.made)}`}
          onClick={() => row.open("confirm")}>
          Restore
        </button>
      </div>
    </li>
  );
}

/** The second folder, such as one that OneDrive or Google Drive keeps online. */
function ExtraFolder({ onError, onCopied }) {
  const [status, setStatus] = useState(null);
  const [busy, setBusy] = useState(false);
  // The Google Drive for desktop folder, when it's there.
  const [drive, setDrive] = useState(null);

  useEffect(() => {
    invoke("extra_backup_status").then(setStatus).catch((e) => onError(`Could not read the backup settings. ${e}`));
    invoke("find_google_drive").then(setDrive).catch(() => {});
  }, []);

  async function run(work, failure) {
    setBusy(true);
    try {
      await work();
      onError("");
    } catch (e) {
      onError(`${failure} ${e}`);
    }
    setBusy(false);
  }

  const choose = () => run(async () => {
    const next = await invoke("choose_extra_backup_folder");
    if (next) {
      setStatus(next);
      onCopied();
    }
  }, "Could not use that folder.");

  const useDrive = () => run(async () => {
    setStatus(await invoke("use_google_drive_for_backups"));
    onCopied();
  }, "Could not use Google Drive.");
  const onDrive = drive && status?.folder === drive;

  const stop = () => run(async () => {
    await invoke("stop_extra_backup_folder");
    setStatus(await invoke("extra_backup_status"));
  }, "Could not stop the copies.");

  if (!status) return null;
  if (!status.folder) {
    return (
      <div className="extra-folder">
        <div className="muted">
          For safety, also keep the copies in a folder that is saved online, such as your OneDrive or Google
          Drive folder.
        </div>
        <div className="calendar-bar">
          {drive && <button className="secondary" disabled={busy} onClick={useDrive}>{busy ? "Copying…" : "Use Google Drive"}</button>}
          <button className={drive ? "quiet" : "secondary"} disabled={busy} onClick={choose}>{busy && !drive ? "Copying…" : "Choose a folder"}</button>
        </div>
        {drive && <div className="muted">Google Drive for desktop found at <span className="path">{drive}</span>.</div>}
      </div>
    );
  }
  return (
    <div className="extra-folder">
      <div>
        Copies also go to <strong className="path">{status.copies_in}</strong>
        {onDrive && <span className="tag set">Google Drive</span>}
      </div>
      {status.problem
        ? <div className="warning" role="alert">The last copy didn't work. {status.problem}</div>
        : status.checked_at && <div className="muted">Up to date, checked {when(status.checked_at.replace(" ", "T"))}.</div>}
      <div className="calendar-bar">
        {drive && !onDrive && <button className="quiet" disabled={busy} onClick={useDrive}>Use Google Drive instead</button>}
        <button className="quiet" disabled={busy} onClick={choose}>Change folder</button>
        <button className="quiet" disabled={busy} onClick={() => run(() => invoke("open_extra_backup_folder"), "Could not open the folder.")}>
          Open folder
        </button>
        <button className="quiet" disabled={busy} onClick={stop}>Stop copying</button>
      </div>
    </div>
  );
}

/** Lists the backups, and makes or restores one. */
export default function BackupsCard({ onError }) {
  const [backups, setBackups] = useState(null);
  const [busy, setBusy] = useState(false);
  // Changing it reloads the second folder's status after "Back up now".
  const [extraKey, setExtraKey] = useState(0);

  async function load() {
    try {
      setBackups(await invoke("list_backups"));
    } catch (e) {
      onError(`Could not list the backups. ${e}`);
    }
  }

  useEffect(() => { load(); }, []);

  async function run(command, failure) {
    setBusy(true);
    try {
      await invoke(command);
      onError("");
      await load();
      setExtraKey((k) => k + 1);
    } catch (e) {
      onError(`${failure} ${e}`);
    }
    setBusy(false);
  }

  async function restore(backup) {
    try {
      // When this works, the app restarts before an answer comes back.
      await invoke("restore_backup", { name: backup.name });
      return true;
    } catch (e) {
      onError(`Could not restore the backup. ${e}`);
      await load();
      return false;
    }
  }

  return (
    <section className="card" aria-labelledby="backups-heading">
      <h2 id="backups-heading">Backups</h2>
      <div className="muted">
        Redflow copies your tasks, projects and notes every day and keeps the last 14 days.
      </div>
      <div className="calendar-bar">
        <button className="secondary" disabled={busy} onClick={() => run("back_up_now", "Could not make a backup.")}>
          {busy ? "Backing up…" : "Back up now"}
        </button>
        <button className="quiet" onClick={() => run("open_backups_folder", "Could not open the folder.")}>
          Open folder
        </button>
      </div>
      <ExtraFolder key={extraKey} onError={onError} onCopied={load} />
      {backups && backups.length > 0 && <ul>{backups.map((b) => <BackupRow key={b.name} backup={b} onRestore={restore} />)}</ul>}
      {backups && backups.length === 0 && <div className="muted">No backups yet.</div>}
    </section>
  );
}
