import { useState } from "react";
import { ConfirmDelete, useRowMode } from "./rows";

const used = (n) => (n === 1 ? "1 entry or payment" : `${n} entries and payments`);

/** One task type: its name, up and down, Rename and Remove. */
function TypeRow({ type, first, last, onlyOne, change }) {
  const row = useRowMode();
  const [name, setName] = useState(type.name);
  const [error, setError] = useState("");

  if (row.mode === "edit") {
    return (
      <li className="type-row editing">
        <form className="type-rename" onKeyDown={row.onKeyDown} onSubmit={(e) => {
          e.preventDefault();
          row.run(async () => {
            const result = await change("rename_task_type", { id: type.id, name });
            setError(result.error ?? "");
            return !result.error;
          });
        }}>
          <input autoFocus aria-label={`New name for ${type.name}`} maxLength={40} value={name}
            onChange={(e) => setName(e.target.value)} />
          <button className="secondary" disabled={row.busy}>Save</button>
          <button type="button" className="quiet" onClick={() => { setName(type.name); setError(""); row.cancel(); }}>Cancel</button>
          {type.uses > 0 && <span className="muted">Its {used(type.uses)} get the new name too.</span>}
        </form>
        {error && <div className="form-error" role="alert">{error}</div>}
      </li>
    );
  }

  if (row.mode === "confirm") {
    const hide = type.uses > 0;
    return (
      <li className="type-row editing">
        <ConfirmDelete row={row} label={hide ? "Hide" : "Delete"}
          question={hide
            ? `Hide ${type.name}? Its ${used(type.uses)} stay, but it won't be offered for new hours. You can show it again.`
            : `Delete ${type.name}? Nothing is logged under it.`}
          onDelete={async () => {
            const result = await change("remove_task_type", { id: type.id });
            setError(result.error ?? "");
            return !result.error;
          }} />
        {error && <div className="form-error" role="alert">{error}</div>}
      </li>
    );
  }

  return (
    <li className="type-row">
      <span className="type-name">{type.name}</span>
      <span className="muted type-uses">{type.uses > 0 ? used(type.uses) : "Not used yet"}</span>
      <span className="type-actions">
        <button className="quiet" aria-label={`Move ${type.name} up`} disabled={first}
          onClick={() => change("move_task_type", { id: type.id, up: true })}>↑</button>
        <button className="quiet" aria-label={`Move ${type.name} down`} disabled={last}
          onClick={() => change("move_task_type", { id: type.id, up: false })}>↓</button>
        <button ref={row.editButton} className="quiet" aria-label={`Rename ${type.name}`}
          onClick={() => { setName(type.name); setError(""); row.open("edit"); }}>Rename</button>
        <button ref={row.deleteButton} className="quiet" aria-label={`Remove ${type.name}`} disabled={onlyOne}
          title={onlyOne ? "Keep at least one task type." : undefined}
          onClick={() => { setError(""); row.open("confirm"); }}>Remove</button>
      </span>
    </li>
  );
}

/** The Task types card on the Hours page's Logs tab. */
export default function TaskTypes({ taskTypes, change }) {
  const [name, setName] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const shown = taskTypes.filter((t) => !t.hidden);
  const hidden = taskTypes.filter((t) => t.hidden);

  async function add(event) {
    event.preventDefault();
    if (busy) return;
    setBusy(true);
    const result = await change("add_task_type", { name });
    setBusy(false);
    setError(result.error ?? "");
    if (!result.error) setName("");
  }

  return (
    <section className="card" aria-labelledby="task-types-heading">
      <div className="card-head">
        <h2 id="task-types-heading">Task types</h2>
        <div className="muted">The kinds of work you log hours under, in the order they're offered.</div>
      </div>
      <ul className="type-list">
        {shown.map((t, i) => (
          <TypeRow key={t.id} type={t} first={i === 0} last={i === shown.length - 1} onlyOne={shown.length === 1}
            change={change} />
        ))}
      </ul>
      <form className="type-add" onSubmit={add}>
        <input aria-label="New task type" placeholder="New task type" maxLength={40} value={name}
          onChange={(e) => setName(e.target.value)} />
        <button className="secondary" disabled={busy || !name.trim()}>Add</button>
      </form>
      {error && <div className="form-error" role="alert">{error}</div>}
      {hidden.length > 0 && (
        <div className="type-hidden">
          <h3>Hidden</h3>
          <ul className="type-list">
            {hidden.map((t) => (
              <li key={t.id} className="type-row">
                <span className="type-name muted">{t.name}</span>
                <span className="muted type-uses">{used(t.uses)}</span>
                <span className="type-actions">
                  <button className="quiet" aria-label={`Show ${t.name} again`}
                    onClick={() => change("show_task_type", { id: t.id })}>Show again</button>
                </span>
              </li>
            ))}
          </ul>
        </div>
      )}
    </section>
  );
}
