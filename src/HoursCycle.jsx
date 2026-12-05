import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { diffClass, hm, hours, local, minutesOf, shortDay, signedUsd, usd, weekdayOf } from "./hoursFormat";
import { ConfirmDelete, RowButtons, useRowMode } from "./rows";
import CyclePrint from "./CyclePrint";

/** Opens the print window with only this cycle's summary; "Save as PDF" is one of its printers. */
function printCycle(name) {
  const title = document.title;
  document.title = `Redflow hours ${name}`;
  window.print();
  document.title = title;
}

/** A coloured word for how a payment compares, never colour alone. */
export function Badge({ status }) {
  const kind = { Match: "ok", "Paid OK": "ok", Over: "gain", Under: "loss", Short: "loss", Awaiting: "wait" }[status] ?? "";
  const word = status === "Awaiting" ? "Awaiting pay" : status;
  return <span className={`badge ${kind}`}>{word}</span>;
}

// Real currencies only: the rates service also lists crypto coins.
const ISO_CODES = new Set(Intl.supportedValuesOf?.("currency") ?? []);
const COMMON = ["USD", "EUR", "GBP", "PHP", "CAD", "AUD", "INR", "MXN", "BRL", "ZAR", "NGN", "KES", "JPY"];
const REFRESH_EVERY = 5 * 60 * 1000;

