import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Logo } from "./icons";

/** The page around the sign-in steps: the Redflow name, then one card. */
function Page({ children }) {
  return (
    <main className="gate">
      <div className="gate-card">
        <div className="gate-name"><Logo />Redflow</div>
        {children}
      </div>
    </main>
  );
}

/** Step 1: sign in with Google, in the browser. */
function SignIn({ onDone }) {
  const [url, setUrl] = useState("");
  const [error, setError] = useState("");

  async function start() {
    setError("");
    let page;
    try {
      page = await invoke("account_start_sign_in");
    } catch (e) {
      setError(String(e));
      return;
    }
    setUrl(page);
    openUrl(page).catch(() => {});
    try {
      await invoke("account_finish_sign_in");
      onDone();
    } catch (e) {
      setError(String(e));
    } finally {
      setUrl("");
    }
  }

  function cancel() {
    invoke("account_cancel_sign_in");
    setUrl("");
  }

  if (url) {
    return (
      <Page>
        <h1>Finish in your browser</h1>
        <p className="muted" role="status">Waiting for you to sign in with Google.</p>
        <label className="gate-field">
          If the browser didn't open, copy this link into it
          <input readOnly value={url} onFocus={(e) => e.target.select()} />
        </label>
        <button className="secondary" onClick={cancel}>Cancel</button>
      </Page>
    );
  }
  return (
    <Page>
      <h1>Sign in</h1>
      <p className="muted">Your tasks, notes and hours are kept online, so they're the same on all your devices. Only you can see them.</p>
      <button className="primary gate-button" onClick={start}>Sign in with Google</button>
      {error && <div className="form-error" role="alert">{error}</div>}
    </Page>
  );
}

/** Step 2, the first time only: the sign-up code and the name to greet you by. */
function Join({ status, onDone, onSignOut }) {
  const [code, setCode] = useState("");
  const [name, setName] = useState(status.suggestedName);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  async function join(event) {
    event.preventDefault();
    setBusy(true);
    try {
      await invoke("account_join", { code, name });
      onDone();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Page>
      <h1>Join Redflow</h1>
      <p className="muted">Signed in as {status.email}. Enter the sign-up code you were given. You only need it once.</p>
      <form className="gate-form" onSubmit={join}>
        <label className="gate-field">
          Sign-up code
          <input autoFocus autoComplete="off" spellCheck="false" value={code} onChange={(e) => setCode(e.target.value)} />
        </label>
        <label className="gate-field">
          Your name
          <input maxLength={40} value={name} placeholder="What should Redflow call you?"
            onChange={(e) => setName(e.target.value)} />
        </label>
        <button className="primary gate-button" disabled={busy || !code.trim()}>Join</button>
      </form>
      {error && <div className="form-error" role="alert">{error}</div>}
      <button className="quiet" onClick={onSignOut}>Use a different Google account</button>
    </Page>
  );
}

/** Shows the app only to someone signed in who has joined. Builds without accounts pass straight through. */
export default function AccountGate({ children }) {
  const [status, setStatus] = useState(null);
  const [error, setError] = useState("");

  async function load() {
    setError("");
    try {
      // The time zone lets Redflow online work out "today" as you see it.
      const timeZone = Intl.DateTimeFormat().resolvedOptions().timeZone;
      setStatus(await invoke("account_status", { timeZone }));
    } catch (e) {
      setError(String(e));
    }
  }

  async function signOut() {
    await invoke("account_sign_out").catch(() => {});
    load();
  }

  useEffect(() => {
    load();
  }, []);

  if (error) {
    return (
      <Page>
        <h1>Can't reach Redflow</h1>
        <div className="form-error" role="alert">{error}</div>
        <button className="secondary" onClick={load}>Try again</button>
      </Page>
    );
  }
  if (!status) return null;
  if (!status.enabled) return children;
  if (!status.signedIn) return <SignIn onDone={load} />;
  if (status.removed) {
    return (
      <Page>
        <h1>No access</h1>
        <p>Your access to Redflow was removed. Ask the admin if you think this is a mistake.</p>
        <button className="quiet" onClick={signOut}>Sign out</button>
      </Page>
    );
  }
  if (!status.joined) return <Join status={status} onDone={load} onSignOut={signOut} />;
  return children;
}
