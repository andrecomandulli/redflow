import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { addDays } from "./calendar";
import { toDay } from "./dates";

const WHEN = [["", "No date"], ["today", "Today"], ["tomorrow", "Tomorrow"]];
const WORKED_ON = [["0", "Today"], ["-1", "Yesterday"]];

/**
 * The small window that Ctrl+Shift+Space opens from any program. Enter adds, Escape closes.
 * It adds a task, or logs hours on the Hours page.
 */
export default function QuickAdd() {
  const [mode, setMode] = useState("task");
  const [title, setTitle] = useState("");
  const [duration, setDuration] = useState("");
  // The task types from the Hours page, kept up to date.
  const [taskTypes, setTaskTypes] = useState([]);
  const [taskType, setTaskType] = useState("");
  const [workedOn, setWorkedOn] = useState("0");
  const [when, setWhen] = useState("");
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const input = useRef(null);

  useEffect(() => {
    const load = () => invoke("list_task_types")
      .then((all) => setTaskTypes(all.filter((t) => !t.hidden).map((t) => t.name)))
      .catch(() => {});
    load();
    const stops = ["hours-changed", "quick-add-open"].map((name) => listen(name, load));
    return () => stops.forEach((stop) => stop.then((unlisten) => unlisten()));
  }, []);
  // The second type (Messaging Shift at first) until another is picked, or if the pick went away.
  const pickedType = taskTypes.includes(taskType) ? taskType : (taskTypes[1] ?? taskTypes[0] ?? "");

  useEffect(() => {
    document.body.classList.add("quick-add-body");
    const stop = listen("quick-add-open", () => {
      setTitle("");
      setDuration("");
      setError("");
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

  function choose(next) {
    setMode(next);
    setError("");
    setTimeout(() => input.current?.focus());
  }

  async function logHours() {
    if (!duration.trim() || saving) return;
    setSaving(true);
    try {
      const date = addDays(toDay(new Date()), Number(workedOn));
      await invoke("add_time_entry", { details: { date, taskType: pickedType, duration, notes: "" } });
      await invoke("hours_changed");
      setDuration("");
      close();
    } catch (e) {
      setError(String(e));
    }
    setSaving(false);
  }

  async function submit(event) {
    event.preventDefault();
    if (mode === "hours") return logHours();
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
      {mode === "task" ? (
        <div className="quick-add-line">
          <input ref={input} autoFocus className="title-input" aria-label="New task name" placeholder="Add a task"
            maxLength={500} value={title} onChange={(e) => setTitle(e.target.value)} />
          <select aria-label="Due date" value={when} onChange={(e) => setWhen(e.target.value)}>
            {WHEN.map(([value, name]) => <option key={value} value={value}>{name}</option>)}
          </select>
          <button className="primary" type="submit" disabled={saving || !title.trim()}>Add</button>
        </div>
      ) : (
        <div className="quick-add-line">
          <input ref={input} autoFocus className="quick-add-time" aria-label="Time worked, as h:mm" placeholder="h:mm"
            inputMode="numeric" value={duration} onChange={(e) => setDuration(e.target.value)} />
          <select aria-label="Task type" className="quick-add-type" value={pickedType} onChange={(e) => setTaskType(e.target.value)}>
            {taskTypes.map((t) => <option key={t}>{t}</option>)}
          </select>
          <select aria-label="Day worked" value={workedOn} onChange={(e) => setWorkedOn(e.target.value)}>
            {WORKED_ON.map(([value, name]) => <option key={value} value={value}>{name}</option>)}
          </select>
          <button className="primary" type="submit" disabled={saving || !duration.trim()}>Log</button>
        </div>
      )}
      <div className="quick-add-foot">
        <div className="modes" role="group" aria-label="Add">
          <button type="button" className="quiet" aria-pressed={mode === "task"} onClick={() => choose("task")}>Task</button>
          <button type="button" className="quiet" aria-pressed={mode === "hours"} onClick={() => choose("hours")}>Hours</button>
        </div>
        {error
          ? <div className="error" role="alert">{error}</div>
          : <div className="muted">Enter adds it to Redflow. Esc closes.</div>}
      </div>
    </form>
  );
}
