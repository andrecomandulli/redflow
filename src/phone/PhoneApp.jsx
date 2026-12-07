import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { isForToday, toDay } from "../dates";
import { useHours } from "../useHours";
import { WarningIcon } from "../icons";
import Home from "./Home";
import TasksScreen from "./TasksScreen";
import NotesScreen from "./NotesScreen";
import HoursScreen from "./HoursScreen";
import { KindsScreen, PayIssuesScreen, RateChangesScreen } from "./HoursLists";
import SettingsScreen from "./SettingsScreen";
import AdminScreen from "./AdminScreen";
import { AddSheet, TaskSheet } from "./TaskSheets";
import ShiftEnded from "./ShiftEnded";
import { scheduleReminders } from "./reminders";
import { usePhoneUpdate } from "./usePhoneUpdate";
import { usePhoneCalendar } from "./usePhoneCalendar";
import { CalendarScreen } from "./CalendarScreens";
import { UpdateBar } from "./Updates";
import "./phone.css";

const HOME = { name: "home" };

/** Redflow on a phone: a home of tiles, with Tasks, Notes, Hours and Settings one tap away.
 * Each screen and sheet is a step in the page history, so the phone's Back button closes it. */
export default function PhoneApp() {
  const [screen, setScreen] = useState(HOME);
  const [now, setNow] = useState(() => new Date());
  const [tasks, setTasks] = useState(null);
  const [projects, setProjects] = useState([]);
  const [notes, setNotes] = useState([]);
  const [steps, setSteps] = useState([]);
  const [name, setName] = useState(null);
  const [offSeason, setOffSeason] = useState(false);
  const [error, setError] = useState("");
  const hours = useHours(setError);
  const update = usePhoneUpdate();
  const calendar = usePhoneCalendar();
  const today = toDay(now);

  useEffect(() => {
    window.history.replaceState(HOME, "");
    const onBack = (event) => setScreen(event.state ?? HOME);
    window.addEventListener("popstate", onBack);
    return () => window.removeEventListener("popstate", onBack);
  }, []);

  useEffect(() => {
    const timer = setInterval(() => setNow(new Date()), 60_000);
    return () => clearInterval(timer);
  }, []);

  async function refresh() {
    const [nextTasks, nextProjects, nextNotes, nextSteps, nextName, nextOffSeason] = await Promise.all([
      invoke("list_tasks"), invoke("list_projects"), invoke("list_notes"), invoke("list_steps"),
      invoke("your_name"), invoke("off_season"),
    ]);
    setTasks(nextTasks);
    setProjects(nextProjects);
    setNotes(nextNotes);
    setSteps(nextSteps);
    setName(nextName);
    setOffSeason(nextOffSeason);
  }

  useEffect(() => {
    const load = () => refresh().catch((e) => setError(`Could not load your tasks. ${e}`));
    load();
    const stops = ["notes-changed", "tasks-changed"].map((event) => listen(event, load));
    return () => stops.forEach((stop) => stop.then((unlisten) => unlisten()));
  }, []);

  // A new day brings back the daily tasks ticked yesterday.
  useEffect(() => {
    refresh().catch(() => {});
    hours.refresh().catch(() => {});
  }, [today]);

  // The reminder alarms say what is due, so they are set again whenever the tasks change, and when the
  // app comes back to the front (a new day, or changes made on the PC).
  useEffect(() => {
    if (tasks === null) return undefined;
    const timer = setTimeout(() => scheduleReminders().catch(() => {}), 1500);
    return () => clearTimeout(timer);
  }, [tasks]);
  useEffect(() => {
    const onShow = () => {
      if (document.visibilityState !== "visible") return;
      setNow(new Date());
      refresh().catch(() => {});
      hours.refresh().catch(() => {});
    };
    document.addEventListener("visibilitychange", onShow);
    return () => document.removeEventListener("visibilitychange", onShow);
  }, []);

  /** Opens a screen, or a sheet over the current one, as a new step Back can undo. */
  function open(next) {
    window.history.pushState(next, "");
    setScreen(next);
    setError("");
  }
  const back = () => window.history.back();
  /** Changes the current step instead of adding one, like moving to another pay cycle. */
  function replace(next) {
    window.history.replaceState(next, "");
    setScreen(next);
  }
  const openSheet = (sheet) => open({ ...screen, sheet });

  /** Runs one change and reloads. Returns whether it worked. */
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

  const actions = {
    toggle: (task) => change("set_task_done", { id: task.id, done: !task.done, due: task.due_date }, "Could not update the task."),
    add: (details) => change("add_task", { details }, "Could not save the task."),
    update: (task, details) => change("update_task", { id: task.id, details }, "Could not save the change."),
    remove: (task) => change("delete_task", { id: task.id }, "Could not delete the task."),
    steps: {
      onAdd: (task, text) => change("add_step", { taskId: task.id, text }, "Could not add the step."),
      onToggle: (step) => change("set_step_done", { id: step.id, done: !step.done }, "Could not update the step."),
      onDelete: (step) => change("delete_step", { id: step.id }, "Could not remove the step."),
    },
    openTask: (task) => openSheet({ kind: "task", id: task.id }),
  };

  const all = tasks ?? [];
  const forToday = all.filter((t) => isForToday(t, today));
  const shared = { today, tasks: all, steps, actions, onBack: back };

  function page() {
    switch (screen.name) {
      case "tasks": return <TasksScreen {...shared} forToday={forToday} onAdd={() => openSheet({ kind: "add" })} />;
      case "notes":
        return (
          <NotesScreen notes={notes} projects={projects} tasks={all} today={today} openId={screen.note}
            onOpen={(id) => open({ name: "notes", note: id ?? "new" })} onBack={back}
            onSaved={() => refresh().catch(() => {})} onError={setError} />
        );
      case "hours": return <HoursScreen hours={hours} today={today} screen={screen} open={open} replace={replace} onBack={back} />;
      case "rate-changes": return <RateChangesScreen hours={hours} screen={screen} open={open} onBack={back} />;
      case "pay-issues": return <PayIssuesScreen hours={hours} screen={screen} open={open} onBack={back} />;
      case "admin": return <AdminScreen onBack={back} />;
      case "calendar": return <CalendarScreen calendar={calendar} today={today} onBack={back} />;
      case "kinds": return <KindsScreen hours={hours} screen={screen} open={open} onBack={back} />;
      case "settings":
        return (
          <SettingsScreen name={name ?? ""} onName={setName} offSeason={offSeason} hours={hours} update={update} calendar={calendar} onBack={back}
            onOpen={(next) => open({ name: next })} onError={setError}
            onOffSeason={() => change("set_off_season", { on: !offSeason }, "Could not change off season.")} />
        );
      default:
        return (
          <Home now={now} name={name} notes={notes} hours={hours} calendar={calendar} forToday={forToday} actions={actions} loaded={tasks !== null}
            onOpen={(next) => open({ name: next })} onAdd={() => openSheet({ kind: "add" })} />
        );
    }
  }

  function sheet() {
    const open_ = screen.sheet;
    if (open_?.kind === "add") return <AddSheet today={today} projects={projects} onAdd={actions.add} onClose={back} />;
    if (open_?.kind !== "task") return null;
    const task = all.find((t) => t.id === open_.id);
    if (!task) return null;
    return (
      <TaskSheet key={task.id} task={task} today={today} projects={projects} steps={steps.filter((s) => s.task_id === task.id)}
        actions={actions} onClose={back} />
    );
  }

  return (
    <div className="phone">
      {error && <div className="ph-error" role="alert"><WarningIcon /><span>{error}</span></div>}
      {screen.name === "home" && <UpdateBar update={update} />}
      {page()}
      {sheet()}
      <ShiftEnded hours={hours} />
    </div>
  );
}
