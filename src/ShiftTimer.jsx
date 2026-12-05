import { useEffect, useState } from "react";
import { EntryForm } from "./HoursCycle";
import { hm } from "./hoursFormat";

/** "1:23:45" since a start time. */
function clock(ms) {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  const two = (n) => String(n).padStart(2, "0");
  return `${Math.floor(seconds / 3600)}:${two(Math.floor(seconds / 60) % 60)}:${two(seconds % 60)}`;
}

/** Start a shift, watch it run, stop it, then check the entry before it goes into the daily log. */
export default function ShiftTimer({ hours: data }) {
  const { timer: status, report, change } = data;
  const [taskType, setTaskType] = useState(null);
  const [now, setNow] = useState(Date.now());
  const [error, setError] = useState("");
  const [confirmDiscard, setConfirmDiscard] = useState(false);
  const timer = status?.timer;

  useEffect(() => {
    if (!timer?.running) return undefined;
    const tick = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(tick);
  }, [timer?.running]);

  if (!status || !report) return null;
  // A pick that was since renamed or removed falls back to the last one used.
  const picked = report.task_types.includes(taskType) ? taskType : status.last_task_type;

  async function run(command, args) {
    const result = await change(command, args);
    setError(result.error ?? "");
    setConfirmDiscard(false);
    return result;
  }

  if (!timer) {
    return (
      <section className="card shift" aria-label="Shift timer">
        <div className="shift-line">
          <span className="shift-dot" aria-hidden="true" />
          <span className="muted">Not on a shift</span>
          <select aria-label="Task type for the shift" value={picked} onChange={(e) => setTaskType(e.target.value)}>
            {report.task_types.map((t) => <option key={t}>{t}</option>)}
          </select>
          <button className="primary shift-start" onClick={() => run("start_timer", { taskType: picked })}>Start shift</button>
        </div>
        {error && <div className="form-error" role="alert">{error}</div>}
      </section>
    );
  }

  if (timer.running) {
    return (
      <section className="card shift running" aria-label="Shift timer">
        <div className="shift-line">
          <span className="shift-dot on" aria-hidden="true" />
          <span>On shift · {timer.task_type}</span>
          <strong className="shift-clock" role="timer" aria-live="off">{clock(now - timer.started_ms)}</strong>
          <span className="muted">since {new Date(timer.started_ms).toLocaleTimeString("en-US", { hour: "numeric", minute: "2-digit" })}</span>
          <button className="secondary" onClick={() => run("stop_timer")}>Stop</button>
        </div>
        {error && <div className="form-error" role="alert">{error}</div>}
      </section>
    );
  }

  return (
    <section className="card shift" aria-labelledby="shift-review-heading">
      <div className="card-head">
        <h2 id="shift-review-heading">Check your shift</h2>
        <div className="muted">Change anything, then save it to the daily log.</div>
      </div>
      <EntryForm
        key={timer.stopped_ms}
        initial={{ date: timer.date, taskType: timer.task_type, duration: hm(timer.minutes), notes: "" }}
        taskTypes={report.task_types}
        rateCents={report.cycles.find((c) => c.start <= timer.date && timer.date <= c.end)?.rate_cents ?? 0}
        submitLabel="Save"
        onSave={async (details) => {
          const saved = await change("add_time_entry", { details });
          if (saved.error) return saved;
          return run("clear_timer");
        }}
      />
      <div className="shift-line">
        <button className="quiet" onClick={() => run("resume_timer")}>Resume shift</button>
        {confirmDiscard ? (
          <>
            <span className="muted">Throw this shift away?</span>
            <button className="quiet danger" onClick={() => run("clear_timer")}>Discard</button>
            <button className="quiet" autoFocus onClick={() => setConfirmDiscard(false)}>Keep it</button>
          </>
        ) : <button className="quiet" onClick={() => setConfirmDiscard(true)}>Discard…</button>}
      </div>
      {error && <div className="form-error" role="alert">{error}</div>}
    </section>
  );
}
