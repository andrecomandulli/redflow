import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

/** Saves everything as files that open in Google Sheets, into Google Drive or a chosen folder. */
export default function ExportCard({ onError }) {
  const [drive, setDrive] = useState(null);
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState(null);

  useEffect(() => {
    invoke("find_google_drive").then(setDrive).catch(() => {});
  }, []);

  async function exportTo(toGoogleDrive) {
    setBusy(true);
    try {
      const result = await invoke("export_everything", { toGoogleDrive });
      if (result) setDone(result.folder);
      onError("");
    } catch (e) {
      onError(`Could not export your data. ${e}`);
    }
    setBusy(false);
  }

  return (
    <section className="card" aria-labelledby="export-heading">
      <h2 id="export-heading">Export everything</h2>
      <div className="muted">
        Tasks, checklists, projects, notes and hours as CSV files, which open in Google Sheets or any spreadsheet,
        plus each note as a text file. Nothing is changed in Redflow.
      </div>
      <div className="calendar-bar">
        {drive && (
          <button className="secondary" disabled={busy} onClick={() => exportTo(true)}>
            {busy ? "Exporting…" : "Export to Google Drive"}
          </button>
        )}
        <button className={drive ? "quiet" : "secondary"} disabled={busy} onClick={() => exportTo(false)}>
          {busy && !drive ? "Exporting…" : "Export to a folder…"}
        </button>
      </div>
      {drive && <div className="muted">Google Drive exports go to <span className="path">{drive}\Redflow exports</span>. To open one in Sheets, find it on drive.google.com and choose Open with › Google Sheets.</div>}
      {done && (
        <div className="calendar-bar" role="status">
          <span>Saved to <strong className="path">{done}</strong></span>
          <button className="quiet" onClick={() => invoke("open_export_folder", { folder: done }).catch((e) => onError(String(e)))}>Open folder</button>
        </div>
      )}
    </section>
  );
}
