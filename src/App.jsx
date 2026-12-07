import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import AddTask from "./AddTask";
import CalendarPage, { TodayEvents } from "./CalendarPage";
import HoursPage, { WeekCard } from "./HoursPage";
import ShiftTimer from "./ShiftTimer";
import { isEveryDay, isForToday, toDay } from "./dates";
import NotesPage, { NoteList } from "./NotesPage";
import OverduePlan from "./OverduePlan";
import ProjectsPage, { Progress } from "./ProjectsPage";
import SearchResults, { searchAll } from "./SearchResults";
import SettingsPage from "./SettingsPage";
import SummaryCards from "./SummaryCards";
import TemplatesPage from "./TemplatesPage";
import TaskRow from "./TaskRow";
import { addDays } from "./calendar";
import { weekStart } from "./week";
import WeekChart, { weekTotals } from "./WeekChart";
import { useCalendar } from "./useCalendar";
import { useHours } from "./useHours";
import { useUpdate } from "./useUpdate";
import { UpdateNotice } from "./UpdatesCard";
import {
  CalendarIcon, DashboardIcon, HoursIcon, Logo, NotesIcon, PlusIcon, ProjectIcon, ProjectsIcon, SearchIcon, SettingsIcon, TasksIcon,
  TemplatesIcon, WarningIcon,
} from "./icons";
import "./App.css";

const VIEWS = ["Dashboard", "My tasks", "Calendar", "Projects", "Notes", "Hours", "Templates"];
const ICONS = {
  Dashboard: DashboardIcon, "My tasks": TasksIcon, Calendar: CalendarIcon, Projects: ProjectsIcon, Notes: NotesIcon,
  Hours: HoursIcon, Templates: TemplatesIcon, Settings: SettingsIcon,
};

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

function groupTasks(tasks, today) {
  const open = tasks.filter((t) => !t.done && !t.paused);
  // Paused for off season: listed greyed out after the other every-day tasks.
  const paused = tasks.filter((t) => !t.done && t.paused);
  return [
    ["Overdue", open.filter((t) => t.due_date && t.due_date < today)],
    ["Today", open.filter((t) => t.due_date === today)],
    ["Upcoming", open.filter((t) => t.due_date > today)],
    ["Every day", [...open.filter(isEveryDay), ...paused]],
    ["No date", open.filter((t) => !t.due_date && !isEveryDay(t))],
    ["Completed", tasks.filter((t) => t.done)],
  ].filter(([, group]) => group.length > 0);
}

