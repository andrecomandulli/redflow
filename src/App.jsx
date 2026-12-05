import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { toDay } from "./dates";
import TaskFields from "./TaskFields";
import TaskRow from "./TaskRow";
import "./App.css";

const OWNER_NAME = "Red";
const VIEWS = ["Dashboard", "My tasks"];
const UPCOMING_VIEWS = ["Projects", "Notes"];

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
  if (total === 0) return "Nothing planned for today. Add a task below.";
  if (open === 0) return "Everything is done for today.";
  return open === 1 ? "1 task left for today." : `${open} tasks left for today.`;
}

/** Unfinished tasks without a future date, plus whatever was finished today. */
function isForToday(task, today) {
  if (task.done) return task.completed_on === today;
  return !task.due_date || task.due_date <= today;
}

function groupTasks(tasks, today) {
  const open = tasks.filter((t) => !t.done);
  return [
    ["Overdue", open.filter((t) => t.due_date && t.due_date < today)],
    ["Today", open.filter((t) => t.due_date === today)],
    ["Upcoming", open.filter((t) => t.due_date > today)],
    ["No date", open.filter((t) => !t.due_date)],
    ["Completed", tasks.filter((t) => t.done)],
  ].filter(([, group]) => group.length > 0);
}

export default function App() {
  const [theme, setTheme] = useState(initialTheme);
  const [view, setView] = useState("Dashboard");
  const [now, setNow] = useState(() => new Date());
  const [tasks, setTasks] = useState(null);
  const [draft, setDraft] = useState("");
  const [priority, setPriority] = useState(2);
  const [dueDate, setDueDate] = useState("");
  const [query, setQuery] = useState("");
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const newTaskInput = useRef(null);
  const today = toDay(now);
  const onDashboard = view === "Dashboard";

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    localStorage.setItem("theme", theme);
  }, [theme]);

  // Keeps the date, greeting and overdue labels right when the app stays open.
  useEffect(() => {
    const timer = setInterval(() => setNow(new Date()), 60_000);
    return () => clearInterval(timer);
  }, []);

  async function refresh() {
    setTasks(await invoke("list_tasks"));
  }

  useEffect(() => {
    refresh().catch((e) => setError(`Could not load your tasks. ${e}`));
  }, []);

  /** Runs one change and reloads the list. Returns whether it worked. */
  async function change(command, args, failure) {
    try {
      await invoke(command, args);
      await refresh();
      setError("");
      return true;
    } catch (e) {
      setError(`${failure} ${e}`);
      return false;
    }
  }

  async function addTask(event) {
    event.preventDefault();
    const title = draft.trim();
    if (!title || saving) return;
    // The dashboard form has no priority or date controls.
    const details = onDashboard
      ? { title, priority: 2, dueDate: null }
      : { title, priority, dueDate: dueDate || null };
    setSaving(true);
    if (await change("add_task", details, "Could not save the task.")) {
      setDraft("");
      setPriority(2);
      setDueDate("");
      setQuery("");
    }
    setSaving(false);
    newTaskInput.current?.focus();
  }

  const toggleTask = (task) =>
    change("set_task_done", { id: task.id, done: !task.done }, "Could not update the task.");

  const updateTask = (task, details) =>
    change("update_task", { id: task.id, ...details }, "Could not save the change.");

  async function deleteTask(task) {
    const deleted = await change("delete_task", { id: task.id }, "Could not delete the task.");
    if (deleted) newTaskInput.current?.focus();
    return deleted;
  }

  const all = tasks ?? [];
  const forToday = all.filter((t) => isForToday(t, today));
  const openToday = forToday.filter((t) => !t.done).length;
  const openTotal = all.filter((t) => !t.done).length;
  const search = query.trim().toLowerCase();
  const visible = (onDashboard ? forToday : all).filter((t) => t.title.toLowerCase().includes(search));

  const list = (items) => (
    <ul>
      {items.map((task) => (
        <TaskRow
          key={task.id}
          task={task}
          today={today}
          onToggle={toggleTask}
          onUpdate={updateTask}
          onDelete={deleteTask}
        />
      ))}
    </ul>
  );

  const addForm = (
    <form onSubmit={addTask}>
      <input
        ref={newTaskInput}
        className="title-input"
        aria-label="New task name"
        placeholder={onDashboard ? "Add a task for today" : "Add a task"}
        maxLength={500}
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
      />
      {!onDashboard && (
        <TaskFields priority={priority} dueDate={dueDate} onPriority={setPriority} onDueDate={setDueDate} />
      )}
      <button className="secondary" type="submit" disabled={saving}>Add</button>
    </form>
  );

  const noMatches = search && visible.length === 0 && (
    <div className="muted">No tasks match your search.</div>
  );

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
        {VIEWS.map((name) => (
          <button
            key={name}
            className="nav-item"
            aria-current={view === name ? "page" : undefined}
            onClick={() => setView(name)}
          >
            {name}
          </button>
        ))}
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
            <h1>{onDashboard ? `${greeting(now)}, ${OWNER_NAME}` : view}</h1>
            <div className="muted">
              {tasks && (onDashboard
                ? summaryText(forToday.length, openToday)
                : `${openTotal} open ${openTotal === 1 ? "task" : "tasks"}.`)}
            </div>
          </div>
          <button className="secondary" onClick={() => setTheme(theme === "dark" ? "light" : "dark")}>
            {theme === "dark" ? "Switch to light" : "Switch to dark"}
          </button>
        </header>

        {error && <div className="error" role="alert">{error}</div>}

        {onDashboard ? (
          <section className="card" aria-labelledby="focus-heading">
            <div className="card-head">
              <h2 id="focus-heading">Today's focus</h2>
              <div className="muted">{forToday.length - openToday} of {forToday.length} done</div>
            </div>
            {addForm}
            {list(visible)}
            {noMatches}
          </section>
        ) : (
          <section className="card" aria-label="All tasks">
            {addForm}
            {groupTasks(visible, today).map(([name, group]) => (
              <div key={name} className="group">
                <h2>{name} <span className="muted count">{group.length}</span></h2>
                {list(group)}
              </div>
            ))}
            {noMatches}
          </section>
        )}
      </main>
    </div>
  );
}
