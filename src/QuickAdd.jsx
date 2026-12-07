import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { addDays } from "./calendar";
import { toDay } from "./dates";

/** The best matches first: keyword starts with the search, then keyword, name or text has it. */
export function rankPicks(picks, query) {
  const q = query.trim().toLowerCase();
  if (!q) return picks;
  const score = (p) => {
    const keyword = p.keyword.toLowerCase();
    if (keyword.startsWith(q)) return 0;
    if (keyword.includes(q)) return 1;
    if (p.name.toLowerCase().includes(q)) return 2;
    if (p.body.toLowerCase().includes(q)) return 3;
    return null;
  };
  return picks.map((p) => [score(p), p]).filter(([s]) => s !== null).sort((a, b) => a[0] - b[0]).map(([, p]) => p);
}

/** The Templates tab: type to find one, arrows to choose, Enter pastes it where you were typing. */
function TemplatePicker({ picks, query, onQuery, chosen, onChoose, onPick, inputRef }) {
  const list = useRef(null);
  useEffect(() => {
    list.current?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" });
  }, [chosen]);
  function keys(event) {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      onChoose(Math.min(Math.max(chosen + step, 0), Math.max(picks.length - 1, 0)));
    }
  }
  return (
    <div className="picker">
      <input ref={inputRef} autoFocus className="title-input" aria-label="Find a template" placeholder="Find a template"
        role="combobox" aria-expanded="true" aria-controls="picker-list" aria-activedescendant={picks[chosen] ? `pick-${picks[chosen].id}` : undefined}
        value={query} onChange={(e) => onQuery(e.target.value)} onKeyDown={keys} />
      <ul id="picker-list" ref={list} className="picker-list" role="listbox" aria-label="Templates">
        {picks.map((p, i) => (
          <li key={p.id} id={`pick-${p.id}`} role="option" aria-selected={i === chosen}
            onMouseMove={() => i !== chosen && onChoose(i)} onMouseDown={(e) => { e.preventDefault(); onPick(p); }}>
            <span className="picker-top"><code className="template-key">{p.keyword}</code>{p.name && <span>{p.name}</span>}
              {p.group && <span className="muted picker-group">{p.group}</span>}</span>
            <span className="muted picker-text">{p.body.split("\n")[0]}</span>
          </li>
        ))}
      </ul>
      {picks.length === 0 && (
        <div className="muted picker-empty">{query.trim() ? "No templates match." : "No templates yet. Add them on the Templates page."}</div>
      )}
    </div>
  );
}

const WHEN = [["", "No date"], ["today", "Today"], ["tomorrow", "Tomorrow"]];
const WORKED_ON = [["0", "Today"], ["-1", "Yesterday"]];

/**
 * The small window that Ctrl+Shift+Space opens from any program. Enter adds, Escape closes.
 * It pastes a template where you were typing, adds a task, or logs hours on the Hours page.
 * Settings picks the tab it opens on.
 */
export default function QuickAdd() {
  const [mode, setMode] = useState("templates");
  const [picks, setPicks] = useState([]);
  const [query, setQuery] = useState("");
  const [chosen, setChosen] = useState(0);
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
    const loadPicks = () => invoke("picker_templates").then(setPicks).catch(() => {});
    loadPicks();
    invoke("quick_add_opens").then(setMode).catch(() => {});
    const stop = listen("quick-add-open", (event) => {
      setMode(event.payload ?? "task");
      setTitle("");
      setDuration("");
      setQuery("");
      setChosen(0);
      setError("");
      loadPicks();
      setTimeout(() => input.current?.focus());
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
    if (next !== mode) invoke("quick_add_place", { near: next === "templates" });
    setMode(next);
    setError("");
    setTimeout(() => input.current?.focus());
  }

  const shown = rankPicks(picks, query).slice(0, 50);

  async function pick(template) {
    if (!template) return;
    try {
      await invoke("use_template", { id: template.id });
    } catch (e) {
      setError(String(e));
    }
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
    if (mode === "templates") return pick(shown[chosen]);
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
    <form className={mode === "templates" ? "quick-add picking" : "quick-add"} onSubmit={submit}
      onKeyDown={(e) => e.key === "Escape" && close()}>
      {mode === "templates" ? (
        <TemplatePicker picks={shown} query={query} onQuery={(q) => { setQuery(q); setChosen(0); }}
          chosen={Math.min(chosen, Math.max(shown.length - 1, 0))} onChoose={setChosen} onPick={pick} inputRef={input} />
      ) : mode === "task" ? (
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
        <div className="modes" role="group" aria-label="Show">
          <button type="button" className="quiet" aria-pressed={mode === "templates"} onClick={() => choose("templates")}>Templates</button>
          <button type="button" className="quiet" aria-pressed={mode === "task"} onClick={() => choose("task")}>Task</button>
          <button type="button" className="quiet" aria-pressed={mode === "hours"} onClick={() => choose("hours")}>Hours</button>
        </div>
        {error
          ? <div className="error" role="alert">{error}</div>
          : <div className="muted">{mode === "templates" ? "Enter pastes it. Esc closes." : "Enter adds it to Redflow. Esc closes."}</div>}
      </div>
    </form>
  );
}
