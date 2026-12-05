import { useState } from "react";
import HoursCycle, { Badge } from "./HoursCycle";
import HoursLogs from "./HoursLogs";
import ShiftTimer from "./ShiftTimer";
import { diffClass, hours, local, localName, shortDay, signedUsd, usd } from "./hoursFormat";

export const HOURS_TABS = ["Overview", "Cycle", "Week", "Stats", "Logs"];

function Kpis({ label, items }) {
  return (
    <dl className="summary hours-kpis" aria-label={label}>
      {items.map(([name, value, className, note]) => (
        <div key={name}>
          <dt>{name}</dt>
          <dd className={className}>{value}</dd>
          {note && <dd className="summary-note">{note}</dd>}
        </div>
      ))}
    </dl>
  );
}

function Overview({ report, today, onOpenCycle }) {
  const [all, setAll] = useState(false);
  const t = report.totals;
  const name = localName(report);
  const cycles = report.cycles;
  // Every cycle that has started, plus the next two.
  const shown = all ? cycles : cycles.slice(0, cycles.findLastIndex((c) => c.start <= today) + 3);

  return (
    <>
      <Kpis label="At a glance" items={[
        ["Total hours", hours(t.hours)],
        ["Expected", usd(t.expected_cents)],
        ["Received", usd(t.received_cents)],
        ["Difference", signedUsd(t.difference_cents), diffClass(t.difference_cents), "Paid cycles only"],
        ["Paid OK", t.paid_ok, "", t.over ? `${t.over} paid over` : ""],
        ["Short", t.short, t.short ? "loss" : ""],
        ["Awaiting pay", t.awaiting, t.awaiting ? "overdue" : ""],
      ]} />

      <section className="card wide" aria-labelledby="years-heading">
        <h2 id="years-heading">By year</h2>
        <div className="table-wrap">
          <table className="table">
            <thead>
              <tr><th>Year</th><th className="num">Cycles</th><th className="num">Hours</th><th className="num">Expected ($)</th>
                <th className="num">Received ($)</th><th className="num">Difference ($)</th><th className="num">Paid OK</th><th className="num">Short</th></tr>
            </thead>
            <tbody>
              {report.years.map((y) => (
                <tr key={y.year}>
                  <td>{y.year}</td><td className="num">{y.cycles}</td><td className="num">{hours(y.hours)}</td>
                  <td className="num">{usd(y.expected_cents)}</td><td className="num">{usd(y.received_cents)}</td>
                  <td className={`num ${diffClass(y.difference_cents)}`}>{signedUsd(y.difference_cents)}</td>
                  <td className="num">{y.paid_ok}</td><td className="num">{y.short}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <div className="muted">A cycle counts in the year it ends, so 24 Dec – 8 Jan belongs to the new year.</div>
      </section>

      <section className="card wide" aria-labelledby="cycles-heading">
        <div className="card-head">
          <h2 id="cycles-heading">Cycles</h2>
          <div className="muted">Open a cycle to log hours and payments.</div>
        </div>
        <div className="table-wrap">
          <table className="table cycles-table">
            <thead>
              <tr>
                <th>Cycle</th><th className="num">Rate</th><th className="num">Hours</th><th className="num">Expected ($)</th>
                <th className="num">Expected ({name})</th><th className="num">Received ($)</th><th className="num">Difference ($)</th>
                <th>Status</th><th>Paid on</th><th className="num">Cumul. hours</th><th className="num">Cumul. exp ($)</th>
                <th className="num">Cumul. exp ({name})</th><th className="num">Cumul. recv ($)</th>
              </tr>
            </thead>
            <tbody>
              {shown.map((c) => (
                <tr key={c.id} className={c.current ? "current" : ""} onClick={() => onOpenCycle(c.id)}>
                  <td><button className="link" onClick={(e) => { e.stopPropagation(); onOpenCycle(c.id); }}>{c.name}</button>
                    {c.current && <span className="tag set">Now</span>}</td>
                  <td className="num">{c.rate_cents ? usd(c.rate_cents) : "—"}</td>
                  <td className="num">{hours(c.hours)}</td>
                  <td className="num">{usd(c.expected_cents)}</td>
                  <td className="num">{local(c.expected_local)}</td>
                  <td className="num">{usd(c.received_cents)}</td>
                  <td className={`num ${diffClass(c.difference_cents)}`}>{signedUsd(c.difference_cents)}</td>
                  <td><Badge status={c.status} /></td>
                  <td>{c.date_paid ? shortDay(c.date_paid, true) : "—"}</td>
                  <td className="num">{hours(c.cumul_hours)}</td>
                  <td className="num">{usd(c.cumul_expected_cents)}</td>
                  <td className="num">{c.cumul_expected_local ? local(c.cumul_expected_local) : "—"}</td>
                  <td className="num">{usd(c.cumul_received_cents)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        {cycles.length > shown.length && (
          <button className="secondary show-all" onClick={() => setAll(true)}>Show all {cycles.length} cycles</button>
        )}
        {all && <button className="secondary show-all" onClick={() => setAll(false)}>Show fewer</button>}
      </section>
    </>
  );
}

/** This week's hours against the target. Also used on the Dashboard. */
export function WeekCard({ report, onOpen }) {
  const w = report.this_week;
  const done = w.remaining <= 0;
  return (
    <section className="card week-card" aria-labelledby="week-card-heading">
      <div className="card-head">
        <h2 id="week-card-heading">This week's hours</h2>
        <div className="muted">{shortDay(w.start)} – {shortDay(w.end)}</div>
      </div>
      <div className="week-card-body">
        <div className="week-card-figure"><strong>{hours(w.hours)}</strong> <span className="muted">of {hours(w.target)} h</span></div>
        <progress max={w.target} value={Math.min(w.hours, w.target)} aria-label="Hours worked this week" />
        <span className={done ? "badge ok" : "badge"}>{w.status}</span>
        {onOpen && <button className="quiet" onClick={onOpen}>Open Hours</button>}
      </div>
    </section>
  );
}

function WeekTracker({ report, change }) {
  const [target, setTarget] = useState(String(report.target_hours));
  const [error, setError] = useState("");
  const [saved, setSaved] = useState(false);

  async function save(event) {
    event.preventDefault();
    const result = await change("set_weekly_target", { hours: target });
    setError(result.error ?? "");
    setSaved(!result.error);
  }

  return (
    <>
      <WeekCard report={report} />
      <section className="card" aria-labelledby="target-heading">
        <h2 id="target-heading">Weekly target</h2>
        <form onSubmit={save} onChange={() => setSaved(false)}>
          <input aria-label="Weekly target in hours" inputMode="decimal" value={target} className="short-input"
            onChange={(e) => setTarget(e.target.value)} />
          <span className="form-unit muted">hours a week, Monday to Sunday</span>
          <button className="secondary">Save</button>
          {saved && <span className="form-unit muted" role="status">Saved.</span>}
        </form>
        {error && <div className="form-error" role="alert">{error}</div>}
      </section>
      <section className="card" aria-labelledby="weeks-heading">
        <div className="card-head">
          <h2 id="weeks-heading">Week by week</h2>
          <div className="muted">Counts every day Monday to Sunday, across cycles.</div>
        </div>
        <div className="table-wrap">
          <table className="table">
            <thead><tr><th>Week start</th><th>Week end</th><th className="num">Worked</th><th className="num">Target</th><th className="num">Remaining</th><th>Status</th></tr></thead>
            <tbody>
              {report.weeks.map((w) => (
                <tr key={w.start} className={w.start === report.this_week.start ? "current" : ""}>
                  <td>{shortDay(w.start, true)}</td><td>{shortDay(w.end, true)}</td>
                  <td className="num">{hours(w.hours)}</td><td className="num">{hours(w.target)}</td>
                  <td className={`num ${w.remaining < 0 ? "gain" : ""}`}>{hours(w.remaining)}</td>
                  <td>{w.status}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>
    </>
  );
}

const CHART_CYCLES = 12;

/** Short label under a bar: "9 Jul". */
const barLabel = (cycle) => shortDay(cycle.start);

/** Hours in each of the last cycles that have started, with the average of logged cycles as a line. */
function HoursChart({ report, today }) {
  const cycles = report.cycles.filter((c) => c.start <= today).slice(-CHART_CYCLES);
  const avg = report.stats.avg_hours;
  const top = Math.max(avg, ...cycles.map((c) => c.hours), 1) * 1.1;
  const pct = (h) => `${(h / top) * 100}%`;
  return (
    <section className="card wide" aria-labelledby="chart-heading">
      <div className="card-head">
        <h2 id="chart-heading">Hours per cycle</h2>
        <div className="muted">Last {cycles.length} {cycles.length === 1 ? "cycle" : "cycles"} · dashed line is the average ({hours(avg)} h)</div>
      </div>
      <div className="hours-chart" role="img" aria-label={`Hours per cycle, last ${cycles.length} cycles. Average ${hours(avg)} hours. Details in the table below the chart.`}>
        <div className="hours-chart-avg" style={{ bottom: `calc(var(--below) + ${avg / top} * var(--plot))` }} aria-hidden="true"><span>Avg {hours(avg)}</span></div>
        {cycles.map((c) => (
          <div key={c.id} className={`hours-chart-col${c.current ? " current" : ""}`} tabIndex={0}
            aria-label={`${c.name}: ${hours(c.hours)} hours, ${usd(c.expected_cents)} expected`}>
            <div className="hours-chart-plot">
              <div className="hours-chart-tip" role="tooltip">{c.name}<br />{hours(c.hours)} h · {usd(c.expected_cents)}</div>
              {c.hours > 0 && <span className="hours-chart-value">{Math.round(c.hours * 10) / 10}</span>}
              <div className="hours-chart-bar" style={{ height: pct(c.hours) }} />
            </div>
            <span className="hours-chart-label">{barLabel(c)}</span>
          </div>
        ))}
      </div>
      <table className="visually-hidden">
        <caption>Hours per cycle</caption>
        <thead><tr><th>Cycle</th><th>Hours</th><th>Expected</th></tr></thead>
        <tbody>{cycles.map((c) => <tr key={c.id}><td>{c.name}</td><td>{hours(c.hours)}</td><td>{usd(c.expected_cents)}</td></tr>)}</tbody>
      </table>
    </section>
  );
}

function Stats({ report, today }) {
  const s = report.stats;
  const name = localName(report);
  if (s.cycles_logged === 0) {
    return <section className="card"><div className="muted">Stats appear once a cycle has hours logged.</div></section>;
  }
  const trend = s.latest_vs_avg;
  return (
    <>
      <HoursChart report={report} today={today} />
      <section className="card wide" aria-labelledby="per-cycle-heading">
        <h2 id="per-cycle-heading">Per cycle</h2>
        <Kpis label="Per cycle averages" items={[
          ["Avg hours", hours(s.avg_hours)],
          ["Avg expected", usd(s.avg_expected_cents)],
          [`Avg expected (${name})`, local(s.avg_expected_local)],
          ["Fewest hours", hours(s.min_hours)],
          ["Most hours", hours(s.max_hours)],
          ["Cycles logged", s.cycles_logged],
        ]} />
        <div className="muted">Only cycles with hours count.</div>
      </section>
      <section className="card wide" aria-labelledby="per-month-heading">
        <h2 id="per-month-heading">Per month</h2>
        <Kpis label="Per month averages" items={[
          ["Avg hours a month", hours(s.month_hours)],
          ["Avg $ a month", usd(s.month_expected_cents)],
          [`Avg ${name} a month`, local(s.month_expected_local)],
        ]} />
        <div className="muted">Two cycles make a month.</div>
      </section>
      <section className="card wide" aria-labelledby="trend-heading">
        <h2 id="trend-heading">Trend</h2>
        <Kpis label="Trend" items={[
          ["Latest cycle hours", hours(s.latest_hours), "", s.latest_cycle],
          ["Against the average", `${trend >= 0 ? "+" : "−"}${hours(Math.abs(trend))} h`, trend > 0 ? "gain" : trend < 0 ? "loss" : "",
            trend >= 0 ? "At or above average" : "Below average"],
          ["Cycles logged", s.cycles_logged],
          ["Cycles remaining", s.cycles_remaining, "", "Including the current one"],
        ]} />
      </section>
    </>
  );
}

export default function HoursPage({ hours: data, today, tab, cycleId, onTab, onOpenCycle }) {
  const { report } = data;
  if (!report) return <section className="card"><div className="muted">Loading your hours…</div></section>;

  return (
    <>
      <ShiftTimer hours={data} />
      <div className="modes hours-tabs" role="group" aria-label="Hours section">
        {HOURS_TABS.map((name) => (
          <button key={name} className="quiet" aria-pressed={tab === name} onClick={() => onTab(name)}>{name}</button>
        ))}
      </div>
      {tab === "Overview" && <Overview report={report} today={today} onOpenCycle={onOpenCycle} />}
      {tab === "Cycle" && <HoursCycle hours={data} today={today} cycleId={cycleId} onCycle={onOpenCycle} />}
      {tab === "Week" && <WeekTracker key={report.target_hours} report={report} change={data.change} />}
      {tab === "Stats" && <Stats report={report} today={today} />}
      {tab === "Logs" && <HoursLogs hours={data} />}
    </>
  );
}
