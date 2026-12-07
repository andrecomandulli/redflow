import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ConfirmDelete, useRowMode } from "./rows";
import TextEditor from "./TextEditor";
import { EmojiCard, SettingsCard, TemplatesSwitch, triggerName, useTemplateSettings } from "./TemplateSettings";

const SAVE_DELAY = 500;

/** Loads the templates and their groups, and reloads when they change. */
export function useTemplates(onError) {
  const [library, setLibrary] = useState(null);

  useEffect(() => {
    let current = true;
    const load = () =>
      invoke("list_templates")
        .then((loaded) => current && setLibrary(loaded))
        .catch((e) => current && onError(`Could not load the templates. ${e}`));
    load();
    const stop = listen("templates-changed", load);
    return () => {
      current = false;
      stop.then((unlisten) => unlisten());
    };
  }, []);

  return library;
}

// What each variable does, for the "Insert" menu. The text is put where the cursor is.
const VARIABLES = [
  ["Dates and times", [
    ["#{date}", "Today's date"],
    ["#{time}", "The time now"],
    ["#{dateTime}", "Date and time"],
    ["#{dateTime:yyyy-MM-dd}", "Date in your own format"],
    ["#{dateTime:+1d:yyyy-MM-dd}", "Tomorrow's date (shift by days, hours…)"],
  ]],
  ["Text", [
    ["#{clipboard}", "What you last copied"],
    ["#{cursor}", "Where the cursor ends up"],
    ["#{input:Your question?}", "Ask for a word when it's used"],
    ["#{combo:keyword}", "Another template"],
    ["#{upper:keyword}", "Another template, in CAPITALS"],
    ["#{lower:keyword}", "Another template, in small letters"],
    ["#{trim:keyword}", "Another template, without spaces around it"],
    ["#{envVar:USERNAME}", "A Windows setting, like your user name"],
  ]],
  ["Keys", [
    ["#{key:tab}", "Press a key (tab, enter…)"],
    ["#{shortcut:Ctrl+A}", "Press a shortcut"],
    ["#{delay:500}", "Wait (in thousandths of a second)"],
  ]],
  ["Advanced", [
    ["#{powershell:C:\\path\\script.ps1}", "Run a PowerShell file and use what it prints"],
  ]],
];

function VariableMenu({ editor }) {
  return (
    <select className="template-variables" aria-label="Insert a variable" value=""
      onChange={(e) => e.target.value && editor.chain().focus().insertContent(e.target.value).run()}>
      <option value="">Insert variable…</option>
      {VARIABLES.map(([heading, items]) => (
        <optgroup key={heading} label={heading}>
          {items.map(([text, meaning]) => <option key={text} value={text}>{meaning} — {text}</option>)}
        </optgroup>
      ))}
    </select>
  );
}

/** What is wrong with a keyword, or "" when it can be saved. Same rules as the app's own check. */
function keywordProblem(keyword) {
  const trimmed = keyword.trim();
  if (!trimmed) return "Type a keyword, the word you'll type to use this template.";
  if (/\s/.test(trimmed)) return "A keyword can't have spaces.";
  if ([...trimmed].length > 40) return "Keep the keyword to 40 characters or fewer.";
  return "";
}

const fromTemplate = (t) => ({
  keyword: t.keyword, name: t.name, groupId: t.group_id, body: t.body, html: t.html, loose: t.loose, enabled: t.enabled,
});