export default function App() {
  // One of VIEWS, "Settings", or a project's id while that project is open.
  const [view, setView] = useState("Dashboard");
  const [now, setNow] = useState(() => new Date());
  const [tasks, setTasks] = useState(null);
  const [projects, setProjects] = useState([]);
  const [notes, setNotes] = useState([]);
  // Off season pauses the daily tasks marked for it.
  const [offSeason, setOffSeason] = useState(false);
  const [name, setName] = useState(null);
  // Finished tasks per day, this week and last.
  const [counts, setCounts] = useState([]);
  // The checklist steps of every task.
  const [steps, setSteps] = useState([]);
  // The open note: null, or { key, id }. `id` is null until a new note is saved.
  const [openNote, setOpenNote] = useState(null);
  const noteKey = useRef(0);
  const [query, setQuery] = useState("");
  const [error, setError] = useState("");
  const newTaskInput = useRef(null);
  const searchInput = useRef(null);
  const focusNewTask = useRef(false);
  const calendar = useCalendar(setError);
  const update = useUpdate();
  const hours = useHours(setError);
  // The open Hours tab, and the cycle shown on its Cycle tab (null for the current one).
  const [hoursTab, setHoursTab] = useState("Overview");
  const [hoursCycle, setHoursCycle] = useState(null);
  const today = toDay(now);

  // Keeps the date, greeting and overdue labels right when the app stays open.
  useEffect(() => {
    const timer = setInterval(() => setNow(new Date()), 60_000);
    return () => clearInterval(timer);
  }, []);

  // Ctrl+F or Ctrl+K jumps to the search box.
  useEffect(() => {
    function onKey(event) {
      if ((event.ctrlKey || event.metaKey) && ["f", "k"].includes(event.key.toLowerCase())) {
        event.preventDefault();
        searchInput.current?.focus();
        searchInput.current?.select();
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  useEffect(() => {
    if (focusNewTask.current) newTaskInput.current?.focus();
    focusNewTask.current = false;
  }, [view]);

  async function refresh() {
    const start = weekStart(toDay(new Date()));
    const [nextTasks, nextProjects, nextNotes, nextCounts, nextSteps, nextOffSeason, nextName] = await Promise.all([
      invoke("list_tasks"),
      invoke("list_projects"),
      invoke("list_notes"),
      invoke("completed_per_day", { from: addDays(start, -7), to: addDays(start, 6) }),
      invoke("list_steps"),
      invoke("off_season"),
      invoke("your_name"),
    ]);
    setOffSeason(nextOffSeason);
    setName(nextName);
    setSteps(nextSteps);
    setCounts(nextCounts);
    setTasks(nextTasks);
    setProjects(nextProjects);
    setNotes(nextNotes);
  }

  // A new day brings back the daily tasks ticked yesterday.
  const firstDay = useRef(today);
  useEffect(() => {
    if (today !== firstDay.current) {
      refresh().catch((e) => setError(`Could not load your tasks. ${e}`));
      hours.refresh().catch(() => {});
    }
  }, [today]);

  // Changes made on the phone show up when Redflow's window comes back to the front.
  useEffect(() => {
    let last = Date.now();
    const onBack = () => {
      if (document.visibilityState !== "visible" || Date.now() - last < 10_000) return;
      last = Date.now();
      refresh().catch(() => {});
      hours.refresh().catch(() => {});
    };
    window.addEventListener("focus", onBack);
    document.addEventListener("visibilitychange", onBack);
    return () => {
      window.removeEventListener("focus", onBack);
      document.removeEventListener("visibilitychange", onBack);
    };
  }, []);

  // Stopping a shift from the tray opens its review on the Hours page.
  useEffect(() => {
    const stop = listen("timer-changed", (event) => event.payload && setView("Hours"));
    return () => { stop.then((unlisten) => unlisten()); };
  }, []);

  // Loads everything, and again whenever a sticky note changes.
  useEffect(() => {
    const load = () => refresh().catch((e) => setError(`Could not load your tasks. ${e}`));
    load();
    const stops = ["notes-changed", "tasks-changed"].map((name) => listen(name, load));
    return () => stops.forEach((stop) => stop.then((unlisten) => unlisten()));
  }, []);

  function go(next) {
    setView(next);
    // An unsaved new note saves itself on the way out, so it must not stay open as new.
    if (openNote && !openNote.id) setOpenNote(null);
    setQuery("");
    setError("");
  }

  /** Opens a note by id, or starts a new one with null. Undefined closes the open note. */
  function showNote(id) {
    if (id && id === openNote?.id) return;
    noteKey.current += 1;
    setOpenNote(id === undefined ? null : { key: noteKey.current, id });
  }

  function goToNote(id) {
    go("Notes");
    showNote(id);
  }

  async function noteSaved(key, id) {
    setOpenNote((open) => (open?.key === key && open.id !== id ? { key, id } : open));
    try {
      await refresh();
      setError("");
    } catch (e) {
      setError(`Could not load your notes. ${e}`);
    }
  }

  function startNewTask() {
    // Pages without a new task form lead to My tasks.
    if (newTaskInput.current) {
      newTaskInput.current.focus();
    } else {
      focusNewTask.current = true;
      go("My tasks");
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
    change("set_task_done", { id: task.id, done: !task.done, due: task.due_date }, "Could not update the task.");

  const toggleOffSeason = () =>
    change("set_off_season", { on: !offSeason }, "Could not change off season.");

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

  const archiveProject = (project, archived) =>
    change("set_project_archived", { id: project.id, archived }, "Could not archive the project.");

  const stepActions = {
    onAdd: (task, text) => change("add_step", { taskId: task.id, text }, "Could not add the step."),
    onToggle: (step) => change("set_step_done", { id: step.id, done: !step.done }, "Could not update the step."),
    onDelete: (step) => change("delete_step", { id: step.id }, "Could not remove the step."),
  };

  const deleteProject = (project) =>
    change("delete_project", { id: project.id }, "Could not delete the project.");

  const all = tasks ?? [];
  const week = weekTotals(counts, today);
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
          notes={notes.filter((n) => n.task_id === task.id)}
          steps={steps.filter((s) => s.task_id === task.id)}
          stepActions={stepActions}
          onOpenNote={goToNote}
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
    const projectNotes = project ? notes.filter((n) => n.project_id === project.id) : [];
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
        {projectNotes.length > 0 && (
          <div className="group">
            <h2>Notes <span className="muted count">{projectNotes.length}</span></h2>
            <NoteList notes={projectNotes} today={today} onOpen={goToNote} />
          </div>
        )}
      </section>
    );
  }

  const found = search ? searchAll(search, { tasks: all, steps, projects, notes, events: calendar.events }) : null;

  function page() {
    if (found) {
      return (
        <SearchResults found={found} today={today} calendar={calendar} renderTasks={list}
          onOpenProject={(p) => go(p.id)} onOpenNote={goToNote} />
      );
    }
    if (view === "Dashboard") return dashboard();
    if (view === "Projects") {
      return (
        <ProjectsPage
          projects={projects.filter((p) => matches(p.name))}
          searching={Boolean(search)}
          onAdd={addProject}
          onOpen={(p) => go(p.id)}
          onRename={renameProject}
          onArchive={archiveProject}
          onDelete={deleteProject}
        />
      );
    }
    if (view === "Hours") {
      return (
        <HoursPage hours={hours} today={today} tab={hoursTab} cycleId={hoursCycle} onTab={setHoursTab}
          onOpenCycle={(id) => { setHoursCycle(id); setHoursTab("Cycle"); }} />
      );
    }
    if (view === "Settings") return <SettingsPage calendar={calendar} update={update} onError={setError} name={name ?? ""} onName={setName} />;
    if (view === "Calendar") {
      return (
        <CalendarPage
          calendar={calendar}
          tasks={all}
          now={now}
          today={today}
          search={search}
          error={error}
          onClearError={() => setError("")}
          renderTasks={list}
          onOpenSettings={() => go("Settings")}
        />
      );
    }
    if (view === "Templates") return <TemplatesPage onError={setError} />;
    if (view === "Notes") {
      return (
        <NotesPage
          notes={notes}
          open={openNote}
          today={today}
          search={search}
          projects={projects}
          tasks={all}
          onOpen={showNote}
          onSaved={noteSaved}
          onError={setError}
        />
      );
    }
    return taskList();
  }

  function subtitle() {
    if (!tasks) return null;
    if (found) {
      const n = found.tasks.length + found.projects.length + found.notes.length + found.events.length;
      return `${n} ${n === 1 ? "result" : "results"} for "${query.trim()}".`;
    }
    if (project) return <Progress project={project} />;
    if (view === "Dashboard") return summaryText(forToday.length, openToday);
    if (view === "Projects") {
      const active = projects.filter((p) => !p.archived).length;
      return `${active} active ${active === 1 ? "project" : "projects"}.`;
    }
    if (view === "Calendar") return "Events, and tasks with a due date.";
    if (view === "Settings") return null;
    if (view === "Hours") return "Billing cycles run from the 9th to the 23rd and the 24th to the 8th.";
    if (view === "Templates") return "Type a short keyword in any app, and it turns into the full text.";
    if (view === "Notes") return `${notes.length} ${notes.length === 1 ? "note" : "notes"}.`;
    return `${openTotal} open ${openTotal === 1 ? "task" : "tasks"}.`;
  }

  const navButton = (id, name) => {
    const NavIcon = ICONS[id] ?? ProjectIcon;
    return (
      <button key={id} className="nav-item" aria-current={view === id ? "page" : undefined} onClick={() => go(id)}>
        <NavIcon />
        <span className="nav-name">{name}</span>
      </button>
    );
  };

  const searchLabel = "Search everything";

  return (
    <div className="app">
      <nav className="sidebar" aria-label="Main">
        <div className="app-name"><Logo />Redflow</div>
        <button className="primary" onClick={startNewTask}><span className="plus-badge"><PlusIcon /></span>New task</button>
        {VIEWS.map((name) => navButton(name, name))}
        {projects.some((p) => !p.archived) && <div className="nav-heading">Active projects</div>}
        {projects.filter((p) => !p.archived || p.id === view).map((p) => navButton(p.id, p.name))}
        <div className="nav-bottom">
          <div className="season">
            <button className="nav-item season-switch" role="switch" aria-checked={offSeason}
              aria-describedby="season-tip" onClick={toggleOffSeason}>
              <span className="switch-track" aria-hidden="true"><span className="switch-knob" /></span>
              <span className="nav-name">Off season</span>
            </button>
            <span id="season-tip" className="season-tip" role="tooltip">
              {offSeason
                ? "On: daily tasks marked \"Pause in off season\" are greyed out, with no reminders. Turn off to bring them back."
                : "Turn on when no class is running. Daily tasks marked \"Pause in off season\" are greyed out, with no reminders, until you turn it off."}
            </span>
          </div>
          {navButton("Settings", "Settings")}
        </div>
      </nav>

      <main>
        <header>
          <div className="heading">
            <div className="muted">
              {now.toLocaleDateString("en-US", { weekday: "long", month: "long", day: "numeric" })}
            </div>
            <h1>{found ? "Search" : project ? project.name : view === "Dashboard" ? `${greeting(now)}${name ? `, ${name}` : ""}` : view}</h1>
            {!found && !project && view === "Dashboard" && name === "" && (
              <button className="quiet add-name" onClick={() => go("Settings")}>Add your name</button>
            )}
            <div className="muted">{subtitle()}</div>
          </div>
          <div className="search-box">
            <SearchIcon />
            <input
              ref={searchInput}
              className="search"
              type="search"
              title="Ctrl+F"
              onKeyDown={(e) => e.key === "Escape" && setQuery("")}
              aria-label={searchLabel}
              placeholder={searchLabel}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
          </div>
        </header>

        <UpdateNotice update={update} />
        {error && <div className="error" role="alert"><WarningIcon /><span>{error}</span></div>}

        {!found && view === "Dashboard" && tasks && <SummaryCards tasks={tasks} today={today} week={week} />}
        {!found && view === "Dashboard" && tasks && <OverduePlan tasks={tasks} today={today} onUpdate={updateTask} />}
        {!found && view === "Dashboard" && <ShiftTimer hours={hours} />}
        {!found && view === "Dashboard" && hours.report && (
          <WeekCard report={hours.report} onOpen={() => { setHoursTab("Week"); go("Hours"); }} />
        )}
        {!found && view === "Dashboard" && <TodayEvents calendar={calendar} today={today} />}
        {page()}
        {!found && view === "Dashboard" && tasks && <WeekChart week={week} today={today} />}
      </main>
    </div>
  );
}
