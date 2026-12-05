import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { addDays } from "./calendar";
import { toDay } from "./dates";

const WHEN = [["", "No date"], ["today", "Today"], ["tomorrow", "Tomorrow"]];

/** The small window that Ctrl+Shift+Space opens from any program. Enter adds, Escape closes. */
export default function QuickAdd() {
  const [title, setTitle] = useState("");
  const [when, setWhen] = useState("");
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const input = useRef(null);

  useEffect(() => {
    const theme = localStorage.getItem("theme");
    if (theme) document.documentElement.dataset.theme = theme;
    document.body.classList.add("quick-add-body");
    const stop = listen("quick-add-open", () => {
      setTitle("");
      setError("");
      const saved = localStorage.getItem("theme");
      if (saved) document.documentElement.dataset.theme = saved;
      input.current?.focus();
    });
    // Clicking another window puts the box away. The window's own focus event doesn't
    // always arrive on Windows, but the page's does.
    const away = () => invoke("hide_quick_add");
    window.addEventListener("blur", away);
    return () => {
      stop.then((unlisten) => unlisten());
      window.removeEventListener("blur", away);
    };
  }, []);

  const close = () => invoke("hide_quick_add");

  async function submit(event) {
    event.preventDefault();
    const name = title.trim();
    if (!name || saving) return;
    setSaving(true);
    const today = toDay(new Date());
    const dueDate = when === "today" ? today : when === "tomorrow" ? addDays(today, 1) : null;
    try {
      await invoke("add_task", { details: { title: name, priority: 2, dueDate, projectId: null, repeat: null } });
      await invoke("tasks_changed");
      setTitle("");
      close();
    } catch (e) {
      setError(`Could not save the task. ${e}`);
    }
    setSaving(false);
  }

  return (
    <form className="quick-add" onSubmit={submit} onKeyDown={(e) => e.key === "Escape" && close()}>
      <div className="quick-add-line">
        <input ref={input} autoFocus className="title-input" aria-label="New task name" placeholder="Add a task"
          maxLength={500} value={title} onChange={(e) => setTitle(e.target.value)} />
        <select aria-label="Due date" value={when} onChange={(e) => setWhen(e.target.value)}>
          {WHEN.map(([value, name]) => <option key={value} value={value}>{name}</option>)}
        </select>
        <button className="primary" type="submit" disabled={saving || !title.trim()}>Add</button>
      </div>
      {error
        ? <div className="error" role="alert">{error}</div>
        : <div className="muted">Enter adds it to Redflow. Esc closes.</div>}
    </form>
  );
}
