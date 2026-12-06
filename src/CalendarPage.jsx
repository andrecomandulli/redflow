import { useLayoutEffect, useRef, useState } from "react";
import { addDays, clock, dayHeading, eventsOn, withRepeats } from "./calendar";
import { repeatLabel, toDay } from "./dates";
import { AddEvent, EventRow } from "./events";
import { eventKey, weekStart } from "./week";
import WeekView from "./WeekView";

const DAYS_AT_A_TIME = 14;
// The local copy reaches a month back and a year ahead. See sync_range in calendar.rs.
const MOST_DAYS = 365;
const DAYS_BACK = 31;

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
          onRespond={calendar.respond}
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

/** A window on top of the page. It takes the keyboard focus and gives it back when it closes. */
function Popup({ label, error, onClose, children }) {
  const dialog = useRef(null);
  useLayoutEffect(() => {
    const element = dialog.current;
    element.showModal();
    return () => element.close();
  }, []);
  return (
    <dialog ref={dialog} aria-label={label} onCancel={(e) => { e.preventDefault(); onClose(); }}>
      <h2>{label}</h2>
      {error && <div className="error" role="alert">{error}</div>}
      {children}
    </dialog>
  );
}

/** The coming days that have events or tasks, as a list. */
function DayList({ calendar, events, tasks, today, search, renderTasks }) {
  const [length, setLength] = useState(DAYS_AT_A_TIME);
  // A search looks through the whole year.
  const days = Array.from({ length: search ? MOST_DAYS : length }, (_, i) => addDays(today, i))
    .map((day) => ({ day, events: eventsOn(events, day), tasks: tasks.filter((t) => t.due_date === day) }))
    .filter((d) => d.events.length > 0 || d.tasks.length > 0);

  return (
    <>
      {days.map((d) => (
        <div key={d.day} className="group">
          <h2>{dayHeading(d.day, today)}</h2>
          {d.events.length > 0 && <EventList events={d.events} day={d.day} calendar={calendar} />}
          {d.tasks.some((t) => !t.repeatOf) && renderTasks(d.tasks.filter((t) => !t.repeatOf))}
          {d.tasks.some((t) => t.repeatOf) && (
            <ul>
              {d.tasks.filter((t) => t.repeatOf).map((t) => (
                <li key={t.id}><div className="row repeat-row"><span aria-hidden="true">↻</span>{t.title}<span className="details">{repeatLabel(t, today)}</span></div></li>
              ))}
            </ul>
          )}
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
    </>
  );
}

/** Events and the unfinished tasks with a due date, as a week or a list. */
export default function CalendarPage({ calendar, tasks, now, today, search, error, onClearError, renderTasks, onOpenSettings }) {
  const [mode, setMode] = useState(() => (localStorage.getItem("calendarView") === "list" ? "list" : "week"));
  const [start, setStart] = useState(() => weekStart(today));
  // What is open on top: { add: Date or null }, { event, day } or { task, day }, with keys instead of the items.
  const [popup, setPopup] = useState(null);
  const editable = calendar.calendars.filter((c) => c.can_edit && c.shown);
  const connected = calendar.signed_in || calendar.calendars.length > 0;
  const canAdd = calendar.signed_in && editable.length > 0;
  const matches = (...texts) => texts.some((text) => text.toLowerCase().includes(search));
  const events = calendar.events.filter((e) => matches(e.title, e.location));
  const due = withRepeats(tasks.filter((t) => !t.done && !t.paused && t.due_date && matches(t.title)), addDays(today, MOST_DAYS));
  // Looked up each time, so the window shows the latest version and closes when the item is gone.
  const openEvent = popup?.event && calendar.events.find((e) => eventKey(e) === popup.event);
  // Ticking a repeating task moves it to another day, which also closes the window.
  const openTask = popup?.task && tasks.find((t) => t.id === popup.task && !t.done && t.due_date === popup.day);

  // A search looks beyond one week, so its results are a list.
  const week = mode === "week" && !search;

  function open(next) {
    onClearError();
    setPopup(next);
  }

  function close() {
    onClearError();
    setPopup(null);
  }

  function choose(next) {
    setMode(next);
    localStorage.setItem("calendarView", next);
  }

  function modeButton(id, name) {
    return (
      <button className="quiet" aria-pressed={mode === id} onClick={() => choose(id)}>{name}</button>
    );
  }

  async function updateAndClose(event, details) {
    const saved = await calendar.updateEvent(event, details);
    if (saved) setPopup(null);
    return saved;
  }

  return (
    <section className={week ? "card wide" : "card"} aria-label="Calendar">
      <div className="calendar-bar">
        {calendar.signed_in ? (
          <>
            <button className="secondary" disabled={!canAdd} onClick={() => open({ add: null })}>New event</button>
            <SyncState calendar={calendar} />
            <button className="quiet" disabled={calendar.syncing} onClick={calendar.sync}>Update now</button>
          </>
        ) : (
          <>
            <span className="muted">
              {connected
                ? "Google has signed you out. These events may be out of date."
                : "Connect Google Calendar to see your events here."}
            </span>
            <button className="secondary" onClick={onOpenSettings}>Open Settings</button>
          </>
        )}
        <div className="modes" role="group" aria-label="View">
          {modeButton("week", "Week")}
          {modeButton("list", "List")}
        </div>
      </div>

      {week ? (
        <WeekView
          start={start}
          events={events}
          tasks={due}
          calendars={calendar.calendars}
          now={now}
          today={today}
          canAdd={canAdd}
          canGoBack={addDays(start, -7) >= addDays(today, -DAYS_BACK)}
          canGoOn={addDays(start, 13) <= addDays(today, MOST_DAYS)}
          onMove={(count) => setStart(addDays(start, count))}
          onToday={() => setStart(weekStart(today))}
          onOpenEvent={(event, day) => open({ event: eventKey(event), day })}
          onOpenTask={(task) => open({ task: task.id, day: task.repeatOf ?? task.due_date })}
          onAdd={(date) => open({ add: date })}
        />
      ) : (
        <DayList calendar={calendar} events={events} tasks={due} today={today} search={search} renderTasks={renderTasks} />
      )}

      {popup?.add !== undefined && canAdd && (
        <Popup label="New event" error={error} onClose={close}>
          <AddEvent calendars={editable} start={popup.add} onAdd={calendar.addEvent} onClose={close} />
        </Popup>
      )}
      {openEvent && (
        <Popup label={dayHeading(popup.day, today)} error={error} onClose={close}>
          <ul>
            <EventRow event={openEvent} day={popup.day} calendars={calendar.calendars}
              onUpdate={updateAndClose} onDelete={calendar.deleteEvent} onRespond={calendar.respond} />
          </ul>
          <button className="secondary" onClick={close}>Close</button>
        </Popup>
      )}
      {openTask && (
        <Popup label="Task" error={error} onClose={close}>
          {renderTasks([openTask])}
          <button className="secondary" onClick={close}>Close</button>
        </Popup>
      )}
    </section>
  );
}
