import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { hm, hours as twoDecimals, minutesOf, shortDay, usd } from "../hoursFormat";
import { PlusBig, ScreenHead, Sheet, spoken } from "./parts";

/** Add time by hand, for a shift that wasn't timed. */
export function LogSheet({ hours, today, onClose }) {
  const report = hours.report;
  const types = report?.task_types ?? [];
  const [values, setValues] = useState({ date: today, taskType: hours.timer?.last_task_type || types[0] || "", duration: "", notes: "" });
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const set = (next) => setValues((v) => ({ ...v, ...next }));
  const minutes = minutesOf(values.duration);

  async function save(event) {
    event.preventDefault();
    if (busy) return;
    setBusy(true);
    const result = await hours.change("add_time_entry", { details: values });
    setBusy(false);
    setError(result.error ?? "");
    if (!result.error) onClose();
  }

  return (
    <Sheet label="Log hours" onClose={onClose}>
      <form className="ph-sheet-form" onSubmit={save}>
        <h2>Log hours</h2>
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
            <input className="ph-input" inputMode="numeric" placeholder="2:30" required autoFocus value={values.duration}
              onChange={(e) => set({ duration: e.target.value })} />
          </label>
          <label className="ph-field">
            <span className="ph-label">Day</span>
            <input className="ph-input" type="date" required max="9999-12-31" value={values.date}
              onChange={(e) => set({ date: e.target.value })} />
          </label>
        </div>
        <span className="ph-muted ph-small" aria-live="polite">{minutes ? spoken(minutes) : " "}</span>
        <label className="ph-field">
          <span className="ph-label">Note <span className="ph-muted">(optional)</span></span>
          <input className="ph-input" value={values.notes} onChange={(e) => set({ notes: e.target.value })} />
        </label>
        {error && <div className="ph-form-error" role="alert">{error}</div>}
        <button className="ph-button primary wide" disabled={busy}>Save to hours</button>
      </form>
    </Sheet>
  );
}

/** This week against the goal, the pay cycle so far, and the time logged in it. */
export default function HoursScreen({ hours, onBack, onLog }) {
  const { report } = hours;
  const cycle = report?.cycles.find((c) => c.current);
  const [entries, setEntries] = useState(null);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!cycle) return undefined;
    let live = true;
    invoke("hours_cycle", { id: cycle.id })
      .then((detail) => live && (setEntries([...detail.entries].reverse()), setError("")))
      .catch((e) => live && setError(`Could not load this cycle. ${e}`));
    return () => { live = false; };
  }, [cycle?.id, report]);

  const week = report?.this_week;
  return (
    <main className="ph-screen">
      <ScreenHead title="Hours" onBack={onBack} />
      {week && (
        <section className="ph-tile" aria-labelledby="ph-week">
          <div className="ph-row">
            <h2 id="ph-week">This week</h2>
            <span className="ph-muted ph-small">{shortDay(week.start)} – {shortDay(week.end)}</span>
          </div>
          <span className="ph-figure">{twoDecimals(week.hours)} h <span className="ph-muted ph-small">of {twoDecimals(week.target)} h</span></span>
          <progress max={week.target || 1} value={Math.min(week.hours, week.target)} aria-label="Hours worked this week" />
          <span className={week.remaining <= 0 ? "ph-badge ok" : "ph-badge"}>{week.status}</span>
        </section>
      )}
      {cycle && (
        <section className="ph-tile" aria-labelledby="ph-cycle">
          <div className="ph-row">
            <h2 id="ph-cycle">Pay cycle</h2>
            <span className="ph-muted ph-small">{cycle.name}</span>
          </div>
          <div className="ph-row">
            <span className="ph-figure">{twoDecimals(cycle.hours)} h</span>
            <span className="ph-figure-side">{usd(cycle.expected_cents)} <span className="ph-muted ph-small">expected</span></span>
          </div>
        </section>
      )}
      {error && <div className="ph-form-error" role="alert">{error}</div>}
      {entries && (
        <section aria-labelledby="ph-entries">
          <h2 id="ph-entries" className="ph-section-title">Logged this cycle</h2>
          {entries.length === 0 ? <p className="ph-muted ph-empty">Nothing logged yet.</p> : (
            <ul className="ph-entries">
              {entries.map((e) => (
                <li key={e.id}>
                  <span className="ph-entry-day"><span className="ph-muted ph-small">{e.day}</span>{shortDay(e.date)}</span>
                  <span className="ph-entry-body">
                    <span>{e.task_type}</span>
                    {e.notes && <span className="ph-muted ph-small">{e.notes}</span>}
                  </span>
                  <span className="ph-entry-time">{hm(e.minutes)}</span>
                </li>
              ))}
            </ul>
          )}
          <p className="ph-muted ph-small ph-hint">Change or delete entries, rates and payments in Redflow on your PC.</p>
        </section>
      )}
      <div className="ph-foot">
        <button className="ph-button primary wide" onClick={onLog}><PlusBig />Log hours</button>
      </div>
    </main>
  );
}