/** Edits one template, saving as you type. A `template` of null starts a new one. */
function TemplateEditor({ template, groups, groupId, onSaved, onDeleted }) {
  const row = useRowMode();
  const [values, setValues] = useState(() =>
    template ? fromTemplate(template)
      : { keyword: "", name: "", groupId, body: "", html: null, loose: false, enabled: true });
  const [status, setStatus] = useState("");
  const [problem, setProblem] = useState("");
  const id = useRef(template?.id ?? null);
  const latest = useRef(values);
  const saved = useRef(values);
  const timer = useRef(null);
  const queue = useRef(Promise.resolve());
  const closed = useRef(false);
  // The groups as they are now: one may be deleted while this template is open.
  const groupsNow = useRef(groups);
  groupsNow.current = groups;

  function enqueue(action) {
    const result = queue.current.then(action);
    queue.current = result.catch(() => {});
    return result;
  }

  function save() {
    clearTimeout(timer.current);
    enqueue(async () => {
      const details = latest.current;
      if (closed.current || details === saved.current) return;
      const wrong = keywordProblem(details.keyword);
      if (wrong) {
        setProblem(wrong);
        setStatus(id.current ? "Not saved" : "");
        return;
      }
      try {
        const groupId = groupsNow.current.some((g) => g.id === details.groupId) ? details.groupId : null;
        const sent = { ...details, groupId, keyword: details.keyword.trim(), name: details.name.trim() };
        if (id.current) await invoke("update_template", { id: id.current, details: sent });
        else id.current = await invoke("add_template", { details: sent });
        saved.current = details;
        setProblem("");
        if (latest.current === details) setStatus("Saved");
        onSaved(id.current);
      } catch (e) {
        setProblem(String(e));
        setStatus("Not saved");
      }
    });
  }

  // Saves at once when the template is closed, or when the window loses focus.
  useEffect(() => {
    window.addEventListener("blur", save);
    return () => {
      window.removeEventListener("blur", save);
      save();
    };
  }, []);

  function edit(change) {
    latest.current = { ...latest.current, ...change };
    setValues(latest.current);
    setStatus("Saving…");
    clearTimeout(timer.current);
    timer.current = setTimeout(save, SAVE_DELAY);
  }

  async function remove() {
    clearTimeout(timer.current);
    return enqueue(async () => {
      try {
        if (id.current) await invoke("delete_template", { id: id.current });
        closed.current = true;
        onDeleted();
        return true;
      } catch (e) {
        setProblem(`Could not delete the template. ${e}`);
        return false;
      }
    });
  }

  return (
    <section className="card template-editor" aria-label="Template">
      <div className="template-fields">
        <label>
          <span className="muted">Keyword</span>
          <input className="template-keyword" autoFocus={!template} maxLength={40} spellCheck={false}
            placeholder="/sig" aria-invalid={Boolean(problem) && Boolean(keywordProblem(values.keyword))}
            value={values.keyword} onChange={(e) => edit({ keyword: e.target.value })} />
        </label>
        <label className="template-name">
          <span className="muted">Name (optional)</span>
          <input maxLength={80} placeholder="Email signature" value={values.name}
            onChange={(e) => edit({ name: e.target.value })} />
        </label>
        <label>
          <span className="muted">Group</span>
          <select value={groups.some((g) => g.id === values.groupId) ? values.groupId : ""} onChange={(e) => edit({ groupId: e.target.value ? Number(e.target.value) : null })}>
            <option value="">No group</option>
            {groups.map((g) => <option key={g.id} value={g.id}>{g.name}</option>)}
          </select>
        </label>
      </div>
      {problem && <div className="template-problem" role="alert">{problem}</div>}
      <TextEditor values={values} html label="Template text" placeholder="The text the keyword turns into"
        onChange={edit} extra={(editor) => <VariableMenu editor={editor} />} />
      <div className="row template-options">
        <div className="modes" role="group" aria-label="When the keyword works">
          <button type="button" className="quiet" aria-pressed={!values.loose} title="Only when the keyword is typed as its own word"
            onClick={() => edit({ loose: false })}>Strict</button>
          <button type="button" className="quiet" aria-pressed={values.loose} title="Also when the keyword ends a longer word"
            onClick={() => edit({ loose: true })}>Loose</button>
        </div>
        <button type="button" className="quiet template-switch" role="switch" aria-checked={values.enabled}
          onClick={() => edit({ enabled: !values.enabled })}>
          <span className="switch-track" aria-hidden="true"><span className="switch-knob" /></span>
          {values.enabled ? "On" : "Off"}
        </button>
        <span className="muted note-status" role="status">{status}</span>
        {row.mode === "confirm" ? (
          <ConfirmDelete row={row} question="Delete this template? This can't be undone." onDelete={remove} />
        ) : (
          <button ref={row.deleteButton} className="quiet" aria-label="Delete template" onClick={() => row.open("confirm")}>
            Delete
          </button>
        )}
      </div>
      <p className="muted template-hint">
        {values.loose
          ? "Loose: works even at the end of a longer word, like \"mail/sig\"."
          : "Strict: works when the keyword is typed on its own, after a space or at the start of a line."}
      </p>
    </section>
  );
}

