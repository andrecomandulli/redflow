import { useState } from "react";
import { addDays } from "./calendar";
import { dateOf, weekStart } from "./week";

const CHART_HEIGHT = 120;

/** The days of this week and last week's total, from counts of finished tasks per day. */
export function weekTotals(counts, today) {
  const start = weekStart(today);
  const countOn = (day) => counts.find((c) => c.day === day)?.count ?? 0;
  const days = Array.from({ length: 7 }, (_, i) => addDays(start, i)).map((day) => ({ day, count: countOn(day) }));
  const lastWeek = Array.from({ length: 7 }, (_, i) => countOn(addDays(start, i - 7)));
  return {
    days,
    total: days.reduce((sum, d) => sum + d.count, 0),
    lastTotal: lastWeek.reduce((sum, n) => sum + n, 0),
  };
}

const longDay = (day) => dateOf(day).toLocaleDateString("en-US", { weekday: "long", month: "short", day: "numeric" });
const tasks = (n) => `${n} ${n === 1 ? "task" : "tasks"}`;

/** Tasks finished on each day of this week, as bars. */
export default function WeekChart({ week, today }) {
  const [hovered, setHovered] = useState(null);
  // A small scale keeps one finished task from filling the whole height.
  const top = Math.max(4, ...week.days.map((d) => d.count));

  return (
    <section className="card" aria-labelledby="week-chart-heading">
      <div className="card-head">
        <h2 id="week-chart-heading">Finished this week</h2>
        <div className="muted">{tasks(week.total)}, last week {week.lastTotal}</div>
      </div>
      <div className="week-chart" aria-hidden="true" style={{ "--chart": `${CHART_HEIGHT}px` }}>
        {week.days.map((d) => {
          const future = d.day > today;
          return (
            <div key={d.day} className="week-chart-day" onMouseEnter={() => setHovered(d.day)} onMouseLeave={() => setHovered(null)}>
              <div className="week-chart-plot">
                {hovered === d.day && !future && (
                  <div className="week-chart-tip">{longDay(d.day)}: {tasks(d.count)}</div>
                )}
                {d.day === today && hovered !== d.day && <span className="week-chart-value">{d.count}</span>}
                {d.count > 0 && <div className="week-chart-bar" style={{ height: (d.count / top) * CHART_HEIGHT }} />}
              </div>
              <span className={d.day === today ? "week-chart-label today" : "week-chart-label"}>
                {dateOf(d.day).toLocaleDateString("en-US", { weekday: "short" })}
              </span>
            </div>
          );
        })}
      </div>
      <table className="visually-hidden">
        <caption>Tasks finished each day this week</caption>
        <tbody>
          {week.days.filter((d) => d.day <= today).map((d) => (
            <tr key={d.day}><th scope="row">{longDay(d.day)}</th><td>{d.count}</td></tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}
