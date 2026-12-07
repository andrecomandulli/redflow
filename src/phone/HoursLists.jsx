import { useState } from "react";
import { local, shortDay, usd } from "../hoursFormat";
import { DeleteButton, FormSheet } from "./forms";
import { PlusBig, ScreenHead, Sheet } from "./parts";

const ISSUE_TYPES = ["Short payment", "Overpayment", "Missing payment", "Wrong rate", "Late payment", "Other"];
const ISSUE_STATUSES = ["Open", "In progress", "Resolved"];
const dollars = (cents) => (cents == null ? "" : (cents / 100).toFixed(2));
const todayText = () => new Date().toLocaleDateString("en-CA");

/** The rate change log: each line says from which day a rate applies. */
export function RateChangesScreen({ hours, screen, open, onBack }) {
  const { report, rateChanges, change } = hours;
  const name = report?.local_name || "local";
  const editing = screen.sheet && (screen.sheet.id === "new" ? {} : rateChanges.find((r) => r.id === screen.sheet.id));
  const fields = [
    { key: "effectiveDate", label: "From", type: "date", required: true },
    { key: "rate", label: "Rate ($ an hour)", decimal: true, placeholder: "15.00" },
    { key: "localRate", label: `Local rate (${name} per $1)`, decimal: true, placeholder: "Optional" },
    { key: "notes", label: "Note (optional)" },
  ];
  const details = (v) => ({ ...v, rate: v.rate.trim() || null, localRate: v.localRate.trim() || null });

  return (
    <main className="ph-screen">
      <ScreenHead title="Rate changes" onBack={onBack} />
      <p className="ph-muted ph-small ph-hint">Setting a rate on a pay cycle adds a line here too.</p>
      {rateChanges.length === 0 ? <p className="ph-muted ph-empty">No rate changes yet.</p> : (
        <ul className="ph-entries">
          {rateChanges.map((r) => (
            <li key={r.id}>
              <button className="ph-entry" onClick={() => open({ ...screen, sheet: { id: r.id } })}>
                <span className="ph-entry-body">
                  <span>From {shortDay(r.effective_date, true)}</span>
                  {r.notes && <span className="ph-muted ph-small ph-clip">{r.notes}</span>}
                </span>
                <span className="ph-entry-side">
                  <span>{r.rate_cents == null ? "—" : `${usd(r.rate_cents)}/h`}</span>
                  {r.local_rate != null && <span className="ph-muted ph-small">{local(r.local_rate)} {name}</span>}
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
      <div className="ph-foot">
        <button className="ph-button primary wide" onClick={() => open({ ...screen, sheet: { id: "new" } })}><PlusBig />Add a rate change</button>
      </div>
      {editing && (
        <FormSheet title={editing.id ? "Rate change" : "New rate change"} fields={fields} onClose={onBack}
          initial={editing.id
            ? { effectiveDate: editing.effective_date, rate: dollars(editing.rate_cents), localRate: editing.local_rate == null ? "" : String(editing.local_rate), notes: editing.notes }
            : { effectiveDate: todayText(), rate: "", localRate: "", notes: "" }}
          onSave={(v) => change(editing.id ? "update_rate_change" : "add_rate_change", editing.id ? { id: editing.id, details: details(v) } : { details: details(v) })}
          deleteQuestion={editing.id && `Delete the rate change from ${shortDay(editing.effective_date, true)}? This can't be undone.`}
          onDelete={editing.id && (async () => !(await change("delete_rate_change", { id: editing.id })).error)} />
      )}
    </main>
  );
}

/** Disputes, mismatches and anything odd about a payment. */
export function PayIssuesScreen({ hours, screen, open, onBack }) {
  const { report, issues, change } = hours;
  const cycles = report?.cycles ?? [];
  const cycleName = (id) => cycles.find((c) => c.id === id)?.name ?? "";
  const editing = screen.sheet && (screen.sheet.id === "new" ? {} : issues.find((i) => i.id === screen.sheet.id));
  const current = cycles.find((c) => c.current);
  const fields = [
    { key: "issueType", label: "What's wrong?", chips: ISSUE_TYPES.map((t) => [t, t]) },
    { key: "status", label: "Status", chips: ISSUE_STATUSES.map((s) => [s, s]) },
    { key: "cycleId", label: "Pay cycle", options: [["", "No cycle"], ...[...cycles].reverse().map((c) => [String(c.id), c.name])] },
    { key: "amount", label: "Amount ($)", decimal: true, placeholder: "0.00" },
    { key: "dateNoticed", label: "Noticed on", type: "date", required: true },
    { key: "resolutionNotes", label: "Notes (optional)" },
  ];
  const details = (v) => ({ ...v, cycleId: v.cycleId ? Number(v.cycleId) : null, amount: v.amount.trim() || null });

  return (
    <main className="ph-screen">
      <ScreenHead title="Payment issues" onBack={onBack} />
      {issues.length === 0 ? <p className="ph-muted ph-empty">No payment issues logged.</p> : (
        <ul className="ph-entries">
          {issues.map((i) => (
            <li key={i.id}>
              <button className="ph-entry" onClick={() => open({ ...screen, sheet: { id: i.id } })}>
                <span className="ph-entry-body">
                  <span>{i.issue_type}{i.amount_cents != null ? `, ${usd(i.amount_cents)}` : ""}</span>
                  <span className="ph-muted ph-small ph-clip">{[shortDay(i.date_noticed, true), cycleName(i.cycle_id), i.resolution_notes].filter(Boolean).join(" · ")}</span>
                </span>
                <span className={`ph-badge ${i.status === "Resolved" ? "ok" : i.status === "Open" ? "wait" : ""}`}>{i.status}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
      <div className="ph-foot">
        <button className="ph-button primary wide" onClick={() => open({ ...screen, sheet: { id: "new" } })}><PlusBig />Log an issue</button>
      </div>
      {editing && (
        <FormSheet title={editing.id ? "Payment issue" : "New payment issue"} fields={fields} onClose={onBack}
          initial={editing.id
            ? { dateNoticed: editing.date_noticed, cycleId: editing.cycle_id ? String(editing.cycle_id) : "", issueType: editing.issue_type,
              amount: dollars(editing.amount_cents), status: editing.status, resolutionNotes: editing.resolution_notes }
            : { dateNoticed: todayText(), cycleId: current ? String(current.id) : "", issueType: ISSUE_TYPES[0], amount: "", status: "Open", resolutionNotes: "" }}
          onSave={(v) => change(editing.id ? "update_pay_issue" : "add_pay_issue", editing.id ? { id: editing.id, details: details(v) } : { details: details(v) })}
          deleteQuestion={editing.id && `Delete this ${editing.issue_type.toLowerCase()} issue? This can't be undone.`}
          onDelete={editing.id && (async () => !(await change("delete_pay_issue", { id: editing.id })).error)} />
      )}
    </main>
  );
}

const used = (n) => (n === 1 ? "1 entry or payment" : `${n} entries and payments`);

/** One kind of shift: rename it, move it, hide or delete it. */
function KindSheet({ type, first, last, onlyOne, change, onClose }) {
  const [name, setName] = useState(type.name);
  const [error, setError] = useState("");
  const run = async (command, args) => {
    const result = await change(command, args);
    setError(result.error ?? "");
    return !result.error;
  };
  return (
    <Sheet label={type.name} onClose={onClose}>
      <form className="ph-sheet-form" onSubmit={async (e) => { e.preventDefault(); if (await run("rename_task_type", { id: type.id, name })) onClose(); }}>
        <h2>{type.name}</h2>
        <span className="ph-muted ph-small">{type.uses > 0 ? `Used by ${used(type.uses)}, which get a new name too.` : "Not used yet."}</span>
        <label className="ph-field">
          <span className="ph-label">Name</span>
          <input className="ph-input" maxLength={40} value={name} onChange={(e) => setName(e.target.value)} />
        </label>
        <button className="ph-button primary wide" disabled={!name.trim() || name.trim() === type.name}>Rename</button>
      </form>
      <div className="ph-pair-buttons">
        <button className="ph-button quiet-fill" disabled={first} onClick={() => run("move_task_type", { id: type.id, up: true })}>Move up</button>
        <button className="ph-button quiet-fill" disabled={last} onClick={() => run("move_task_type", { id: type.id, up: false })}>Move down</button>
      </div>
      {!onlyOne && (
        <DeleteButton label={type.uses > 0 ? "Hide" : "Delete"}
          question={type.uses > 0
            ? `Hide ${type.name}? Its ${used(type.uses)} stay, but it won't be offered for new hours. You can show it again.`
            : `Delete ${type.name}? Nothing is logged under it.`}
          onDelete={async () => { const ok = await run("remove_task_type", { id: type.id }); if (ok) onClose(); return ok; }} />
      )}
      {error && <div className="ph-form-error" role="alert">{error}</div>}
    </Sheet>
  );
}

/** The kinds of work hours are logged under, in the order they're offered. */
export function KindsScreen({ hours, screen, open, onBack }) {
  const { taskTypes, change } = hours;
  const [name, setName] = useState("");
  const [error, setError] = useState("");
  const shown = taskTypes.filter((t) => !t.hidden);
  const hidden = taskTypes.filter((t) => t.hidden);
  const editing = screen.sheet && shown.find((t) => t.id === screen.sheet.id);

  async function add(event) {
    event.preventDefault();
    const result = await change("add_task_type", { name });
    setError(result.error ?? "");
    if (!result.error) setName("");
  }

  return (
    <main className="ph-screen">
      <ScreenHead title="Shift LOBs" onBack={onBack} />
      <p className="ph-muted ph-small ph-hint">Offered in this order when you start a shift or log hours. Tap one to rename, move or remove it.</p>
      <ul className="ph-entries">
        {shown.map((t) => (
          <li key={t.id}>
            <button className="ph-entry" onClick={() => open({ ...screen, sheet: { id: t.id } })}>
              <span className="ph-entry-body"><span>{t.name}</span></span>
              <span className="ph-muted ph-small">{t.uses > 0 ? used(t.uses) : "Not used yet"} ›</span>
            </button>
          </li>
        ))}
      </ul>
      <form className="ph-inline" onSubmit={add}>
        <input className="ph-input" aria-label="New shift LOB" placeholder="New shift LOB" maxLength={40} value={name}
          onChange={(e) => setName(e.target.value)} />
        <button className="ph-button quiet-fill" disabled={!name.trim()}>Add</button>
      </form>
      {error && <div className="ph-form-error" role="alert">{error}</div>}
      {hidden.length > 0 && (
        <section aria-labelledby="ph-hidden">
          <h2 id="ph-hidden" className="ph-section-title">Hidden</h2>
          <ul className="ph-entries">
            {hidden.map((t) => (
              <li key={t.id} className="ph-entry">
                <span className="ph-entry-body"><span className="ph-muted">{t.name}</span><span className="ph-muted ph-small">{used(t.uses)}</span></span>
                <button className="ph-button quiet-fill" onClick={() => change("show_task_type", { id: t.id })}>Show again</button>
              </li>
            ))}
          </ul>
        </section>
      )}
      {editing && (
        <KindSheet key={editing.id} type={editing} first={shown[0] === editing} last={shown[shown.length - 1] === editing}
          onlyOne={shown.length === 1} change={change} onClose={onBack} />
      )}
    </main>
  );
}
