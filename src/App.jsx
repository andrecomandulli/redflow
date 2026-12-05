import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import TaskRow from "./TaskRow";
import "./App.css";

const OWNER_NAME = "Red";
const UPCOMING_VIEWS = ["My tasks", "Projects", "Notes"];

function initialTheme() {
  const saved = localStorage.getItem("theme");
  if (saved === "light" || saved === "dark") return saved;
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

function greeting(now) {
  const hour = now.getHours();
  if (hour < 12) return "Good morning";
  if (hour < 18) return "Good afternoon";
  return "Good evening";
}

function summaryText(total, open) {
  if (total === 0) return "Nothing planned yet. Add your first task below.";
  if (open === 0) return "Everything is done for today.";
  return open === 1 ? "1 task left for today." : `${open} tasks left for today.`;
}

export default function App() {
  const [theme, setTheme] = useState(initialTheme);
  const [now, setNow] = useState(() => new Date());
  const [tasks, setTasks] = useState(null);
  const [draft, setDraft] = useState("");
  const [query, setQuery] = useState("");
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const newTaskInput = useRef(null);
  const today = now.toDateString();

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    localStorage.setItem("theme", theme);
  }, [theme]);

  // Keeps the date and greeting right when the app stays open.
  useEffect(() => {
    const timer = setInterval(() => setNow(new Date()), 60_000);
    return () => clearInterval(timer);
  }, []);

  async function refresh() {
    setTasks(await invoke("list_today"));
  }

  // Also reloads at midnight, when yesterday's finished tasks drop off.
  useEffect(() => {
    refresh().catch((e) => setError(`Could not load your tasks. ${e}`));
  }, [today]);

  async function addTask(event) {
    event.preventDefault();
    const title = draft.trim();
    if (!title || saving) return;
    setSaving(true);
    try {
      await invoke("add_task", { title });
      setDraft("");
      setQuery("");
      setError("");
      await refresh();
    } catch (e) {
      setError(`Could not save the task. ${e}`);
    } finally {
      setSaving(false);
      newTaskInput.current?.focus();
    }
  }

  async function toggleTask(task) {
    try {
      await invoke("set_task_done", { id: task.id, done: !task.done });
      setError("");
      await refresh();
    } catch (e) {
      setError(`Could not update the task. ${e}`);
    }
  }

  async function renameTask(task, title) {
    try {
      await invoke("rename_task", { id: task.id, title });
      setError("");
      await refresh();
      return true;
    } catch (e) {
      setError(`Could not save the change. ${e}`);
      return false;
    }
  }

  async function deleteTask(task) {
    try {
      await invoke("delete_task", { id: task.id });
      setError("");
      await refresh();
      newTaskInput.current?.focus();
      return true;
    } catch (e) {
      setError(`Could not delete the task. ${e}`);
      return false;
    }
  }

  const all = tasks ?? [];
  const open = all.filter((t) => !t.done).length;
  const search = query.trim().toLowerCase();
  const visible = all.filter((t) => t.title.toLowerCase().includes(search));

  return (
    <div className="app">
      <nav className="sidebar" aria-label="Main">
        <div className="app-name">My Dashboard</div>
        <button className="primary" onClick={() => newTaskInput.current?.focus()}>
          + New task
        </button>
        <input
          className="search"
          type="search"
          aria-label="Search tasks"
          placeholder="Search tasks"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <button className="nav-item" aria-current="page">Dashboard</button>
        {UPCOMING_VIEWS.map((name) => (
          <button key={name} className="nav-item" disabled>
            {name} <span className="soon">Soon</span>
          </button>
        ))}
        <button className="nav-item nav-bottom" disabled>
          Settings <span className="soon">Soon</span>
        </button>
      </nav>

      <main>
        <header>
          <div>
            <div className="muted">
              {now.toLocaleDateString("en-US", { weekday: "long", month: "long", day: "numeric" })}
            </div>
            <h1>{greeting(now)}, {OWNER_NAME}</h1>
            <div className="muted">{tasks && summaryText(all.length, open)}</div>
          </div>
          <button className="secondary" onClick={() => setTheme(theme === "dark" ? "light" : "dark")}>
            {theme === "dark" ? "Switch to light" : "Switch to dark"}
          </button>
        </header>

        {error && <div className="error" role="alert">{error}</div>}

        <section className="card" aria-labelledby="focus-heading">
          <div className="card-head">
            <h2 id="focus-heading">Today's focus</h2>
            <div className="muted">{all.length - open} of {all.length} done</div>
          </div>
          <form onSubmit={addTask}>
            <input
              ref={newTaskInput}
              aria-label="New task name"
              placeholder="Add a task for today"
              maxLength={500}
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
            />
            <button className="secondary" type="submit" disabled={saving}>Add</button>
          </form>
          <ul>
            {visible.map((task) => (
              <TaskRow
                key={task.id}
                task={task}
                onToggle={toggleTask}
                onRename={renameTask}
                onDelete={deleteTask}
              />
            ))}
          </ul>
          {search && visible.length === 0 && <div className="muted">No tasks match your search.</div>}
        </section>
      </main>
    </div>
  );
}
