import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { usualType } from "../HoursCycle";
import { hm, hours as twoDecimals, local, minutesOf, shortDay, signedUsd, usd } from "../hoursFormat";
import { FormSheet } from "./forms";
import { PlusBig, ScreenHead, spoken } from "./parts";

const dollars = (cents) => (cents == null ? "" : (cents / 100).toFixed(2));

/** A word for how a payment compares, with its color: never color alone. */
export function PayBadge({ status }) {
  const kind = { Match: "ok", "Paid OK": "ok", Over: "ok", Under: "bad", Short: "bad", Awaiting: "wait" }[status] ?? "";
  return <span className={`ph-badge ${kind}`}>{status === "Awaiting" ? "Awaiting pay" : status}</span>;
}

/** The fields of a time entry, with the kinds of shift as round choices. */
function entryFields(types, minutes) {
  return [
    { key: "taskType", label: "What was it?", chips: types.map((t) => [t, t]) },
    { key: "duration", label: "Time (h:mm)", placeholder: "2:30", required: true, hint: minutes ? spoken(minutes) : " " },
    { key: "date", label: "Day", type: "date", required: true },
    { key: "notes", label: "Note (optional)" },
  ];
}

/** Add time by hand, or change an entry that was already logged. */
export function EntrySheet({ hours, entry, day, onClose }) {
  const { report, change } = hours;
  const types = entry && !report.task_types.includes(entry.task_type) ? [...report.task_types, entry.task_type] : report.task_types;
  const initial = entry
    ? { date: entry.date, taskType: entry.task_type, duration: hm(entry.minutes), notes: entry.notes }
    : { date: day, taskType: hours.timer?.last_task_type || usualType(report.task_types), duration: "", notes: "" };
  return (
    <FormSheet title={entry ? `${entry.task_type}, ${shortDay(entry.date)}` : "Log hours"} initial={initial}
      fields={(v) => entryFields(types, minutesOf(v.duration))} saveLabel={entry ? "Save" : "Save to hours"} onClose={onClose}
      onSave={(details) => change(entry ? "update_time_entry" : "add_time_entry", entry ? { id: entry.id, details } : { details })}
      deleteQuestion={entry && `Delete ${hm(entry.minutes)} of ${entry.task_type} on ${shortDay(entry.date)}? This can't be undone.`}
      onDelete={entry && (async () => !(await change("delete_time_entry", { id: entry.id })).error)} />
  );
}

/** The latest cycle before `index` that sets `field` itself. */
function setBefore(cycles, index, field) {
  for (let i = index - 1; i >= 0; i--) if (cycles[i][field]) return cycles[i];
  return null;
}

function RatesSheet({ hours, index, onClose }) {
  const { report, change } = hours;
  const cycle = report.cycles[index];
  const rateFrom = setBefore(report.cycles, index, "rate_set_here");
  const localFrom = setBefore(report.cycles, index, "local_set_here");
  const from = (here, before) => (here ? "Set on this cycle, and used by later cycles until one sets its own."
    : before ? `Empty: uses ${before.name}'s.` : "Not set yet.");
  return (
    <FormSheet title={`Rates for ${cycle.name}`} onClose={onClose}
      initial={{ rate: cycle.rate_set_here ? dollars(cycle.rate_cents) : "", localRate: cycle.local_set_here ? String(cycle.local_rate) : "",
        paid: cycle.date_paid ?? "" }}
      fields={[
        { key: "rate", label: "Rate ($ an hour)", decimal: true, placeholder: rateFrom ? dollars(cycle.rate_cents) : "0.00",
          hint: from(cycle.rate_set_here, rateFrom) },
        { key: "localRate", label: `Local rate (${report.local_name || "local"} per $1)`, decimal: true,
          placeholder: cycle.local_rate != null ? String(cycle.local_rate) : "Optional", hint: from(cycle.local_set_here, localFrom) },
        { key: "paid", label: "Date paid", type: "date", hint: "Leave empty until it's paid." },
      ]}
      onSave={async (v) => {
        const rates = await change("set_cycle_rates", { id: cycle.id, rate: v.rate.trim() || null, localRate: v.localRate.trim() || null });
        return rates.error ? rates : change("set_cycle_paid_date", { id: cycle.id, day: v.paid || null });
      }} />
  );
}

