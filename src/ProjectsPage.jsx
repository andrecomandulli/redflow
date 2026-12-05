import { useRef, useState } from "react";
import { ConfirmDelete, RowButtons, useRowMode } from "./rows";

export function Progress({ project }) {
  const { name, done, total } = project;
  return (
    <div className="progress">
      <progress aria-label={`${name} progress`} value={done} max={total || 1} />
      <span className="muted">{total ? `${done} of ${total} done` : "No tasks yet"}</span>
    </div>
  );
}

function ProjectRow({ project, onOpen, onRename, onDelete }) {
  const row = useRowMode();
  const [name, setName] = useState("");

  function startEdit() {
    setName(project.name);
    row.open("edit");
  }

  function save(event) {
    event.preventDefault();
    const next = name.trim();
    if (next) row.run(() => onRename(project, next));
  }

  if (row.mode === "edit") {
    return (
      <li>
        <form className="row" onSubmit={save} onKeyDown={row.onKeyDown}>
          <input
            autoFocus
            className="title-input"
            aria-label="Project name"
            maxLength={100}
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
          <button className="secondary" type="submit" disabled={row.busy || !name.trim()}>Save</button>
          <button className="quiet" type="button" onClick={row.cancel}>Cancel</button>
        </form>
      </li>
    );
  }

  if (row.mode === "confirm") {
    return (
      <li>
        <ConfirmDelete
          row={row}
          question={`Delete the project "${project.name}"? Its tasks are kept, without a project.`}
          onDelete={() => onDelete(project)}
        />
      </li>
    );
  }

  return (
    <li>
      <div className="row">
        <button className="project-link" onClick={() => onOpen(project)}>{project.name}</button>
        <Progress project={project} />
        <RowButtons row={row} name={project.name} onEdit={startEdit} />
      </div>
    </li>
  );
}

export default function ProjectsPage({ projects, searching, onAdd, onOpen, onRename, onDelete }) {
  const [name, setName] = useState("");
  const [saving, setSaving] = useState(false);
  const input = useRef(null);

  async function submit(event) {
    event.preventDefault();
    const next = name.trim();
    if (!next || saving) return;
    setSaving(true);
    if (await onAdd(next)) setName("");
    setSaving(false);
    input.current?.focus();
  }

  async function remove(project) {
    const deleted = await onDelete(project);
    if (deleted) input.current?.focus();
    return deleted;
  }

  return (
    <section className="card" aria-label="All projects">
      <form onSubmit={submit}>
        <input
          ref={input}
          className="title-input"
          aria-label="New project name"
          placeholder="Add a project"
          maxLength={100}
          value={name}
          onChange={(e) => setName(e.target.value)}
        />
        <button className="secondary" type="submit" disabled={saving}>Add</button>
      </form>
      <ul>
        {projects.map((project) => (
          <ProjectRow key={project.id} project={project} onOpen={onOpen} onRename={onRename} onDelete={remove} />
        ))}
      </ul>
      {searching && projects.length === 0 && <div className="muted">No projects match your search.</div>}
    </section>
  );
}
