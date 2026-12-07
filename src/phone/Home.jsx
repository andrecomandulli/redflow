import { useEffect, useState } from "react";
import { SettingsIcon } from "../icons";
import { hours as twoDecimals } from "../hoursFormat";
import { noteName } from "../NotesPage";
import { PlusBig, StopIcon, clock, timeOf } from "./parts";
import { EventsTile } from "./CalendarScreens";

function greeting(now) {
  const hour = now.getHours();
  if (hour < 12) return "Good morning";
  if (hour < 18) return "Good afternoon";
  return "Good evening";
}

/** 12.5 rather than 12.50 on the tiles. */
const short = (value) => String(Number(twoDecimals(value).replace(/,/g, "")));

/** Start a shift, or watch the running one and stop it. Once stopped, the Shift ended sheet takes over. */
function ShiftTile({ hours }) {
  const { timer: status, report, change } = hours;
  const [picked, setPicked] = useState(null);
  const [now, setNow] = useState(Date.now());
  const [error, setError] = useState("");
  const timer = status?.timer;

  useEffect(() => {
    if (!timer?.running) return undefined;
    setNow(Date.now());
    const tick = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(tick);
  }, [timer?.running]);

  if (!status || !report) return <section className="ph-tile ph-shift" aria-label="Shift" />;
  const type = report.task_types.includes(picked) ? picked : status.last_task_type;

  async function run(command, args) {
    const result = await change(command, args);
    setError(result.error ?? "");
  }

  if (timer?.running) {
    return (
      <section className="ph-tile ph-shift on" aria-label="Shift">
        <div className="ph-row">
          <span className="ph-shift-state"><span className="ph-dot" aria-hidden="true" />On a shift · {timer.task_type}</span>
          <span className="ph-muted ph-small">since {timeOf(timer.started_ms)}</span>
        </div>
        <strong className="ph-clock" role="timer" aria-live="off">{clock(now - timer.started_ms)}</strong>
        <button className="ph-button primary" onClick={() => run("stop_timer")}><StopIcon />Stop shift</button>
        {error && <div className="ph-form-error" role="alert">{error}</div>}
      </section>
    );
  }

  return (
    <section className="ph-tile ph-shift" aria-label="Shift">
      <div className="ph-row">
        <span className="ph-shift-state idle">{timer ? "Shift ended" : "Not on a shift"}</span>
      </div>
      <label className="ph-select-label">
        <span className="ph-muted ph-small">Shift LOB</span>
        <select className="ph-select" value={type} disabled={Boolean(timer)} onChange={(e) => setPicked(e.target.value)}>
          {report.task_types.map((t) => <option key={t}>{t}</option>)}
        </select>
      </label>
      <button className="ph-button primary" disabled={Boolean(timer)} onClick={() => run("start_timer", { taskType: type })}>
        <svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" focusable="false"><path d="M7 4v16l13-8z" /></svg>
        Start shift
      </button>
      {error && <div className="ph-form-error" role="alert">{error}</div>}
    </section>
  );
}

function TodayTile({ forToday, actions, loaded, onOpen }) {
  const open = forToday.filter((t) => !t.done);
  const shown = open.slice(0, 3);
  return (
    <section className="ph-tile" aria-labelledby="ph-today">
      <button className="ph-tile-head" onClick={onOpen}>
        <h2 id="ph-today">Today</h2>
        <span className="ph-muted">{loaded ? (open.length ? `${open.length} left` : "All done") : ""} ›</span>
      </button>
      {shown.length > 0 && (
        <ul className="ph-mini-list">
          {shown.map((task) => (
            <li key={task.id}>
              <label>
                <input type="checkbox" checked={task.done} onChange={() => actions.toggle(task)} />
                <span>{task.title}</span>
              </label>
            </li>
          ))}
        </ul>
      )}
      {open.length > shown.length && (
        <button className="ph-link" onClick={onOpen}>+ {open.length - shown.length} more</button>
      )}
      {loaded && forToday.length === 0 && <p className="ph-muted ph-empty">Nothing planned for today.</p>}
    </section>
  );
}

export default function Home({ now, name, notes, hours, calendar, forToday, actions, loaded, onOpen, onAdd }) {
  const week = hours.report?.this_week;
  const latest = notes[0];
  return (
    <main className="ph-screen ph-home">
      <div className="ph-home-head">
        <div>
          <div className="ph-muted">{now.toLocaleDateString("en-US", { weekday: "long", month: "long", day: "numeric" })}</div>
          <h1>{greeting(now)}{name ? `, ${name}` : ""}</h1>
        </div>
        <button className="ph-round" aria-label="Settings" onClick={() => onOpen("settings")}><SettingsIcon /></button>
      </div>

      <ShiftTile hours={hours} />
      <TodayTile forToday={forToday} actions={actions} loaded={loaded} onOpen={() => onOpen("tasks")} />
      <EventsTile calendar={calendar} now={now} onOpen={() => onOpen("calendar")} />

      <div className="ph-pair">
        <button className="ph-tile ph-small-tile" onClick={() => onOpen("hours")}>
          <span className="ph-muted">This week</span>
          <span className="ph-figure">{week ? `${short(week.hours)} h` : "–"}</span>
          {week && (
            <>
              <progress max={week.target || 1} value={Math.min(week.hours, week.target)} aria-label="Hours worked this week" />
              <span className="ph-muted ph-small">of {short(week.target)} h goal</span>
            </>
          )}
        </button>
        <button className="ph-tile ph-small-tile" onClick={() => onOpen("notes")}>
          <span className="ph-muted">Notes</span>
          {latest ? (
            <>
              <span className="ph-note-name">{noteName(latest)}</span>
              <span className="ph-muted ph-small ph-clip">{latest.body.trim().split("\n")[0]}</span>
            </>
          ) : <span className="ph-muted ph-small">No notes yet</span>}
          <span className="ph-muted ph-small ph-bottom">{notes.length} {notes.length === 1 ? "note" : "notes"}</span>
        </button>
      </div>

      <button className="ph-button wide quiet-fill ph-add" onClick={onAdd}><PlusBig />Add a task</button>
    </main>
  );
}
