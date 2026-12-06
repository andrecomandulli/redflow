import { useState } from "react";
import AccountCard from "./AccountCard";
import BackupsCard from "./BackupsCard";
import NameCard from "./NameCard";
import ExportCard from "./ExportCard";
import RemindersCard from "./RemindersCard";
import UpdatesCard from "./UpdatesCard";
import { SyncState } from "./CalendarPage";
import { ConfirmDelete, useRowMode } from "./rows";

function ClientForm({ onSignIn }) {
  const [id, setId] = useState("");
  const [secret, setSecret] = useState("");

  function submit(event) {
    event.preventDefault();
    if (id.trim() && secret.trim()) onSignIn({ id, secret });
  }

  return (
    <form className="client-form" onSubmit={submit}>
      <p className="muted">
        This needs a client ID and a client secret from your own free Google Cloud project. The steps are in
        the project folder, in docs/google-calendar-setup.md.
      </p>
      <label>
        Client ID
        <input autoComplete="off" spellCheck="false" value={id} onChange={(e) => setId(e.target.value)} />
      </label>
      <label>
        Client secret
        <input type="password" autoComplete="off" value={secret} onChange={(e) => setSecret(e.target.value)} />
      </label>
      <button className="secondary" type="submit" disabled={!id.trim() || !secret.trim()}>Sign in with Google</button>
    </form>
  );
}

function WaitingForBrowser({ url, onCancel }) {
  return (
    <div className="client-form">
      <div role="status">Waiting for you to sign in, in your browser.</div>
      <label>
        If the browser didn't open, copy this link into it
        <input readOnly value={url} onFocus={(e) => e.target.select()} />
      </label>
      <button className="secondary" onClick={onCancel}>Cancel</button>
    </div>
  );
}

function Connected({ calendar, row }) {
  return (
    <>
      <div className="calendar-bar">
        <SyncState calendar={calendar} />
        <button className="quiet" disabled={calendar.syncing} onClick={calendar.sync}>Update now</button>
      </div>
      {calendar.calendars.length > 0 && (
        <fieldset>
          <legend>Calendars to show</legend>
          {calendar.calendars.map((c) => (
            <label key={c.id} className="check">
              <input type="checkbox" checked={c.shown} onChange={(e) => calendar.setShown(c, e.target.checked)} />
              <span className="event-dot" style={{ background: c.color }} aria-hidden="true" />
              {c.name}
              {!c.can_edit && <span className="muted">View only</span>}
            </label>
          ))}
        </fieldset>
      )}
      {row.mode !== "confirm" && (
        <div>
          <button ref={row.deleteButton} className="secondary" onClick={() => row.open("confirm")}>Disconnect</button>
        </div>
      )}
    </>
  );
}

export default function SettingsPage({ calendar, update, onError, name, onName }) {
  const row = useRowMode();

  function body() {
    if (calendar.signInUrl) return <WaitingForBrowser url={calendar.signInUrl} onCancel={calendar.cancelSignIn} />;
    if (calendar.signed_in) return <Connected calendar={calendar} row={row} />;
    if (!calendar.has_client) return <ClientForm onSignIn={calendar.signIn} />;
    return (
      <>
        <div>Google has signed you out. Sign in again to keep your events up to date.</div>
        <div className="calendar-bar">
          <button className="secondary" onClick={() => calendar.signIn(null)}>Sign in with Google</button>
          {row.mode !== "confirm" && (
            <button ref={row.deleteButton} className="quiet" onClick={() => row.open("confirm")}>Disconnect</button>
          )}
        </div>
      </>
    );
  }

  return (
    <>
    <AccountCard />
    <NameCard name={name} onName={onName} />
    <RemindersCard onError={onError} calendarConnected={calendar.signed_in} />
    <section className="card" aria-labelledby="google-heading">
      <h2 id="google-heading">Google Calendar</h2>
      {body()}
      {row.mode === "confirm" && (
        <ConfirmDelete
          row={row}
          label="Disconnect"
          question="Disconnect Google Calendar? Its events and the sign-in are removed from this computer. Nothing is deleted in Google."
          onDelete={calendar.disconnect}
        />
      )}
    </section>
    <BackupsCard onError={onError} />
    <ExportCard onError={onError} />
    <UpdatesCard update={update} />
    </>
  );
}
