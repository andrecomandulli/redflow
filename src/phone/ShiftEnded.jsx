import { useState } from "react";
import { hm, minutesOf } from "../hoursFormat";
import { Sheet, spoken, timeOf } from "./parts";

function Review({ timer, report, change }) {
  const [values, setValues] = useState({ date: timer.date, taskType: timer.task_type, duration: hm(timer.minutes), notes: "" });
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const set = (next) => setValues((v) => ({ ...v, ...next }));
  const minutes = minutesOf(values.duration);
  const types = report.task_types.includes(timer.task_type) ? report.task_types : [...report.task_types, timer.task_type];

  async function run(command, args) {
    if (busy) return;
    setBusy(true);
    const result = await change(command, args);
    setBusy(false);
    setError(result.error ?? "");
    return result;
  }

  async function save(event) {
    event.preventDefault();
    const saved = await run("add_time_entry", { details: values });
    if (saved && !saved.error) await run("clear_timer");
  }

  return (
    <form className="ph-sheet-form" onSubmit={save}>
      <div className="ph-ended">
        <h2 className="ph-muted">Shift ended</h2>
        <strong className="ph-big">{minutes ? spoken(minutes) : "–"}</strong>
        <span className="ph-muted">{timeOf(timer.started_ms)} – {timeOf(timer.stopped_ms)}</span>
      </div>
      <div className="ph-field">
        <span className="ph-label">What was it?</span>
        <div className="ph-chips" role="group" aria-label="Kind of shift">
          {types.map((t) => (
            <button key={t} type="button" className={values.taskType === t ? "ph-chip strong" : "ph-chip"}
              aria-pressed={values.taskType === t} onClick={() => set({ taskType: t })}>{t}</button>
          ))}
        </div>
      </div>
      <div className="ph-pair-fields">
        <label className="ph-field">
          <span className="ph-label">Time (h:mm)</span>
          <input className="ph-input" inputMode="numeric" required value={values.duration}
            onChange={(e) => set({ duration: e.target.value })} />
        </label>
        <label className="ph-field">
          <span className="ph-label">Day</span>
          <input className="ph-input" type="date" required max="9999-12-31" value={values.date}
            onChange={(e) => set({ date: e.target.value })} />
        </label>
      </div>
      <label className="ph-field">
        <span className="ph-label">Note <span className="ph-muted">(optional)</span></span>
        <input className="ph-input" placeholder="Anything to remember about this shift" value={values.notes}
          onChange={(e) => set({ notes: e.target.value })} />
      </label>
      {error && <div className="ph-form-error" role="alert">{error}</div>}
      <button className="ph-button primary wide" disabled={busy}>Save to hours</button>
      {confirm ? (
        <div className="ph-confirm" role="group" aria-label="Throw this shift away?">
          <span>Throw this shift away? It won't be saved.</span>
          <div className="ph-pair-buttons">
            <button type="button" className="ph-button danger" onClick={() => run("clear_timer")}>Discard</button>
            <button type="button" className="ph-button quiet-fill" autoFocus onClick={() => setConfirm(false)}>Keep it</button>
          </div>
        </div>
      ) : (
        <div className="ph-pair-buttons">
          <button type="button" className="ph-button quiet-fill" disabled={busy} onClick={() => run("resume_timer")}>Keep going</button>
          <button type="button" className="ph-button outline danger-text" onClick={() => setConfirm(true)}>Discard…</button>
        </div>
      )}
    </form>
  );
}

/** After Stop: check the shift, then save it to the hours log, keep going, or throw it away. */
export default function ShiftEnded({ hours }) {
  const timer = hours.timer?.timer;
  if (!timer || timer.running || !hours.report) return null;
  return (
    <Sheet label="Shift ended">
      <Review key={timer.stopped_ms} timer={timer} report={hours.report} change={hours.change} />
    </Sheet>
  );
}
