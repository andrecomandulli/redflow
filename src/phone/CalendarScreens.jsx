import { addDays, clock, dayHeading, eventsOn, timeLabel } from "../calendar";
import { toDay } from "../dates";
import { ScreenHead } from "./parts";
import { DeleteButton } from "./forms";

/** How many days the Calendar screen lists, from today. */
const DAYS_SHOWN = 14;

function colorOf(event, calendars) {
  return event.color || calendars.find((c) => c.id === event.calendar_id)?.color || "var(--muted)";
}

/** "Updated 9:41 AM", or what went wrong. */
export function SyncLine({ calendar }) {
  if (calendar.syncing) return <span className="ph-muted ph-small" role="status">Updating…</span>;
  const at = calendar.syncedAt && new Date(calendar.syncedAt);
  const when = at && (toDay(at) === toDay(new Date()) ? clock(at) : at.toLocaleDateString("en-US", { month: "short", day: "numeric" }));
  return (
    <span className={calendar.problem ? "ph-form-error" : "ph-muted ph-small"} role="status">
      {calendar.problem ? `${calendar.problem} ` : ""}{when ? `Updated ${when}.` : "Not updated yet."}
    </span>
  );
}

function EventLine({ event, day, calendars }) {
  return (
    <li className="ph-event">
      <span className="ph-event-dot" style={{ background: colorOf(event, calendars) }} aria-hidden="true" />
      <span className="ph-entry-body">
        <span className={event.response === "needsAction" ? "ph-event-title ph-muted" : "ph-event-title"}>
          {event.title || "(No title)"}
        </span>
        <span className="ph-muted ph-small">
          {timeLabel(event, day)}{event.location ? ` · ${event.location}` : ""}
          {event.response === "needsAction" ? " · Not answered" : event.response === "tentative" ? " · Maybe" : ""}
        </span>
      </span>
    </li>
  );
}

/** Today's events that haven't ended, on Home. Hidden until the calendar is connected. */
export function EventsTile({ calendar, now, onOpen }) {
  if (!calendar.connected) return null;
  const today = toDay(now);
  const left = eventsOn(calendar.events, today).filter((e) => e.all_day || new Date(e.ends) > now);
  const shown = left.slice(0, 3);
  return (
    <section className="ph-tile" aria-labelledby="ph-events">
      <button className="ph-tile-head" onClick={onOpen}>
        <h2 id="ph-events">Events</h2>
        <span className="ph-muted">{left.length ? `${left.length} today` : ""} ›</span>
      </button>
      {shown.length > 0
        ? <ul className="ph-mini-list">{shown.map((e) => <EventLine key={`${e.calendar_id}/${e.id}`} event={e} day={today} calendars={calendar.calendars} />)}</ul>
        : <p className="ph-muted ph-empty">No more events today.</p>}
      {left.length > shown.length && <button className="ph-link" onClick={onOpen}>+ {left.length - shown.length} more</button>}
    </section>
  );
}

/** The next two weeks, day by day. Read only: events are changed in Google Calendar or on the PC. */
export function CalendarScreen({ calendar, today, onBack }) {
  const days = Array.from({ length: DAYS_SHOWN }, (_, i) => addDays(today, i))
    .map((day) => ({ day, events: eventsOn(calendar.events, day) }))
    .filter(({ events }) => events.length > 0);
  return (
    <main className="ph-screen">
      <ScreenHead title="Calendar" onBack={onBack} />
      <div className="ph-row ph-calendar-bar">
        <SyncLine calendar={calendar} />
        <button className="ph-link" disabled={calendar.syncing} onClick={calendar.sync}>Update now</button>
      </div>
      {!calendar.connected && <p className="ph-muted ph-hint">Connect Google Calendar in Settings to see your events here.</p>}
      {calendar.connected && days.length === 0 && <p className="ph-muted ph-hint">No events in the next two weeks.</p>}
      {days.map(({ day, events }) => (
        <section key={day} aria-label={dayHeading(day, today)}>
          <h2 className="ph-section-title">{dayHeading(day, today)}</h2>
          <ul className="ph-entries">
            {events.map((e) => <EventLine key={`${e.calendar_id}/${e.id}`} event={e} day={day} calendars={calendar.calendars} />)}
          </ul>
        </section>
      ))}
      {calendar.connected && <p className="ph-muted ph-small ph-hint">To add or change events, use Google Calendar or Redflow on your PC.</p>}
    </main>
  );
}

/** Connecting, choosing calendars and disconnecting, in Settings. */
export function CalendarTile({ calendar }) {
  return (
    <section className="ph-tile" aria-labelledby="ph-calendar">
      <h2 id="ph-calendar">Google Calendar</h2>
      {!calendar.connected ? (
        <>
          <span className="ph-muted ph-small">
            See your events and get reminders before them. Google asks which account to use: pick the one with your calendar. Redflow only reads it.
          </span>
          <button className="ph-button primary" disabled={calendar.connecting} onClick={calendar.connect}>
            {calendar.connecting ? "Connecting…" : "Connect Google Calendar"}
          </button>
          {calendar.problem && <span className="ph-form-error" role="alert">{calendar.problem}</span>}
        </>
      ) : (
        <>
          <div className="ph-row">
            <SyncLine calendar={calendar} />
            <button className="ph-link" disabled={calendar.syncing} onClick={calendar.sync}>Update now</button>
          </div>
          {calendar.needsConnect && (
            <button className="ph-button primary" disabled={calendar.connecting} onClick={calendar.connect}>
              {calendar.connecting ? "Connecting…" : "Connect again"}
            </button>
          )}
          {calendar.calendars.length > 0 && (
            <div className="ph-calendar-list" role="group" aria-label="Calendars to show">
              {calendar.calendars.map((c) => (
                <button key={c.id} className="ph-switch-row" role="switch" aria-checked={c.shown} onClick={() => calendar.setShown(c, !c.shown)}>
                  <span className="ph-switch-text ph-calendar-name">
                    <span className="ph-event-dot" style={{ background: c.color }} aria-hidden="true" />
                    <span className="ph-clip">{c.name}</span>
                  </span>
                  <span className="ph-switch" aria-hidden="true"><span /></span>
                </button>
              ))}
            </div>
          )}
          <DeleteButton label="Disconnect" question="Disconnect Google Calendar on this phone? Its events and reminders are removed from the phone. Nothing changes in Google or on your PC."
            onDelete={calendar.disconnect} />
        </>
      )}
    </section>
  );
}
