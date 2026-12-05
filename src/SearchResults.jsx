import { NoteList } from "./NotesPage";
import { dayHeading, eventDays } from "./calendar";
import { EventRow } from "./events";

const count = (n, one) => `${n} ${one}${n === 1 ? "" : "s"}`;

/** Whether any of the texts contains the search, ignoring capitals. `search` is already lowercase. */
export const matchesAny = (search, ...texts) => texts.some((text) => (text ?? "").toLowerCase().includes(search));

/** Everything that matches the search box: tasks, projects, notes and calendar events. */
export function searchAll(search, { tasks, steps, projects, notes, events }) {
  const stepMatches = new Set(steps.filter((s) => matchesAny(search, s.text)).map((s) => s.task_id));
  return {
    tasks: tasks.filter((t) => matchesAny(search, t.title) || stepMatches.has(t.id)),
    projects: projects.filter((p) => matchesAny(search, p.name)),
    notes: notes.filter((n) => matchesAny(search, n.title, n.body, n.link_name)),
    events: events.filter((e) => matchesAny(search, e.title, e.location)),
  };
}

export default function SearchResults({ found, today, calendar, renderTasks, onOpenProject, onOpenNote }) {
  const total = found.tasks.length + found.projects.length + found.notes.length + found.events.length;
  if (total === 0) {
    return <section className="card"><div className="muted">Nothing matches your search.</div></section>;
  }
  return (
    <section className="card" aria-label="Search results">
      {found.tasks.length > 0 && (
        <div className="group">
          <h2>Tasks <span className="muted count">{found.tasks.length}</span></h2>
          {renderTasks(found.tasks)}
        </div>
      )}
      {found.projects.length > 0 && (
        <div className="group">
          <h2>Projects <span className="muted count">{found.projects.length}</span></h2>
          <ul className="note-list">
            {found.projects.map((p) => (
              <li key={p.id}>
                <button onClick={() => onOpenProject(p)}>
                  <span className="title">{p.name}</span>
                  <span className="details">
                    <span>{count(p.total - p.done, "open task")}</span>
                    {p.archived && <span>Archived</span>}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
      {found.notes.length > 0 && (
        <div className="group">
          <h2>Notes <span className="muted count">{found.notes.length}</span></h2>
          <NoteList notes={found.notes} today={today} showLink onOpen={onOpenNote} />
        </div>
      )}
      {found.events.length > 0 && (
        <div className="group">
          <h2>Events <span className="muted count">{found.events.length}</span></h2>
          <ul>
            {found.events.map((event) => {
              const day = eventDays(event)[0];
              return (
                <li key={`${event.calendar_id} ${event.id}`}>
                  <div className="muted search-day">{dayHeading(day, today)}</div>
                  <ul>
                    <EventRow event={event} day={day} calendars={calendar.calendars}
                      onUpdate={calendar.updateEvent} onDelete={calendar.deleteEvent} onRespond={calendar.respond} />
                  </ul>
                </li>
              );
            })}
          </ul>
        </div>
      )}
    </section>
  );
}
