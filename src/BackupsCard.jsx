import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ConfirmDelete, useRowMode } from "./rows";

const KINDS = { daily: "Daily", manual: "Made by you", "before-restore": "Before a restore" };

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

/** Lists the backups, and makes or restores one. */
export default function BackupsCard({ onError }) {
  const [backups, setBackups] = useState(null);
  const [busy, setBusy] = useState(false);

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
        Redflow copies your tasks, projects and notes every day and keeps the last 14 days. The copies are on
        this computer, so copy the folder somewhere else now and then.
      </div>
      <div className="calendar-bar">
        <button className="secondary" disabled={busy} onClick={() => run("back_up_now", "Could not make a backup.")}>
          {busy ? "Backing up…" : "Back up now"}
        </button>
        <button className="quiet" onClick={() => run("open_backups_folder", "Could not open the folder.")}>
          Open folder
        </button>
      </div>
      {backups && backups.length > 0 && <ul>{backups.map((b) => <BackupRow key={b.name} backup={b} onRestore={restore} />)}</ul>}
      {backups && backups.length === 0 && <div className="muted">No backups yet.</div>}
    </section>
  );
}