/** The group chips, with adding, renaming and deleting a group. */
function GroupChips({ groups, total, chosen, onChoose, onError }) {
  const row = useRowMode();
  const [naming, setNaming] = useState(null); // null, "new", or the id being renamed
  const [name, setName] = useState("");
  const group = groups.find((g) => g.id === chosen);

  function startNaming(which) {
    setNaming(which);
    setName(which === "new" ? "" : group.name);
  }

  async function saveName(event) {
    event.preventDefault();
    const text = name.trim();
    if (!text) return;
    try {
      if (naming === "new") onChoose(await invoke("add_template_group", { name: text }));
      else await invoke("rename_template_group", { id: naming, name: text });
      setNaming(null);
    } catch (e) {
      onError(String(e));
    }
  }

  async function remove() {
    try {
      await invoke("delete_template_group", { id: chosen });
      onChoose("all");
      return true;
    } catch (e) {
      onError(`Could not delete the group. ${e}`);
      return false;
    }
  }

  const chip = (id, label) => (
    <button key={id} className="quiet" aria-pressed={chosen === id} onClick={() => onChoose(id)}>{label}</button>
  );

  return (
    <div className="template-groups">
      <div className="modes" role="group" aria-label="Group">
        {chip("all", `All · ${total}`)}
        {groups.map((g) => chip(g.id, `${g.name} · ${g.count}`))}
        {naming !== "new" && (
          <button className="quiet" aria-label="Add a group" title="Add a group" onClick={() => startNaming("new")}>+ Group</button>
        )}
      </div>
      {naming !== null && (
        <form className="row" onSubmit={saveName} onKeyDown={(e) => e.key === "Escape" && setNaming(null)}>
          <input autoFocus maxLength={40} aria-label="Group name" placeholder="Group name" value={name}
            onChange={(e) => setName(e.target.value)} />
          <button className="secondary" type="submit" disabled={!name.trim()}>{naming === "new" ? "Add" : "Rename"}</button>
          <button className="quiet" type="button" onClick={() => setNaming(null)}>Cancel</button>
        </form>
      )}
      {group && naming === null && (row.mode === "confirm" ? (
        <ConfirmDelete row={row} label="Delete group"
          question={`Delete the group "${group.name}"? Its templates stay, without a group.`} onDelete={remove} />
      ) : (
        <div className="row">
          <button className="quiet" onClick={() => startNaming(group.id)}>Rename group</button>
          <button ref={row.deleteButton} className="quiet" onClick={() => row.open("confirm")}>Delete group</button>
        </div>
      ))}
    </div>
  );
}

/** After a file is picked: what's in it, and where to put it. */
function ImportCard({ file, groups, onDone, onCancel }) {
  const [name, contents] = file;
  const [into, setInto] = useState(contents.has_groups ? "file" : "");
  const [replace, setReplace] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  const count = contents.rows.length;

  async function run() {
    setBusy(true);
    try {
      const done = await invoke("import_templates", {
        rows: contents.rows,
        into: { groupId: into && into !== "file" ? Number(into) : null, keepFileGroups: into === "file", replace },
      });
      onDone(done);
    } catch (e) {
      setProblem(String(e));
      setBusy(false);
    }
  }

  return (
    <section className="card template-import" aria-label="Import templates">
      <h2>Import from {name}</h2>
      <p>{count === 0 ? "No templates were found in this file." : `${count} ${count === 1 ? "template" : "templates"} found.`}</p>
      {contents.skipped.length > 0 && (
        <details>
          <summary>{contents.skipped.length} left out</summary>
          <ul className="template-skipped">{contents.skipped.map((s) => <li key={s}>{s}</li>)}</ul>
        </details>
      )}
      {count > 0 && (
        <>
          <label className="row">
            <span>Put them in</span>
            <select value={into} onChange={(e) => setInto(e.target.value)}>
              {contents.has_groups && <option value="file">The groups the file says</option>}
              <option value="">No group</option>
              {groups.map((g) => <option key={g.id} value={g.id}>{g.name}</option>)}
            </select>
          </label>
          <fieldset className="template-replace">
            <legend>If a keyword is already used</legend>
            <label><input type="radio" checked={!replace} onChange={() => setReplace(false)} /> Keep mine</label>
            <label><input type="radio" checked={replace} onChange={() => setReplace(true)} /> Replace with the file's</label>
          </fieldset>
        </>
      )}
      {problem && <div className="template-problem" role="alert">{problem}</div>}
      <div className="row">
        {count > 0 && <button className="primary" disabled={busy} onClick={run}>Import</button>}
        <button className="quiet" disabled={busy} onClick={onCancel}>Cancel</button>
      </div>
    </section>
  );
}

const plural = (n, word) => `${n} ${n === 1 ? word : `${word}s`}`;

function importMessage({ added, replaced, kept }) {
  const parts = [`${plural(added, "template")} added`];
  if (replaced) parts.push(`${replaced} replaced`);
  if (kept) parts.push(`${kept} kept as they were`);
  return `Imported: ${parts.join(", ")}.`;
}