function ReceivedSheet({ hours, cycle, line, onClose }) {
  return (
    <FormSheet title={`Paid for ${line.task_type}`} onClose={onClose} initial={{ amount: dollars(line.received_cents) }}
      fields={[{ key: "amount", label: `Received ($). Expected ${usd(line.expected_cents)}.`, decimal: true, placeholder: "0.00",
        hint: "Leave empty if nothing was paid for it yet." }]}
      onSave={(v) => hours.change("set_received", { cycleId: cycle.id, taskType: line.task_type, amount: v.amount.trim() || null })} />
  );
}

/** This week against the goal, then one pay cycle at a time: its rates, the time logged and what was paid. */
export default function HoursScreen({ hours, today, screen, open, replace, onBack }) {
  const { report } = hours;
  const cycles = report?.cycles ?? [];
  const found = cycles.findIndex((c) => (screen.cycle == null ? c.current : c.id === screen.cycle));
  const index = found >= 0 ? found : Math.max(0, cycles.findIndex((c) => c.current));
  const cycle = cycles[index];
  const [detail, setDetail] = useState(null);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!cycle) return undefined;
    let live = true;
    invoke("hours_cycle", { id: cycle.id })
      .then((d) => live && (setDetail(d), setError("")))
      .catch((e) => live && setError(`Could not load this cycle. ${e}`));
    return () => { live = false; };
  }, [cycle?.id, report]);

  if (!report) return <main className="ph-screen"><ScreenHead title="Hours" onBack={onBack} /></main>;
  const sheet = (next) => open({ ...screen, cycle: cycle?.id, sheet: next });
  const goCycle = (i) => { setDetail(null); replace({ ...screen, cycle: cycles[i].id }); };
  const week = report.this_week;
  const entries = detail ? [...detail.entries].reverse() : [];
  const firstDay = cycle && today >= cycle.start && today <= cycle.end ? today : cycle?.start ?? today;
  const kind = screen.sheet?.kind;

  return (
    <main className="ph-screen">
      <ScreenHead title="Hours" onBack={onBack} />
      <section className="ph-tile" aria-labelledby="ph-week">
        <div className="ph-row">
          <h2 id="ph-week">This week</h2>
          <span className="ph-muted ph-small">{shortDay(week.start)} – {shortDay(week.end)}</span>
        </div>
        <span className="ph-figure">{twoDecimals(week.hours)} h <span className="ph-muted ph-small">of {twoDecimals(week.target)} h</span></span>
        <progress max={week.target || 1} value={Math.min(week.hours, week.target)} aria-label="Hours worked this week" />
        <span className={week.remaining <= 0 ? "ph-badge ok" : "ph-badge"}>{week.status}</span>
      </section>

      {cycle && (
        <section className="ph-tile" aria-labelledby="ph-cycle">
          <div className="ph-cycle-bar">
            <button className="ph-icon-button" aria-label="Previous cycle" disabled={index === 0} onClick={() => goCycle(index - 1)}>‹</button>
            <h2 id="ph-cycle">{cycle.name}{cycle.current ? " · now" : ""}</h2>
            <button className="ph-icon-button" aria-label="Next cycle" disabled={index === cycles.length - 1} onClick={() => goCycle(index + 1)}>›</button>
          </div>
          <div className="ph-row">
            <span className="ph-figure">{twoDecimals(cycle.hours)} h</span>
            <span className="ph-figure-side">{usd(cycle.expected_cents)} <span className="ph-muted ph-small">expected</span></span>
          </div>
          <div className="ph-row">
            <PayBadge status={cycle.status} />
            {cycle.expected_local != null && <span className="ph-muted ph-small">≈ {local(cycle.expected_local)} {report.local_name || "local"}</span>}
          </div>
          <button className="ph-list-button" onClick={() => sheet({ kind: "rates" })}>
            <span>Rates and date paid</span>
            <span className="ph-muted">{usd(cycle.rate_cents)}/h{cycle.date_paid ? ` · paid ${shortDay(cycle.date_paid)}` : ""} ›</span>
          </button>
        </section>
      )}
      {error && <div className="ph-form-error" role="alert">{error}</div>}

      {detail && (
        <section aria-labelledby="ph-entries">
          <h2 id="ph-entries" className="ph-section-title">Logged · {entries.length}</h2>
          {entries.length === 0 ? <p className="ph-muted ph-empty">Nothing logged in this cycle yet.</p> : (
            <ul className="ph-entries">
              {entries.map((e) => (
                <li key={e.id}>
                  <button className="ph-entry" onClick={() => sheet({ kind: "entry", id: e.id })}>
                    <span className="ph-entry-day"><span className="ph-muted ph-small">{e.day}</span>{shortDay(e.date)}</span>
                    <span className="ph-entry-body">
                      <span>{e.task_type}</span>
                      {e.notes && <span className="ph-muted ph-small ph-clip">{e.notes}</span>}
                    </span>
                    <span className="ph-entry-time">{hm(e.minutes)}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </section>
      )}

      {detail && (
        <section aria-labelledby="ph-paid">
          <h2 id="ph-paid" className="ph-section-title">Paid</h2>
          <ul className="ph-entries">
            {detail.tasks.map((t) => (
              <li key={t.task_type}>
                <button className={t.minutes === 0 && t.received_cents == null ? "ph-entry quiet" : "ph-entry"}
                  onClick={() => sheet({ kind: "received", type: t.task_type })}>
                  <span className="ph-entry-body">
                    <span>{t.task_type}</span>
                    <span className="ph-muted ph-small">
                      Expected {usd(t.expected_cents)}
                      {t.received_cents != null && ` · got ${usd(t.received_cents)}`}
                      {t.difference_cents ? ` (${signedUsd(t.difference_cents)})` : ""}
                    </span>
                  </span>
                  {(t.minutes > 0 || t.received_cents != null) && <PayBadge status={t.result} />}
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}

      <section aria-label="More about hours" className="ph-links">
        <button className="ph-list-button" onClick={() => open({ name: "rate-changes" })}><span>Rate changes</span><span className="ph-muted">{hours.rateChanges.length} ›</span></button>
        <button className="ph-list-button" onClick={() => open({ name: "pay-issues" })}><span>Payment issues</span><span className="ph-muted">{hours.issues.filter((i) => i.status !== "Resolved").length} open ›</span></button>
        <button className="ph-list-button" onClick={() => open({ name: "kinds" })}><span>Shift LOBs</span><span className="ph-muted">{report.task_types.length} ›</span></button>
      </section>

      <div className="ph-foot">
        <button className="ph-button primary wide" onClick={() => sheet({ kind: "new-entry" })}><PlusBig />Log hours</button>
      </div>

      {kind === "new-entry" && <EntrySheet hours={hours} day={firstDay} onClose={onBack} />}
      {kind === "entry" && entries.some((e) => e.id === screen.sheet.id) && (
        <EntrySheet hours={hours} entry={entries.find((e) => e.id === screen.sheet.id)} onClose={onBack} />
      )}
      {kind === "rates" && cycle && <RatesSheet key={cycle.id} hours={hours} index={index} onClose={onBack} />}
      {kind === "received" && detail?.tasks.some((t) => t.task_type === screen.sheet.type) && (
        <ReceivedSheet hours={hours} cycle={cycle} line={detail.tasks.find((t) => t.task_type === screen.sheet.type)} onClose={onBack} />
      )}
    </main>
  );
}
