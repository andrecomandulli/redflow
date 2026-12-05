import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import AddTask from "./AddTask";
import { toDay } from "./dates";
import ProjectsPage, { Progress } from "./ProjectsPage";
import SummaryCards from "./SummaryCards";
import TaskRow from "./TaskRow";
import "./App.css";

const OWNER_NAME = "Red";
const VIEWS = ["Dashboard", "My tasks", "Projects"];
const UPCOMING_VIEWS = ["Notes"];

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
  // Either one of VIEWS, or a project's id while that project is open.
  const [view, setView] = useState("Dashboard");
  const [now, setNow] = useState(() => new Date());
  const [tasks, setTasks] = useState(null);
  const [projects, setProjects] = useState([]);
  const [query, setQuery] = useState("");
  const [error, setError] = useState("");
  const newTaskInput = useRef(null);
  const focusNewTask = useRef(false);
  const today = toDay(now);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    localStorage.setItem("theme", theme);
  }, [theme]);

  // Keeps the date, greeting and overdue labels right when the app stays open.
  useEffect(() => {
    const timer = setInterval(() => setNow(new Date()), 60_000);
    return () => clearInterval(timer);
  }, []);

  useEffect(() => {
    if (focusNewTask.current) newTaskInput.current?.focus();
    focusNewTask.current = false;
  }, [view]);

  async function refresh() {
    const [nextTasks, nextProjects] = await Promise.all([invoke("list_tasks"), invoke("list_projects")]);
    setTasks(nextTasks);
    setProjects(nextProjects);
  }

  useEffect(() => {
    refresh().catch((e) => setError(`Could not load your tasks. ${e}`));
  }, []);

  function go(next) {
    setView(next);
    setQuery("");
    setError("");
  }

  function startNewTask() {
    if (view === "Projects") {
      focusNewTask.current = true;
      go("My tasks");
    } else {
      newTaskInput.current?.focus();
    }
  }

  /** Runs one change and reloads the lists. Returns whether it worked. */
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

  async function addTask(details) {
    const added = await change("add_task", { details }, "Could not save the task.");
    if (added) setQuery("");
    return added;
  }

  const toggleTask = (task) =>
    change("set_task_done", { id: task.id, done: !task.done }, "Could not update the task.");

  const updateTask = (task, details) =>
    change("update_task", { id: task.id, details }, "Could not save the change.");

  async function deleteTask(task) {
    const deleted = await change("delete_task", { id: task.id }, "Could not delete the task.");
    if (deleted) newTaskInput.current?.focus();
    return deleted;
  }

  async function addProject(name) {
    const added = await change("add_project", { name }, "Could not add the project.");
    if (added) setQuery("");
    return added;
  }

  const renameProject = (project, name) =>
    change("rename_project", { id: project.id, name }, "Could not rename the project.");

  const deleteProject = (project) =>
    change("delete_project", { id: project.id }, "Could not delete the project.");

  const all = tasks ?? [];
  const project = projects.find((p) => p.id === view);
  const forToday = all.filter((t) => isForToday(t, today));
  const openToday = forToday.filter((t) => !t.done).length;
  const openTotal = all.filter((t) => !t.done).length;
  const search = query.trim().toLowerCase();
  const matches = (text) => text.toLowerCase().includes(search);

  const list = (items) => (
    <ul>
      {items.map((task) => (
        <TaskRow
          key={task.id}
          task={task}
          today={today}
          projects={projects}
          showProject={!project}
          onToggle={toggleTask}
          onUpdate={updateTask}
          onDelete={deleteTask}
        />
      ))}
    </ul>
  );

  const noMatches = (items) =>
    search && items.length === 0 && <div className="muted">No tasks match your search.</div>;

  function dashboard() {
    const visible = forToday.filter((t) => matches(t.title));
    return (
      <section className="card" aria-labelledby="focus-heading">
        <div className="card-head">
          <h2 id="focus-heading">Today's focus</h2>
          <div className="muted">{forToday.length - openToday} of {forToday.length} done</div>
        </div>
        <AddTask simple inputRef={newTaskInput} placeholder="Add a task for today" onAdd={addTask} />
        {list(visible)}
        {noMatches(visible)}
      </section>
    );
  }

  function taskList() {
    const visible = all.filter((t) => (!project || t.project_id === project.id) && matches(t.title));
    return (
      <section className="card" aria-label={project ? `Tasks in ${project.name}` : "All tasks"}>
        <AddTask
          key={view}
          inputRef={newTaskInput}
          placeholder={project ? "Add a task to this project" : "Add a task"}
          projects={project ? [] : projects}
          projectId={project?.id}
          onAdd={addTask}
        />
        {groupTasks(visible, today).map(([name, group]) => (
          <div key={name} className="group">
            <h2>{name} <span className="muted count">{group.length}</span></h2>
            {list(group)}
          </div>
        ))}
        {noMatches(visible)}
      </section>
    );
  }

  function page() {
    if (view === "Dashboard") return dashboard();
    if (view === "Projects") {
      return (
        <ProjectsPage
          projects={projects.filter((p) => matches(p.name))}
          searching={Boolean(search)}
          onAdd={addProject}
          onOpen={(p) => go(p.id)}
          onRename={renameProject}
          onDelete={deleteProject}
        />
      );
    }
    return taskList();
  }

  function subtitle() {
    if (!tasks) return null;
    if (project) return <Progress project={project} />;
    if (view === "Dashboard") return summaryText(forToday.length, openToday);
    if (view === "Projects") return `${projects.length} ${projects.length === 1 ? "project" : "projects"}.`;
    return `${openTotal} open ${openTotal === 1 ? "task" : "tasks"}.`;
  }

  const navButton = (id, name) => (
    <button key={id} className="nav-item" aria-current={view === id ? "page" : undefined} onClick={() => go(id)}>
      <span className="nav-name">{name}</span>
    </button>
  );

  const searchLabel = view === "Projects" ? "Search projects" : "Search tasks";

  return (
    <div className="app">
      <nav className="sidebar" aria-label="Main">
        <div className="app-name">My Dashboard</div>
        <button className="primary" onClick={startNewTask}>+ New task</button>
        <input
          className="search"
          type="search"
          aria-label={searchLabel}
          placeholder={searchLabel}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        {VIEWS.map((name) => navButton(name, name))}
        {UPCOMING_VIEWS.map((name) => (
          <button key={name} className="nav-item" disabled>
            {name} <span className="soon">Soon</span>
          </button>
        ))}
        {projects.length > 0 && <div className="nav-heading">Active projects</div>}
        {projects.map((p) => navButton(p.id, p.name))}
        <button className="nav-item nav-bottom" disabled>
          Settings <span className="soon">Soon</span>
        </button>
      </nav>

      <main>
        <header>
          <div className="heading">
            <div className="muted">
              {now.toLocaleDateString("en-US", { weekday: "long", month: "long", day: "numeric" })}
            </div>
            <h1>{project ? project.name : view === "Dashboard" ? `${greeting(now)}, ${OWNER_NAME}` : view}</h1>
            <div className="muted">{subtitle()}</div>
          </div>
          <button className="secondary" onClick={() => setTheme(theme === "dark" ? "light" : "dark")}>
            {theme === "dark" ? "Switch to light" : "Switch to dark"}
          </button>
        </header>

        {error && <div className="error" role="alert">{error}</div>}

        {view === "Dashboard" && tasks && <SummaryCards tasks={tasks} today={today} />}
        {page()}
      </main>
    </div>
  );
}
