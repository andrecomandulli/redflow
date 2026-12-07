import { useState } from "react";
import NoteEditor from "../NoteEditor";
import { NoteList } from "../NotesPage";
import { PlusBig, ScreenHead } from "./parts";

/** All notes, newest first. `openId` is a note's id, "new" for a new one, or nothing for the list. */
export default function NotesScreen({ notes, projects, tasks, today, openId, onOpen, onBack, onSaved, onError }) {
  const [search, setSearch] = useState("");

  if (openId) {
    return (
      <main className="ph-screen ph-note">
        <ScreenHead title={openId === "new" ? "New note" : "Note"} onBack={onBack} />
        <NoteEditor phone noteId={openId === "new" ? null : openId} projects={projects} tasks={tasks}
          onSaved={onSaved} onDeleted={() => { onSaved(); onBack(); }} onError={onError} />
      </main>
    );
  }

  const term = search.trim().toLowerCase();
  const visible = notes.filter((n) => [n.title, n.body, n.link_name ?? ""].some((text) => text.toLowerCase().includes(term)));
  return (
    <main className="ph-screen">
      <ScreenHead title="Notes" onBack={onBack} />
      {notes.length > 3 && (
        <input className="ph-input ph-search" type="search" aria-label="Search notes" placeholder="Search notes"
          value={search} onChange={(e) => setSearch(e.target.value)} />
      )}
      <div className="ph-notes">
        <NoteList notes={visible} today={today} showLink onOpen={onOpen} />
      </div>
      {visible.length === 0 && <p className="ph-muted ph-empty">{notes.length ? "No notes match." : "No notes yet."}</p>}
      <div className="ph-foot">
        <button className="ph-button primary wide" onClick={() => onOpen(null)}><PlusBig />New note</button>
      </div>
    </main>
  );
}
