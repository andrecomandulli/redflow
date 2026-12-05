import { useState } from "react";
import { addDays, clock, dayHeading, eventsOn } from "./calendar";
import { toDay } from "./dates";
import { AddEvent, EventRow } from "./events";

const DAYS_AT_A_TIME = 14;
// The local copy reaches a year ahead. See sync_range in calendar.rs.
const MOST_DAYS = 365;

function EventList({ events, day, calendar }) {
  return (
    <ul>
      {events.map((event) => (
        <EventRow
          key={`${event.calendar_id} ${event.id}`}
          event={event}
          day={day}
          calendars={calendar.calendars}
          onUpdate={calendar.updateEvent}
          onDelete={calendar.deleteEvent}
        />
      ))}
    </ul>
  );
}

/** When the events were last updated, and what is wrong if they could not be. */
export function SyncState({ calendar }) {
  if (calendar.syncing) return <span className="muted" role="status">Updating…</span>;
  const at = calendar.synced_at && new Date(calendar.synced_at);
  const when = at && (toDay(at) === toDay(new Date()) ? clock(at) : at.toLocaleDateString("en-US", { month: "short", day: "numeric" }));
  return (
    <span className={calendar.syncProblem ? "sync-problem" : "muted"} role="status">
      {calendar.syncProblem} {when ? `Last updated ${when}.` : "Not updated yet."}
    </span>
  );
}

/** Today's events on the dashboard. Hidden until Google Calendar is connected. */
export function TodayEvents({ calendar, today }) {
  if (!calendar.signed_in && calendar.calendars.length === 0) return null;
  const events = eventsOn(calendar.events, today);
  return (
    <section className="card" aria-labelledby="events-heading">
      <div className="card-head">
        <h2 id="events-heading">Today's events</h2>
        <SyncState calendar={calendar} />
      </div>
      {events.length > 0
        ? <EventList events={events} day={today} calendar={calendar} />
        : <div className="muted">No events today.</div>}
    </section>
  );
}

/** Coming days with their events and the unfinished tasks due on them. */
export default function CalendarPage({ calendar, tasks, today, search, renderTasks, onOpenSettings }) {
  const [adding, setAdding] = useState(false);
  const [length, setLength] = useState(DAYS_AT_A_TIME);
  const editable = calendar.calendars.filter((c) => c.can_edit && c.shown);
  const connected = calendar.signed_in || calendar.calendars.length > 0;
  const matches = (...texts) => texts.some((text) => text.toLowerCase().includes(search));
  const events = calendar.events.filter((e) => matches(e.title, e.location));
  const due = tasks.filter((t) => !t.done && t.due_date && matches(t.title));

  // A search looks through the whole year.
  const days = Array.from({ length: search ? MOST_DAYS : length }, (_, i) => addDays(today, i))
    .map((day) => ({ day, events: eventsOn(events, day), tasks: due.filter((t) => t.due_date === day) }))
    .filter((d) => d.events.length > 0 || d.tasks.length > 0);

  return (
    <section className="card" aria-label="Coming days">
      {calendar.signed_in ? (
        <div className="calendar-bar">
          <button className="secondary" disabled={adding || editable.length === 0} onClick={() => setAdding(true)}>
            New event
          </button>
          <SyncState calendar={calendar} />
          <button className="quiet" disabled={calendar.syncing} onClick={calendar.sync}>Update now</button>
        </div>
      ) : (
        <div className="calendar-bar">
          <span className="muted">
            {connected
              ? "Google has signed you out. These events may be out of date."
              : "Connect Google Calendar to see your events here."}
          </span>
          <button className="secondary" onClick={onOpenSettings}>Open Settings</button>
        </div>
      )}
      {adding && editable.length > 0 && (
        <AddEvent calendars={editable} onAdd={calendar.addEvent} onClose={() => setAdding(false)} />
      )}
      {days.map((d) => (
        <div key={d.day} className="group">
          <h2>{dayHeading(d.day, today)}</h2>
          {d.events.length > 0 && <EventList events={d.events} day={d.day} calendar={calendar} />}
          {d.tasks.length > 0 && renderTasks(d.tasks)}
        </div>
      ))}
      {days.length === 0 && (
        <div className="muted">
          {search ? "Nothing matches your search." : `Nothing planned in the next ${length} days.`}
        </div>
      )}
      {!search && length < MOST_DAYS && (
        <button className="quiet" onClick={() => setLength(Math.min(length + DAYS_AT_A_TIME, MOST_DAYS))}>
          Show more days
        </button>
      )}
    </section>
  );
}