/** Today's rate between two picked currencies, and this cycle's pay converted at it. */
function ExchangeRate({ report, change, expectedCents, receivedCents }) {
  const [from, setFrom] = useState(report.fx_from);
  const [to, setTo] = useState(report.fx_to);
  const [rate, setRate] = useState(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  async function load(fresh = false) {
    setBusy(true);
    try {
      setRate(await invoke("exchange_rate", { from, to, fresh }));
      setError("");
    } catch (e) {
      setError(String(e));
    }
    setBusy(false);
  }

  useEffect(() => {
    load();
    const timer = setInterval(() => load(), REFRESH_EVERY);
    return () => clearInterval(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [from, to]);

  function pick(nextFrom, nextTo) {
    setFrom(nextFrom);
    setTo(nextTo);
    change("set_exchange_pair", { from: nextFrom, to: nextTo });
  }

  const known = rate?.codes.filter((c) => ISO_CODES.size === 0 || ISO_CODES.has(c)) ?? [];
  const codes = [...new Set([...COMMON, ...known, from, to])].sort();
  const options = codes.map((c) => <option key={c}>{c}</option>);
  const fmt = (n, digits = 2) => n.toLocaleString("en-US", { minimumFractionDigits: digits, maximumFractionDigits: digits });
  const at = rate && new Date(rate.fetched_at).toLocaleTimeString("en-US", { hour: "numeric", minute: "2-digit" });
  const convert = (cents) => (rate?.usd_rate == null ? null : (cents / 100) * rate.usd_rate);

  return (
    <div className="fx" aria-label="Today's exchange rate">
      <div className="fx-line">
        <span className="muted">Today's rate</span>
        <select aria-label="From currency" value={from} onChange={(e) => pick(e.target.value, to)}>{options}</select>
        <button type="button" className="quiet" aria-label="Swap currencies" onClick={() => pick(to, from)}>⇄</button>
        <select aria-label="To currency" value={to} onChange={(e) => pick(from, e.target.value)}>{options}</select>
        {rate && rate.from === from && rate.to === to && (
          <strong className="fx-rate">1 {from} = {fmt(rate.rate, rate.rate < 10 ? 4 : 2)} {to}</strong>
        )}
        <button type="button" className="quiet" disabled={busy} onClick={() => load(true)}>{busy ? "Checking…" : "Refresh"}</button>
      </div>
      {error && <div className="form-error" role="alert">{error}</div>}
      {rate && !error && (
        <div className="fx-line muted">
          {receivedCents != null && convert(receivedCents) != null && (
            <span>Received {usd(receivedCents)} ≈ <strong className="fx-amount">{fmt(convert(receivedCents))} {to}</strong></span>
          )}
          {convert(expectedCents) != null && (
            <span>Expected {usd(expectedCents)} ≈ {fmt(convert(expectedCents))} {to}</span>
          )}
          <span>Market rate from Coinbase, checked at {at}.</span>
        </div>
      )}
    </div>
  );
}

function FormError({ error }) {
  return error ? <div className="form-error" role="alert">{error}</div> : null;
}

/** The latest cycle before `index` that sets `field` itself. */
function setBefore(cycles, index, field) {
  for (let i = index - 1; i >= 0; i--) if (cycles[i][field]) return cycles[i];
  return null;
}

function RatesForm({ cycles, index, localLabel, change }) {
  const cycle = cycles[index];
  const [rate, setRate] = useState(cycle.rate_set_here ? (cycle.rate_cents / 100).toFixed(2) : "");
  const [localRate, setLocalRate] = useState(cycle.local_set_here ? String(cycle.local_rate) : "");
  const [paid, setPaid] = useState(cycle.date_paid ?? "");
  const [error, setError] = useState("");
  const [saved, setSaved] = useState(false);

  const rateFrom = setBefore(cycles, index, "rate_set_here");
  const localFrom = setBefore(cycles, index, "local_set_here");
  const source = (here, from, typed) => {
    if (typed) return "Set on this cycle, and used by later cycles until one sets its own.";
    if (from) return `Carried over from ${from.name}.`;
    return here ? "" : "Not set yet.";
  };

  async function save(event) {
    event.preventDefault();
    setSaved(false);
    const rates = await change("set_cycle_rates", { id: cycle.id, rate: rate || null, localRate: localRate || null });
    const day = rates.error ? rates : await change("set_cycle_paid_date", { id: cycle.id, day: paid || null });
    setError(day.error ?? "");
    setSaved(!day.error);
  }

  return (
    <form className="hours-rates" onSubmit={save} onChange={() => setSaved(false)}>
      <label className="field">
        <span>Rate ($/hr) <span className={cycle.rate_set_here ? "tag set" : "tag"}>{cycle.rate_set_here ? "Set here" : "Inherited"}</span></span>
        <input inputMode="decimal" value={rate} placeholder={rateFrom ? (cycle.rate_cents / 100).toFixed(2) : "0.00"}
          onChange={(e) => setRate(e.target.value)} />
        <small className="muted">{source(cycle.rate_set_here, rateFrom, rate)}</small>
      </label>
      <label className="field">
        <span>Local rate (per $1) <span className={cycle.local_set_here ? "tag set" : "tag"}>{cycle.local_set_here ? "Set here" : "Inherited"}</span></span>
        <input inputMode="decimal" value={localRate} placeholder={cycle.local_rate != null ? String(cycle.local_rate) : "Optional"}
          aria-label={`Local rate, ${localLabel} per 1 US dollar`} onChange={(e) => setLocalRate(e.target.value)} />
        <small className="muted">{source(cycle.local_set_here, localFrom, localRate)}</small>
      </label>
      <label className="field">
        <span>Date paid</span>
        <input type="date" max="9999-12-31" value={paid} onChange={(e) => setPaid(e.target.value)} />
        <small className="muted">Leave empty until it's paid.</small>
      </label>
      <div className="hours-rates-actions">
        <button className="secondary">Save</button>
        {saved && <span className="muted" role="status">Saved.</span>}
        <span className="muted">Empty a rate to use the one before again.</span>
      </div>
      <FormError error={error} />
    </form>
  );
}

/** The task type a new entry starts on: the second in the list (Messaging Shift at first). */
export const usualType = (taskTypes) => taskTypes[1] ?? taskTypes[0] ?? "";
const blank = (date, taskTypes) => ({ date, taskType: usualType(taskTypes), duration: "", notes: "" });

/** The fields of one time entry, for adding and editing. */
export function EntryForm({ initial, taskTypes, rateCents, submitLabel, onSave, onCancel, keepAfterSave }) {
  const [values, setValues] = useState(initial);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const set = (change) => setValues((v) => ({ ...v, ...change }));
  const minutes = minutesOf(values.duration);
  // An old entry keeps its type even if it has since been hidden.
  const options = taskTypes.includes(initial.taskType) || !initial.taskType ? taskTypes : [...taskTypes, initial.taskType];
  // If the picked type was renamed or removed meanwhile, start from the usual one again.
  useEffect(() => {
    if (!options.includes(values.taskType)) set({ taskType: usualType(taskTypes) });
  });

  async function submit(event) {
    event.preventDefault();
    if (busy) return;
    setBusy(true);
    const result = await onSave(values);
    setBusy(false);
    setError(result.error ?? "");
    if (!result.error && keepAfterSave) setValues({ ...values, duration: "", notes: "" });
  }

  return (
    <form className="entry-form" onSubmit={submit} onKeyDown={(e) => e.key === "Escape" && onCancel?.()}>
      <label className="field narrow">
        <span>Date <span className="muted">{weekdayOf(values.date)}</span></span>
        <input type="date" required max="9999-12-31" value={values.date} onChange={(e) => set({ date: e.target.value })} />
      </label>
      <label className="field">
        <span>Task type</span>
        <select value={values.taskType} onChange={(e) => set({ taskType: e.target.value })}>
          {options.map((t) => <option key={t}>{t}</option>)}
        </select>
      </label>
      <label className="field narrow">
        <span>Time (h:mm)</span>
        <input required inputMode="numeric" placeholder="2:30" value={values.duration}
          onChange={(e) => set({ duration: e.target.value })} />
        <small className="muted">{minutes ? `${hours(minutes / 60)} h · ${usd(Math.round((minutes * rateCents) / 60))}` : " "}</small>
      </label>
      <label className="field grow">
        <span>Notes</span>
        <input value={values.notes} placeholder="Optional" onChange={(e) => set({ notes: e.target.value })} />
      </label>
      <div className="entry-actions">
        <button className="secondary" disabled={busy}>{submitLabel}</button>
        {onCancel && <button type="button" className="quiet" onClick={onCancel}>Cancel</button>}
      </div>
      <FormError error={error} />
    </form>
  );
}

function EntryRow({ entry, taskTypes, rateCents, change }) {
  const row = useRowMode();
  const name = `${entry.task_type} on ${shortDay(entry.date)}`;
  if (row.mode === "edit") {
    return (
      <tr className="editing">
        <td colSpan={9}>
          <EntryForm
            initial={{ date: entry.date, taskType: entry.task_type, duration: hm(entry.minutes), notes: entry.notes }}
            taskTypes={taskTypes} rateCents={rateCents} submitLabel="Save" onCancel={row.cancel}
            onSave={async (details) => {
              const result = await change("update_time_entry", { id: entry.id, details });
              if (!result.error) row.cancel();
              return result;
            }}
          />
        </td>
      </tr>
    );
  }
  if (row.mode === "confirm") {
    return (
      <tr className="editing">
        <td colSpan={9}>
          <ConfirmDelete row={row} question={`Delete ${hm(entry.minutes)} of ${name}? This can't be undone.`}
            onDelete={async () => !(await change("delete_time_entry", { id: entry.id })).error} />
        </td>
      </tr>
    );
  }
  return (
    <tr>
      <td>{shortDay(entry.date)}</td>
      <td>{entry.day}</td>
      <td>{entry.task_type}</td>
      <td className="num">{hm(entry.minutes)}</td>
      <td className="num">{hours(entry.hours)}</td>
      <td className="num">{usd(entry.expected_cents)}</td>
      <td className="num">{local(entry.expected_local)}</td>
      <td className="notes-cell">{entry.notes}</td>
      <td className="actions"><RowButtons row={row} name={name} onEdit={() => row.open("edit")} /></td>
    </tr>
  );
}

/** One "Received ($)" box: saved when it loses focus or on Enter. */
function ReceivedInput({ line, cycleId, change }) {
  const shown = line.received_cents == null ? "" : (line.received_cents / 100).toFixed(2);
  const [value, setValue] = useState(shown);
  const [error, setError] = useState("");
  useEffect(() => setValue(shown), [shown]);

  async function save() {
    if (value.trim() === shown) return;
    const result = await change("set_received", { cycleId, taskType: line.task_type, amount: value.trim() || null });
    setError(result.error ?? "");
  }

  return (
    <>
      <input className="money-input" inputMode="decimal" placeholder="—" value={value}
        aria-label={`Received for ${line.task_type}, in dollars`} aria-invalid={Boolean(error)}
        onChange={(e) => setValue(e.target.value)} onBlur={save}
        onKeyDown={(e) => e.key === "Enter" && save()} />
      {error && <div className="form-error">{error}</div>}
    </>
  );
}

export default function HoursCycle({ hours: data, today, cycleId, onCycle }) {
  const { report, change } = data;
  const cycles = report.cycles;
  const found = cycles.findIndex((c) => (cycleId == null ? c.current : c.id === cycleId));
  const index = found >= 0 ? found : Math.max(0, cycles.findIndex((c) => c.current));
  const cycle = cycles[index];
  const [detail, setDetail] = useState(null);
  const [loadError, setLoadError] = useState("");
  const [addedTo, setAddedTo] = useState("");
  const localLabel = report.local_name || "local";

  useEffect(() => {
    let live = true;
    invoke("hours_cycle", { id: cycle.id })
      .then((d) => live && (setDetail(d), setLoadError("")))
      .catch((e) => live && setLoadError(`Could not load this cycle. ${e}`));
    return () => { live = false; };
  }, [cycle.id, report]);

  const logged = detail?.tasks.filter((t) => t.minutes > 0) ?? [];
  const sum = (lines, key) => lines.reduce((total, l) => total + (l[key] ?? 0), 0);
  const anyLocal = cycle.local_rate != null;
  const received = detail?.tasks.filter((t) => t.received_cents != null) ?? [];
  const firstDay = today >= cycle.start && today <= cycle.end ? today : cycle.start;

  async function addEntry(details) {
    const result = await change("add_time_entry", { details });
    if (!result.error) {
      const into = cycles.find((c) => c.id === result.value);
      setAddedTo(result.value !== cycle.id && into ? `Added to ${into.name}.` : "");
    }
    return result;
  }

  return (
    <>
      <section className="card wide" aria-labelledby="cycle-heading">
        <div className="cycle-bar">
          <button className="quiet" disabled={index === 0} onClick={() => onCycle(cycles[index - 1].id)} aria-label="Previous cycle">‹</button>
          <select aria-label="Cycle" value={cycle.id} onChange={(e) => onCycle(Number(e.target.value))}>
            {cycles.map((c) => <option key={c.id} value={c.id}>{c.name}{c.current ? " (now)" : ""}</option>)}
          </select>
          <button className="quiet" disabled={index === cycles.length - 1} onClick={() => onCycle(cycles[index + 1].id)} aria-label="Next cycle">›</button>
          {!cycle.current && <button className="quiet" onClick={() => onCycle(null)}>Current cycle</button>}
          <span className="cycle-bar-status"><Badge status={cycle.status} /></span>
          <button className="secondary" disabled={!detail} onClick={() => printCycle(cycle.name)}>Save as PDF</button>
        </div>
        <div className="card-head">
          <h2 id="cycle-heading">{cycle.name}{cycle.current && <span className="tag set">Current</span>}</h2>
          <div className="muted">{hours(cycle.hours)} h · {usd(cycle.expected_cents)} expected</div>
        </div>
        <RatesForm key={cycle.id} cycles={cycles} index={index} localLabel={localLabel} change={change} />
      </section>

      {loadError && <div className="error" role="alert">{loadError}</div>}
      {detail && <CyclePrint cycle={cycle} detail={detail} localLabel={localLabel} today={today} />}

      <section className="card wide" aria-labelledby="log-heading">
        <div className="card-head">
          <h2 id="log-heading">Daily log</h2>
          <div className="muted">{detail ? `${detail.entries.length} ${detail.entries.length === 1 ? "entry" : "entries"}` : ""}</div>
        </div>
        <EntryForm key={cycle.id} initial={blank(firstDay, report.task_types)} taskTypes={report.task_types}
          rateCents={cycle.rate_cents} submitLabel="Add" onSave={addEntry} keepAfterSave />
        {addedTo && <div className="muted" role="status">{addedTo}</div>}
        {detail && detail.entries.length > 0 && (
          <div className="table-wrap">
            <table className="table">
              <thead>
                <tr>
                  <th>Date</th><th>Day</th><th>Task type</th><th className="num">Time</th><th className="num">Hours</th>
                  <th className="num">Expected ($)</th><th className="num">Expected ({localLabel})</th><th>Notes</th><th><span className="visually-hidden">Actions</span></th>
                </tr>
              </thead>
              <tbody>
                {detail.entries.map((e) => (
                  <EntryRow key={e.id} entry={e} taskTypes={report.task_types} rateCents={cycle.rate_cents} change={change} />
                ))}
              </tbody>
            </table>
          </div>
        )}
        {detail && detail.entries.length === 0 && <div className="muted">No hours logged in this cycle yet.</div>}
      </section>

      {detail && (
        <div className="hours-pair">
          <section className="card wide" aria-labelledby="by-task-heading">
            <h2 id="by-task-heading">Hours by task type</h2>
            {logged.length === 0 ? <div className="muted">Nothing logged yet.</div> : (
              <div className="table-wrap">
                <table className="table">
                  <thead><tr><th>Task type</th><th className="num">Hours</th><th className="num">Expected ($)</th>{anyLocal && <th className="num">Expected ({localLabel})</th>}</tr></thead>
                  <tbody>
                    {logged.map((t) => (
                      <tr key={t.task_type}>
                        <td>{t.task_type}</td><td className="num">{hours(t.hours)}</td><td className="num">{usd(t.expected_cents)}</td>
                        {anyLocal && <td className="num">{local(t.expected_local)}</td>}
                      </tr>
                    ))}
                  </tbody>
                  <tfoot>
                    <tr>
                      <th>Total</th><td className="num">{hours(sum(logged, "hours"))}</td><td className="num">{usd(sum(logged, "expected_cents"))}</td>
                      {anyLocal && <td className="num">{local(sum(logged, "expected_local"))}</td>}
                    </tr>
                  </tfoot>
                </table>
              </div>
            )}
          </section>

          <section className="card wide" aria-labelledby="invoice-heading">
            <div className="card-head">
              <h2 id="invoice-heading">Invoice comparison</h2>
              <div className="muted">Enter what was paid for each task type.</div>
            </div>
            <ExchangeRate report={report} change={change} expectedCents={cycle.expected_cents} receivedCents={cycle.received_cents} />
            <div className="table-wrap">
              <table className="table">
                <thead><tr><th>Task type</th><th className="num">Expected ($)</th><th className="num">Received ($)</th><th className="num">Difference ($)</th><th>Result</th></tr></thead>
                <tbody>
                  {detail.tasks.map((t) => (
                    <tr key={t.task_type} className={t.minutes === 0 && t.received_cents == null ? "empty" : ""}>
                      <td>{t.task_type}</td>
                      <td className="num">{usd(t.expected_cents)}</td>
                      <td className="num"><ReceivedInput line={t} cycleId={cycle.id} change={change} /></td>
                      <td className={`num ${diffClass(t.difference_cents)}`}>{signedUsd(t.difference_cents)}</td>
                      <td><Badge status={t.result} /></td>
                    </tr>
                  ))}
                </tbody>
                <tfoot>
                  <tr>
                    <th>Total</th>
                    <td className="num">{usd(cycle.expected_cents)}</td>
                    <td className="num">{received.length ? usd(cycle.received_cents) : "—"}</td>
                    <td className={`num ${diffClass(cycle.difference_cents)}`}>{signedUsd(cycle.difference_cents)}</td>
                    <td><Badge status={cycle.status} /></td>
                  </tr>
                </tfoot>
              </table>
            </div>
          </section>
        </div>
      )}
    </>
  );
}
