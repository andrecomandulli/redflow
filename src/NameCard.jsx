import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

/** The name the Dashboard greets you by. */
export default function NameCard({ name, onName }) {
  const [draft, setDraft] = useState(name);
  const [error, setError] = useState("");
  const [saved, setSaved] = useState(false);

  useEffect(() => setDraft(name), [name]);

  async function save(event) {
    event.preventDefault();
    try {
      const next = await invoke("set_your_name", { name: draft });
      onName(next);
      setDraft(next);
      setError("");
      setSaved(true);
    } catch (e) {
      setError(String(e));
      setSaved(false);
    }
  }

  return (
    <section className="card" aria-labelledby="name-heading">
      <h2 id="name-heading">Your name</h2>
      <form className="name-form" onSubmit={save}>
        <input aria-label="Your name" placeholder="What should Redflow call you?" maxLength={40} value={draft}
          onChange={(e) => { setDraft(e.target.value); setSaved(false); }} />
        <button className="secondary" disabled={draft.trim() === name}>Save</button>
        {saved && <span className="muted" role="status">Saved. The Dashboard greets you by it.</span>}
      </form>
      {error && <div className="form-error" role="alert">{error}</div>}
    </section>
  );
}
