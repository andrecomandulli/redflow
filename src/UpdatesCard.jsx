/** The notice at the top of the app when a newer version is ready. */
export function UpdateNotice({ update }) {
  if (!update.available || update.later) return null;
  const installing = update.state === "installing";
  return (
    <section className="card update-notice" aria-labelledby="update-heading">
      <div className="card-head">
        <h2 id="update-heading">Redflow {update.available.version} is ready</h2>
      </div>
      {update.available.notes && <div className="muted update-notes">{update.available.notes}</div>}
      {update.problem && <div className="warning" role="alert">{update.problem}</div>}
      <div className="calendar-bar">
        <button className="primary update-button" disabled={installing} onClick={update.install}>
          {installing ? "Downloading…" : "Install and restart"}
        </button>
        {!installing && <button className="quiet" onClick={update.dismiss}>Later</button>}
      </div>
    </section>
  );
}

/** The version, and checking for a newer one, in Settings. */
export default function UpdatesCard({ update }) {
  const checking = update.state === "checking";
  return (
    <section className="card" aria-labelledby="updates-heading">
      <h2 id="updates-heading">Updates</h2>
      <div className="muted">
        You have Redflow {update.version}. Redflow looks for a newer version when it starts and every few hours,
        and asks before installing it.
      </div>
      <div className="calendar-bar">
        <button className="secondary" disabled={checking || update.state === "installing"} onClick={update.check}>
          {checking ? "Checking…" : "Check for updates"}
        </button>
        <span role="status" className="muted">
          {update.state === "current" && "You have the newest version."}
          {update.available && `Redflow ${update.available.version} is ready.`}
        </span>
      </div>
      {update.available && (
        <div>
          <button className="primary update-button" disabled={update.state === "installing"} onClick={update.install}>
            {update.state === "installing" ? "Downloading…" : "Install and restart"}
          </button>
        </div>
      )}
      {update.problem && <div className="warning" role="alert">{update.problem}</div>}
    </section>
  );
}
