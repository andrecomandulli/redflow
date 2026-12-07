/** Says a new Redflow is ready, on Home, until it is installed or put off with Later. */
export function UpdateBar({ update }) {
  const { available, state, problem, later, install, dismiss } = update;
  if (!available || later) return null;
  const busy = state === "downloading";
  return (
    <section className="ph-update" aria-label="Update">
      <span className="ph-update-text">
        <span className="ph-strong">Redflow {available.version} is ready</span>
        {problem
          ? <span className="ph-form-error" role="alert">{problem}</span>
          : <span className="ph-muted ph-small">{busy ? "Downloading…" : available.notes || "Android will ask you to confirm."}</span>}
      </span>
      <span className="ph-update-buttons">
        <button className="ph-button primary" disabled={busy} onClick={install}>{busy ? "Getting it…" : "Update"}</button>
        {!busy && <button className="ph-button quiet-fill" onClick={dismiss}>Later</button>}
      </span>
    </section>
  );
}

/** Settings: which version this is, and checking for a newer one by hand. */
export function UpdatesTile({ update, version }) {
  const { available, state, problem, check, install } = update;
  const busy = state === "downloading";
  return (
    <section className="ph-tile" aria-labelledby="ph-updates">
      <h2 id="ph-updates">Updates</h2>
      <span className="ph-muted ph-small">
        {available
          ? `Redflow ${available.version} is ready. You have ${version}.`
          : state === "current" ? `You have the newest Redflow (${version}).` : `You have Redflow ${version}.`}
      </span>
      {available
        ? <button className="ph-button primary wide" disabled={busy} onClick={install}>{busy ? "Getting the update…" : `Update to ${available.version}`}</button>
        : <button className="ph-button quiet-fill wide" disabled={state === "checking"} onClick={() => check()}>
            {state === "checking" ? "Checking…" : "Check for updates"}
          </button>}
      {problem && <span className="ph-form-error" role="alert">{problem}</span>}
      <span className="ph-muted ph-small">Android asks you to confirm. The first time, it also asks you to let Redflow install updates.</span>
    </section>
  );
}
