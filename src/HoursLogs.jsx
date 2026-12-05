import { useState } from "react";
import { local, localName, shortDay, usd } from "./hoursFormat";
import { ConfirmDelete, RowButtons, useRowMode } from "./rows";
import TaskTypes from "./TaskTypes";

const ISSUE_TYPES = ["Short payment", "Overpayment", "Missing payment", "Wrong rate", "Late payment", "Other"];
const ISSUE_STATUSES = ["Open", "In progress", "Resolved"];
const toDollars = (cents) => (cents == null ? "" : (cents / 100).toFixed(2));

/** A small add-or-edit form whose fields are described by `fields`. */
function LogForm({ fields, initial, submitLabel, onSave, onCancel, resetAfterSave }) {
  const [values, setValues] = useState(initial);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  async function submit(event) {
    event.preventDefault();
    if (busy) return;
    setBusy(true);
    const result = await onSave(values);
    setBusy(false);
    setError(result.error ?? "");
    if (!result.error && resetAfterSave) setValues(initial);
  }

  return (
    <form className="entry-form" onSubmit={submit} onKeyDown={(e) => e.key === "Escape" && onCancel?.()}>
      {fields.map(({ key, label, type = "text", options, grow, placeholder, required }) => (
        <label key={key} className={`field ${grow ? "grow" : ""}`}>
          <span>{label}</span>
          {options ? (
            <select value={values[key] ?? ""} onChange={(e) => setValues({ ...values, [key]: e.target.value })}>
              {options.map(([value, name]) => <option key={value} value={value}>{name}</option>)}
            </select>
          ) : (
            <input type={type} required={required} placeholder={placeholder} max={type === "date" ? "9999-12-31" : undefined}
              inputMode={type === "text" && placeholder?.match(/^\d/) ? "decimal" : undefined}
              value={values[key] ?? ""} onChange={(e) => setValues({ ...values, [key]: e.target.value })} />
          )}
        </label>
      ))}
      <div className="entry-actions">
        <button className="secondary" disabled={busy}>{submitLabel}</button>
        {onCancel && <button type="button" className="quiet" onClick={onCancel}>Cancel</button>}
      </div>
      {error && <div className="form-error" role="alert">{error}</div>}
    </form>
  );
}

/** A table row that turns into its form while editing, or asks before deleting. */
function LogRow({ cells, name, columns, form, onDelete }) {
  const row = useRowMode();
  if (row.mode !== "view") {
    return (
      <tr className="editing">
        <td colSpan={columns}>
          {row.mode === "edit"
            ? form(row.cancel)
            : <ConfirmDelete row={row} question={`Delete ${name}? This can't be undone.`} onDelete={onDelete} />}
        </td>
      </tr>
    );
  }
  return (
    <tr>
      {cells}
      <td className="actions"><RowButtons row={row} name={name} onEdit={() => row.open("edit")} /></td>
    </tr>
  );
}

function LocalName({ report, change }) {
  const [name, setName] = useState(report.local_name);
  const [saved, setSaved] = useState(false);
  async function save(event) {
    event.preventDefault();
    const result = await change("set_local_name", { name });
    setSaved(!result.error);
  }
  return (
    <section className="card" aria-labelledby="currency-heading">
      <h2 id="currency-heading">Local currency</h2>
      <form onSubmit={save} onChange={() => setSaved(false)}>
        <input aria-label="Local currency name" className="short-input" placeholder="local" maxLength={12} value={name}
          onChange={(e) => setName(e.target.value)} />
        <span className="form-unit muted">The name shown for local amounts, like PHP.</span>
        <button className="secondary">Save</button>
        {saved && <span className="form-unit muted" role="status">Saved.</span>}
      </form>
    </section>
  );
}

