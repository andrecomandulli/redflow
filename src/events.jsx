import { useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { eventDetails, eventProblem, eventValues, moveStart, newEventValues, timeLabel } from "./calendar";
import { ConfirmDelete, RowButtons, useRowMode } from "./rows";

function EventFields({ values, onChange }) {
  const set = (change) => onChange({ ...values, ...change });
  return (
    <>
      <input
        autoFocus
        className="title-input"
        aria-label="Event name"
        placeholder="Event name"
        maxLength={500}
        value={values.title}
        onChange={(e) => set({ title: e.target.value })}
      />
      <input
        className="title-input"
        aria-label="Location (optional)"
        placeholder="Location (optional)"
        maxLength={500}
        value={values.location}
        onChange={(e) => set({ location: e.target.value })}
      />
      <div className="event-times">
        <input type="date" aria-label="Start date" max="9999-12-31" value={values.startDay}
          onChange={(e) => onChange(moveStart(values, { startDay: e.target.value }))} />
        {!values.allDay && (
          <input type="time" aria-label="Start time" value={values.startTime}
            onChange={(e) => onChange(moveStart(values, { startTime: e.target.value }))} />
        )}
        <span className="muted">to</span>
        <input type="date" aria-label="End date" max="9999-12-31" value={values.endDay}
          onChange={(e) => set({ endDay: e.target.value })} />
        {!values.allDay && (
          <input type="time" aria-label="End time" value={values.endTime}
            onChange={(e) => set({ endTime: e.target.value })} />
        )}
        <label className="check">
          <input type="checkbox" checked={values.allDay} onChange={(e) => set({ allDay: e.target.checked })} />
          All day
        </label>
      </div>
    </>
  );
}

/** The form for a new event. `calendars` are the ones that can be changed, `start` is optional. */
export function AddEvent({ calendars, start, onAdd, onClose }) {
  const [values, setValues] = useState(() => newEventValues(calendars[0].id, start));
  const [problem, setProblem] = useState("");
  const [saving, setSaving] = useState(false);

  async function submit(event) {
    event.preventDefault();
    const found = eventProblem(values);
    setProblem(found);
    if (found || saving) return;
    setSaving(true);
    const added = await onAdd(values.calendarId, eventDetails(values));
    setSaving(false);
    if (added) onClose();
  }

  return (
    <form className="event-form" onSubmit={submit} onKeyDown={(e) => e.key === "Escape" && !saving && onClose()}>
      <EventFields values={values} onChange={setValues} />
      {problem && <div className="error" role="alert">{problem}</div>}
      <div className="event-actions">
        <select aria-label="Calendar" value={values.calendarId}
          onChange={(e) => setValues({ ...values, calendarId: e.target.value })}>
          {calendars.map((c) => <option key={c.id} value={c.id}>{c.name}</option>)}
        </select>
        <button className="secondary" type="submit" disabled={saving}>{saving ? "Adding…" : "Add"}</button>
        <button className="quiet" type="button" disabled={saving} onClick={onClose}>Cancel</button>
      </div>
    </form>
  );
}

/** What to know before changing an event that repeats or has guests. */
function warning(event, verb) {
  return [
    event.repeats && `This event repeats. Only this day is ${verb}.`,
    event.has_guests && "Google won't email the guests.",
  ].filter(Boolean).join(" ");
}

/** One event on one day. */
const ANSWERS = [["accepted", "Yes"], ["tentative", "Maybe"], ["declined", "No"]];

/** Yes, Maybe or No for an invitation. "No" hides the event, as Google does. */
function Answer({ event, name, onRespond }) {
  const [sending, setSending] = useState(null);
  async function send(answer) {
    if (sending || answer === event.response) return;
    setSending(answer);
    await onRespond(event, answer);
    setSending(null);
  }
  return (
    <div className="rsvp" role="group" aria-label={`Your answer to ${name}`}>
      <span className="muted">Going?</span>
      {ANSWERS.map(([answer, label]) => (
        <button key={answer} className="quiet" aria-pressed={event.response === answer} disabled={Boolean(sending)}
          onClick={() => send(answer)}>
          {sending === answer ? "Sending…" : label}
        </button>
      ))}
    </div>
  );
}

export function EventRow({ event, day, calendars, onUpdate, onDelete, onRespond }) {
  const row = useRowMode();
  const [values, setValues] = useState(null);
  const [problem, setProblem] = useState("");
  const calendar = calendars.find((c) => c.id === event.calendar_id);
  const name = event.title || "(No title)";

  function startEdit() {
    setValues(eventValues(event));
    setProblem("");
    row.open("edit");
  }

  function save(e) {
    e.preventDefault();
    const found = eventProblem(values);
    setProblem(found);
    if (!found) row.run(() => onUpdate(event, eventDetails(values, eventValues(event))));
  }

  if (row.mode === "edit") {
    return (
      <li>
        <form className="event-form" onSubmit={save} onKeyDown={row.onKeyDown}>
          <EventFields values={values} onChange={setValues} />
          {problem && <div className="error" role="alert">{problem}</div>}
          <div className="event-actions">
            <span className="muted">{warning(event, "changed")}</span>
            <button className="secondary" type="submit" disabled={row.busy}>{row.busy ? "Saving…" : "Save"}</button>
            <button className="quiet" type="button" disabled={row.busy} onClick={row.cancel}>Cancel</button>
          </div>
        </form>
      </li>
    );
  }

  if (row.mode === "confirm") {
    return (
      <li>
        <ConfirmDelete
          row={row}
          question={`Delete "${name}" from Google Calendar? ${warning(event, "deleted")}`}
          onDelete={() => onDelete(event)}
        />
      </li>
    );
  }

  return (
    <li>
      <div className="row event">
        <span className={event.response === "needsAction" ? "event-dot unanswered" : "event-dot"}
          style={{ background: event.color || calendar?.color, color: event.color || calendar?.color }} aria-hidden="true" />
        <span className="event-time">{timeLabel(event, day)}</span>
        <span className="event-name">
          <span className="title">{name}</span>
          <span className="details">
            {event.location && <span>{event.location}</span>}
            <span>{calendar?.name}</span>
            {event.response === "needsAction" && <span>Not answered</span>}
            {event.response === "tentative" && <span>Maybe</span>}
          </span>
        </span>
        {event.can_edit ? (
          <RowButtons row={row} name={name} onEdit={startEdit} />
        ) : event.link && (
          <button className="quiet" aria-label={`Open ${name} in Google`} onClick={() => openUrl(event.link)}>
            Open in Google
          </button>
        )}
      </div>
      {event.response && onRespond && <Answer event={event} name={name} onRespond={onRespond} />}
    </li>
  );
}
