import { createPortal } from "react-dom";
import { hm, hours, local, shortDay, signedUsd, usd } from "./hoursFormat";

/**
 * A plain summary of one cycle, shown only when printing or saving as PDF. It sits outside the
 * app's own element, so printing can hide the whole app and leave no blank pages.
 */
export default function CyclePrint(props) {
  return createPortal(<Summary {...props} />, document.body);
}

function Summary({ cycle, detail, localLabel, today }) {
  const logged = detail.tasks.filter((t) => t.minutes > 0 || t.received_cents != null);
  const hasLocal = cycle.local_rate != null;
  return (
    <div className="print-area" aria-hidden="true">
      <h1>Hours and pay: {cycle.name}</h1>
      <p>
        Rate ${(cycle.rate_cents / 100).toFixed(2)}/hr
        {hasLocal && ` · ${cycle.local_rate} ${localLabel} per $1`}
        {` · Status: ${cycle.status}`}
        {cycle.date_paid && ` · Paid ${shortDay(cycle.date_paid, true)}`}
      </p>
      <p>
        {hours(cycle.hours)} hours · Expected {usd(cycle.expected_cents)}
        {hasLocal && ` (${local(cycle.expected_local)} ${localLabel})`}
        {cycle.received_cents != null && ` · Received ${usd(cycle.received_cents)} · Difference ${signedUsd(cycle.difference_cents)}`}
      </p>

      <h2>Daily log</h2>
      {detail.entries.length === 0 ? <p>No hours logged.</p> : (
        <table>
          <thead><tr><th>Date</th><th>Day</th><th>Task type</th><th>Time</th><th>Hours</th><th>Expected ($)</th>{hasLocal && <th>Expected ({localLabel})</th>}<th>Notes</th></tr></thead>
          <tbody>
            {detail.entries.map((e) => (
              <tr key={e.id}>
                <td>{shortDay(e.date, true)}</td><td>{e.day}</td><td>{e.task_type}</td><td>{hm(e.minutes)}</td>
                <td>{hours(e.hours)}</td><td>{usd(e.expected_cents)}</td>{hasLocal && <td>{local(e.expected_local)}</td>}<td>{e.notes}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}

      <h2>By task type and payment</h2>
      <table>
        <thead><tr><th>Task type</th><th>Hours</th><th>Expected ($)</th><th>Received ($)</th><th>Difference ($)</th><th>Result</th></tr></thead>
        <tbody>
          {logged.map((t) => (
            <tr key={t.task_type}>
              <td>{t.task_type}</td><td>{hours(t.hours)}</td><td>{usd(t.expected_cents)}</td>
              <td>{usd(t.received_cents)}</td><td>{signedUsd(t.difference_cents)}</td><td>{t.result}</td>
            </tr>
          ))}
        </tbody>
        <tfoot>
          <tr>
            <th>Total</th><td>{hours(cycle.hours)}</td><td>{usd(cycle.expected_cents)}</td>
            <td>{usd(cycle.received_cents)}</td><td>{signedUsd(cycle.difference_cents)}</td><td>{cycle.status}</td>
          </tr>
        </tfoot>
      </table>
      <p className="print-foot">Made with Redflow on {shortDay(today, true)}.</p>
    </div>
  );
}