/** The Templates page: text that a short keyword turns into, typed in any app (PC only). */
export default function TemplatesPage({ onError }) {
  const library = useTemplates(onError);
  const [group, setGroup] = useState("all");
  const [filter, setFilter] = useState("");
  const [open, setOpen] = useState(null); // null, or { key, id } — a new template has no id yet
  const [file, setFile] = useState(null);
  const [message, setMessage] = useState("");
  const [panel, setPanel] = useState(null); // null, "settings" or "emoji"
  const [settings, saveSettings] = useTemplateSettings(onError);
  const newButton = useRef(null);

  if (!library || !settings) return <div className="muted">Loading templates…</div>;

  const { groups, templates } = library;
  const text = filter.trim().toLowerCase();
  const visible = templates.filter((t) =>
    (group === "all" || t.group_id === group)
    && (!text || [t.keyword, t.name, t.body].some((s) => s.toLowerCase().includes(text))));
  const openTemplate = open?.id ? templates.find((t) => t.id === open.id) : null;
  const groupName = (id) => groups.find((g) => g.id === id)?.name;

  function startNew() {
    setOpen({ key: Date.now(), id: null });
  }

  async function pickFile() {
    setMessage("");
    try {
      const picked = await invoke("read_template_file");
      if (picked) setFile(picked);
    } catch (e) {
      onError(String(e));
    }
  }

  async function exportShown() {
    setMessage("");
    try {
      const everything = group === "all" && !text;
      const saved = await invoke("export_templates", { ids: everything ? [] : visible.map((t) => t.id) });
      if (saved) setMessage(`Saved ${plural(everything ? templates.length : visible.length, "template")} to ${saved}.`);
    } catch (e) {
      onError(String(e));
    }
  }

  return (
    <div className="templates">
      <div className="row template-top">
        <input type="search" className="template-filter" aria-label="Find a template" placeholder="Find a template"
          value={filter} onChange={(e) => setFilter(e.target.value)} />
        <button ref={newButton} className="primary" onClick={startNew}>+ Template</button>
        <button className="secondary" onClick={pickFile}>Import</button>
        <button className="secondary" disabled={visible.length === 0} onClick={exportShown}
          title={group === "all" && !text ? "Save all templates to a file" : "Save the templates shown to a file"}>
          Export
        </button>
        <button className="secondary" aria-pressed={panel === "emoji"} onClick={() => setPanel(panel === "emoji" ? null : "emoji")}>Emoji</button>
        <button className="secondary" aria-pressed={panel === "settings"} onClick={() => setPanel(panel === "settings" ? null : "settings")}>Settings</button>
        <TemplatesSwitch on={settings.on} onChange={(on) => saveSettings({ on }).catch((e) => onError(String(e)))} />
      </div>
      {!settings.on && (
        <div className="template-off" role="status">
          Templates are off on this PC, so keywords and emoji stay as you type them. The picker still works.
        </div>
      )}
      {panel === "settings" && <SettingsCard settings={settings} onSave={saveSettings} onClose={() => setPanel(null)} />}
      {panel === "emoji" && <EmojiCard settings={settings} onClose={() => setPanel(null)} />}
      {message && <div className="muted" role="status">{message}</div>}
      <GroupChips groups={groups} total={templates.length} chosen={group} onChoose={setGroup} onError={onError} />
      {file && (
        <ImportCard file={file} groups={groups} onCancel={() => setFile(null)}
          onDone={(done) => { setFile(null); setMessage(importMessage(done)); }} />
      )}
      <div className="notes">
        <section className="card" aria-label="Templates">
          <ul className="note-list template-list">
            {visible.map((t) => (
              <li key={t.id} className={t.enabled ? undefined : "off"}>
                <button aria-current={t.id === open?.id ? "true" : undefined} onClick={() => setOpen({ key: t.id, id: t.id })}>
                  <span className="title"><code className="template-key">{t.keyword}</code>{t.name && ` ${t.name}`}</span>
                  <span className="details">
                    <span className="template-preview">{t.body.split("\n")[0] || "Empty"}</span>
                    {group === "all" && t.group_id && <span>{groupName(t.group_id)}</span>}
                    {!t.enabled && <span>Off</span>}
                  </span>
                </button>
              </li>
            ))}
          </ul>
          {visible.length === 0 && (
            <div className="muted">
              {templates.length === 0 ? "No templates yet. Start with + Template, or import a file."
                : text ? "No templates match." : "No templates in this group."}
            </div>
          )}
        </section>
        {/* The template is only read when the editor opens, so a new one stays open while the list catches up. */}
        {open ? (
          <TemplateEditor
            key={open.key}
            template={openTemplate}
            groups={groups}
            groupId={group === "all" ? null : group}
            onSaved={(id) => setOpen((now) => (now?.key === open.key ? { ...now, id } : now))}
            onDeleted={() => { setOpen(null); newButton.current?.focus(); }}
          />
        ) : (
          <div className="muted note-empty">
            {triggerName(settings.trigger)
              ? `Type a keyword in any app, then press ${triggerName(settings.trigger)}, and Redflow swaps it for the template's text.`
              : "Type a keyword in any app and Redflow swaps it for the template's text."} Pick a template to change it.
          </div>
        )}
      </div>
    </div>
  );
}
