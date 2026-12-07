import { useState } from "react";
import { ScreenHead } from "./parts";
import { useAdmin, joinedOn } from "../useAdmin";

function Member({ member, admin }) {
  const [confirm, setConfirm] = useState(false);
  const [busy, setBusy] = useState(false);
  const label = member.name || member.email;
  const removed = Boolean(member.removed_at);

  async function setRemoved(next) {
    setBusy(true);
    if (await admin.setRemoved(member, next)) setConfirm(false);
    setBusy(false);
  }

  return (
    <li className="ph-admin-member">
      <div className="ph-entry">
        <span className="ph-entry-body">
          <span>{label}{member.is_admin && <span className="ph-muted"> · Admin</span>}</span>
          <span className="ph-muted ph-small ph-clip">{member.name ? member.email : ""}</span>
          <span className="ph-muted ph-small">Joined {joinedOn(member)}{removed ? " · Removed" : ""}</span>
        </span>
        {!member.is_admin && !confirm && (removed
          ? <button className="ph-button quiet-fill" disabled={busy} onClick={() => setRemoved(false)}>Let back in</button>
          : <button className="ph-button quiet-fill danger-text" onClick={() => setConfirm(true)}>Remove</button>)}
      </div>
      {confirm && (
        <div className="ph-confirm" role="group" aria-label={`Remove ${label}?`}>
          <span>Remove {label}? They can't sign in to Redflow until you let them back in. Their data is kept.</span>
          <div className="ph-pair-buttons">
            <button className="ph-button danger" disabled={busy} onClick={() => setRemoved(true)}>Remove</button>
            <button className="ph-button quiet-fill" autoFocus onClick={() => setConfirm(false)}>Keep them</button>
          </div>
        </div>
      )}
    </li>
  );
}

/** Only the admin reaches this, from Settings. The database refuses the rest to anyone else. */
export default function AdminScreen({ onBack }) {
  const admin = useAdmin();
  const [code, setCode] = useState("");
  const [note, setNote] = useState({ text: "", error: false });

  async function saveCode(event) {
    event.preventDefault();
    const problem = await admin.setCode(code);
    if (problem) {
      setNote({ text: problem, error: true });
    } else {
      setCode("");
      setNote({ text: "Saved. Give the new code to anyone who joins from now on.", error: false });
    }
  }

  return (
    <main className="ph-screen">
      <ScreenHead title="Admin" onBack={onBack} />
      {admin.error && <div className="ph-form-error" role="alert">{admin.error}</div>}
      <h2 className="ph-section-title">People who joined</h2>
      {admin.members === null
        ? !admin.error && <p className="ph-muted ph-hint">Loading…</p>
        : <ul className="ph-entries">{admin.members.map((m) => <Member key={m.user_id} member={m} admin={admin} />)}</ul>}
      <h2 className="ph-section-title">Sign-up code</h2>
      <p className="ph-muted ph-small ph-hint">New people enter it once, after signing in with Google. People who already joined stay in when it changes.</p>
      <form className="ph-inline" onSubmit={saveCode}>
        <input className="ph-input" type="password" aria-label="New sign-up code" placeholder="New code, 12+ characters"
          autoComplete="new-password" value={code} onChange={(e) => { setCode(e.target.value); setNote({ text: "", error: false }); }} />
        <button className="ph-button quiet-fill" disabled={!code.trim()}>Change</button>
      </form>
      {note.text && <div className={note.error ? "ph-form-error" : "ph-muted ph-small"} role={note.error ? "alert" : "status"}>{note.text}</div>}
    </main>
  );
}