export default function HoursLogs({ hours: data }) {
  const { report, rateChanges, issues, taskTypes, change } = data;
  const name = localName(report);
  const cycleName = (id) => report.cycles.find((c) => c.id === id)?.name ?? "—";
  const cycleOptions = [["", "No cycle"], ...report.cycles.map((c) => [String(c.id), c.name])];

  const rateFields = [
    { key: "effectiveDate", label: "From", type: "date", required: true },
    { key: "rate", label: "Rate ($/hr)", placeholder: "15.00" },
    { key: "localRate", label: `Local rate (${name} per $1)`, placeholder: "56.00" },
    { key: "notes", label: "Notes", grow: true, placeholder: "Optional" },
  ];
  const rateDetails = (v) => ({ ...v, rate: v.rate || null, localRate: v.localRate || null });

  const issueFields = [
    { key: "dateNoticed", label: "Noticed", type: "date", required: true },
    { key: "cycleId", label: "Cycle", options: cycleOptions },
    { key: "issueType", label: "Issue", options: ISSUE_TYPES.map((t) => [t, t]) },
    { key: "amount", label: "Amount ($)", placeholder: "0.00" },
    { key: "status", label: "Status", options: ISSUE_STATUSES.map((s) => [s, s]) },
    { key: "resolutionNotes", label: "Resolution notes", grow: true, placeholder: "Optional" },
  ];
  const issueDetails = (v) => ({ ...v, cycleId: v.cycleId ? Number(v.cycleId) : null, amount: v.amount || null });
  const current = report.cycles.find((c) => c.current);
  const newIssue = {
    dateNoticed: new Date().toLocaleDateString("en-CA"), cycleId: current ? String(current.id) : "",
    issueType: ISSUE_TYPES[0], amount: "", status: "Open", resolutionNotes: "",
  };

  return (
    <>
      <LocalName key={report.local_name} report={report} change={change} />
      <TaskTypes taskTypes={taskTypes} change={change} />

      <section className="card wide" aria-labelledby="rates-log-heading">
        <div className="card-head">
          <h2 id="rates-log-heading">Rate change log</h2>
          <div className="muted">Setting a rate on a cycle adds a line here.</div>
        </div>
        <LogForm fields={rateFields} submitLabel="Add" resetAfterSave
          initial={{ effectiveDate: "", rate: "", localRate: "", notes: "" }}
          onSave={(v) => change("add_rate_change", { details: rateDetails(v) })} />
        {rateChanges.length > 0 ? (
          <div className="table-wrap">
            <table className="table">
              <thead><tr><th>From</th><th className="num">Rate ($/hr)</th><th className="num">Local rate</th><th>Notes</th><th><span className="visually-hidden">Actions</span></th></tr></thead>
              <tbody>
                {rateChanges.map((r) => (
                  <LogRow key={r.id} columns={5} name={`the rate change from ${shortDay(r.effective_date, true)}`}
                    cells={<>
                      <td>{shortDay(r.effective_date, true)}</td>
                      <td className="num">{r.rate_cents == null ? "—" : usd(r.rate_cents)}</td>
                      <td className="num">{local(r.local_rate)}</td>
                      <td className="notes-cell">{r.notes}</td>
                    </>}
                    form={(close) => (
                      <LogForm fields={rateFields} submitLabel="Save" onCancel={close}
                        initial={{ effectiveDate: r.effective_date, rate: toDollars(r.rate_cents), localRate: r.local_rate == null ? "" : String(r.local_rate), notes: r.notes }}
                        onSave={async (v) => {
                          const result = await change("update_rate_change", { id: r.id, details: rateDetails(v) });
                          if (!result.error) close();
                          return result;
                        }} />
                    )}
                    onDelete={async () => !(await change("delete_rate_change", { id: r.id })).error} />
                ))}
              </tbody>
            </table>
          </div>
        ) : <div className="muted">No rate changes yet.</div>}
      </section>

      <section className="card wide" aria-labelledby="issues-heading">
        <div className="card-head">
          <h2 id="issues-heading">Payment issues</h2>
          <div className="muted">Disputes, mismatches and anything odd about a payment.</div>
        </div>
        <LogForm fields={issueFields} submitLabel="Add" resetAfterSave initial={newIssue}
          onSave={(v) => change("add_pay_issue", { details: issueDetails(v) })} />
        {issues.length > 0 ? (
          <div className="table-wrap">
            <table className="table">
              <thead><tr><th>Noticed</th><th>Cycle</th><th>Issue</th><th className="num">Amount ($)</th><th>Status</th><th>Resolution notes</th><th><span className="visually-hidden">Actions</span></th></tr></thead>
              <tbody>
                {issues.map((i) => (
                  <LogRow key={i.id} columns={7} name={`the ${i.issue_type.toLowerCase()} issue from ${shortDay(i.date_noticed, true)}`}
                    cells={<>
                      <td>{shortDay(i.date_noticed, true)}</td>
                      <td>{i.cycle_id ? cycleName(i.cycle_id) : "—"}</td>
                      <td>{i.issue_type}</td>
                      <td className="num">{i.amount_cents == null ? "—" : usd(i.amount_cents)}</td>
                      <td><span className={`badge ${i.status === "Resolved" ? "ok" : i.status === "Open" ? "wait" : ""}`}>{i.status}</span></td>
                      <td className="notes-cell">{i.resolution_notes}</td>
                    </>}
                    form={(close) => (
                      <LogForm fields={issueFields} submitLabel="Save" onCancel={close}
                        initial={{ dateNoticed: i.date_noticed, cycleId: i.cycle_id ? String(i.cycle_id) : "", issueType: i.issue_type,
                          amount: toDollars(i.amount_cents), status: i.status, resolutionNotes: i.resolution_notes }}
                        onSave={async (v) => {
                          const result = await change("update_pay_issue", { id: i.id, details: issueDetails(v) });
                          if (!result.error) close();
                          return result;
                        }} />
                    )}
                    onDelete={async () => !(await change("delete_pay_issue", { id: i.id })).error} />
                ))}
              </tbody>
            </table>
          </div>
        ) : <div className="muted">No payment issues logged.</div>}
      </section>
    </>
  );
}
