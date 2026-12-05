import { useRef } from "react";
import { dayLabel } from "./dates";
import NoteEditor, { StickyNotice } from "./NoteEditor";

export function noteName(note) {
  return note.title.trim() || note.body.trim().split("\n")[0].slice(0, 80) || "Untitled note";
}

/** A list of notes. `activeId` marks the one that is open. */
export function NoteList({ notes, today, activeId, showLink, onOpen }) {
  return (
    <ul className="note-list">
      {notes.map((note) => (
        <li key={note.id}>
          <button aria-current={note.id === activeId ? "true" : undefined} onClick={() => onOpen(note.id)}>
            <span className="title">{noteName(note)}</span>
            <span className="details">
              <span>{dayLabel(note.updated_on, today)}</span>
              {showLink && note.link_name && <span>{note.link_name}</span>}
              {note.is_sticky && <span className="sticky-tag" data-color={note.color}>Sticky</span>}
            </span>
          </button>
        </li>
      ))}
    </ul>
  );
}

/** `open` is null, or { key, id } for the open note. A new note has no id until it is saved. */
export default function NotesPage({ notes, open, today, search, projects, tasks, onOpen, onSaved, onError }) {
  const newButton = useRef(null);
  const visible = notes.filter((n) =>
    [n.title, n.body, n.link_name ?? ""].some((text) => text.toLowerCase().includes(search)));

  const openSticky = open?.id && notes.find((n) => n.id === open.id && n.is_sticky);

  function afterDelete() {
    onOpen(undefined);
    onSaved(null, null);
    newButton.current?.focus();
  }

  return (
    <div className="notes">
      <section className="card" aria-label="All notes">
        <button ref={newButton} className="secondary" onClick={() => onOpen(null)}>New note</button>
        <NoteList notes={visible} today={today} activeId={open?.id} showLink onOpen={onOpen} />
        {search && visible.length === 0 && <div className="muted">No notes match your search.</div>}
      </section>
      {openSticky ? (
        <StickyNotice note={openSticky} onError={onError} />
      ) : open ? (
        <NoteEditor
          key={open.key}
          noteId={open.id}
          projects={projects}
          tasks={tasks}
          onSaved={(id) => onSaved(open.key, id)}
          onDeleted={afterDelete}
          onError={onError}
        />
      ) : (
        <div className="muted note-empty">
          {notes.length ? "Pick a note to read or change it." : "No notes yet. Start with New note."}
        </div>
      )}
    </div>
  );
}
