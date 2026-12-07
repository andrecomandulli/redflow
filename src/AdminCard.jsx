import { useState } from "react";
import { useAdmin, joinedOn } from "./useAdmin";
import { ConfirmDelete, useRowMode } from "./rows";

function Member({ member, admin }) {
  const row = useRowMode();
  const label = member.name || member.email;
  const removed = Boolean(member.removed_at);

  if (row.mode === "confirm") {
    return (
      <li>
        <ConfirmDelete row={row} label="Remove"
          question={`Remove ${label}? They can't sign in to Redflow until you let them back in. Their data is kept.`}
          onDelete={() => admin.setRemoved(member, true)} />
      </li>
    );
  }
  return (
    <li className="row admin-member">
      <span className="admin-who">
        <span>{label}{member.is_admin && <span className="muted"> · Admin</span>}</span>
        <span className="muted">{member.name ? `${member.email} · ` : ""}Joined {joinedOn(member)}{removed ? " · Removed" : ""}</span>
      </span>
      {!member.is_admin && (removed
        ? <button className="quiet" disabled={row.busy} onClick={() => row.run(() => admin.setRemoved(member, false))}>Let back in</button>
        : <button ref={row.deleteButton} className="quiet" aria-label={`Remove ${label}`} onClick={() => row.open("confirm")}>Remove</button>)}
    </li>
  );
}

function CodeForm({ admin }) {
  const [code, setCode] = useState("");
  const [note, setNote] = useState({ text: "", error: false });

  async function save(event) {
    event.preventDefault();
    const problem = await admin.setCode(code);
    if (problem) {
      setNote({ text: problem, error: true });
    } else {
      setCode("");
      setNote({ text: "Saved. Give the new code to anyone who joins from now on. People who already joined stay in.", error: false });
    }
  }

  return (
    <form className="name-form" onSubmit={save}>
      <input type="password" aria-label="New sign-up code" placeholder="New sign-up code, at least 12 characters"
        autoComplete="new-password" value={code} onChange={(e) => { setCode(e.target.value); setNote({ text: "", error: false }); }} />
      <button className="secondary" disabled={!code.trim()}>Change code</button>
      {note.text && <div className={note.error ? "form-error" : "muted"} role={note.error ? "alert" : "status"}>{note.text}</div>}
    </form>
  );
}

/** Only the admin sees this. */
export default function AdminCard() {
  const admin = useAdmin();
  return (
    <section className="card" aria-labelledby="admin-heading">
      <h2 id="admin-heading">Admin</h2>
      {admin.error && <div className="form-error" role="alert">{admin.error}</div>}
      <h3 className="admin-subhead">People who joined</h3>
      {admin.members === null
        ? !admin.error && <div className="muted">Loading…</div>
        : <ul>{admin.members.map((m) => <Member key={m.user_id} member={m} admin={admin} />)}</ul>}
      <h3 className="admin-subhead">Sign-up code</h3>
      <p className="muted">New people enter it once, after signing in with Google. Redflow never shows the current code.</p>
      <CodeForm admin={admin} />
    </section>
  );
}
