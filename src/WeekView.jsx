import { useEffect, useRef, useState } from "react";
import { addDays, timeLabel } from "./calendar";
import { repeatLabel } from "./dates";
import { blockTime, dateOf, dayBlocks, firstHour, hourLabel, minutesOf, textOn, topStrip, weekTitle, zoneName } from "./week";

const HOURS = Array.from({ length: 24 }, (_, hour) => hour);
const HOUR_HEIGHT = 48;
const px = (minutes) => (minutes / 60) * HOUR_HEIGHT;
// With more lanes than this, the strip at the top starts folded.
const MOST_LANES = 4;

function savedZone() {
  const zone = localStorage.getItem("secondTimeZone") ?? "";
  return Intl.supportedValuesOf("timeZone").includes(zone) ? zone : "";
}

/** The week that starts on `start`, as a grid of hours. */
export default function WeekView({ start, events, tasks, calendars, now, today, canAdd, canGoBack, canGoOn, onMove, onToday, onOpenEvent, onOpenTask, onAdd }) {
  const [zone, setZone] = useState(savedZone);
  const [unfolded, setUnfolded] = useState(false);
  const scroller = useRef(null);
  const days = Array.from({ length: 7 }, (_, i) => addDays(start, i));
  const strip = topStrip(events, tasks, days);
  const fold = strip.lanes > MOST_LANES && !unfolded;
  const shownLanes = fold ? MOST_LANES - 1 : strip.lanes;
  const localZone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  // The difference between time zones can change during the year.
  const zoneDay = days.includes(today) ? today : start;

  // Opens just above the first event. After that, the place stays when the week changes.
  useEffect(() => {
    scroller.current.scrollTop = Math.max(0, px(firstHour(events, days) * 60) - 10);
  }, []);

  function chooseZone(next) {
    setZone(next);
    localStorage.setItem("secondTimeZone", next);
  }

  // Like Google: an unanswered invitation is outlined instead of filled.
  function colors(event) {
    const color = event.color || calendars.find((c) => c.id === event.calendar_id)?.color;
    const text = textOn(color);
    if (!text) return {};
    if (event.response === "needsAction") return { background: "var(--card)", color: "var(--text)", boxShadow: `inset 0 0 0 2px ${color}` };
    return { background: color, color: text };
  }

  function addAt(e, day) {
    if (!canAdd || e.target !== e.currentTarget) return;
    const minutes = ((e.clientY - e.currentTarget.getBoundingClientRect().top) / HOUR_HEIGHT) * 60;
    onAdd(dateOf(day, Math.min(Math.max(Math.floor(minutes / 30), 0), 47) * 30));
  }

  return (
    <>
      <div className="week-bar">
        <button className="secondary" onClick={onToday}>Today</button>
        <button className="quiet" aria-label="Previous week" disabled={!canGoBack} onClick={() => onMove(-7)}>‹</button>
        <button className="quiet" aria-label="Next week" disabled={!canGoOn} onClick={() => onMove(7)}>›</button>
        <h2 aria-live="polite">{weekTitle(days)}</h2>
      </div>

      <div className="week" ref={scroller} tabIndex={0} role="region" aria-label="Week" data-zones={zone ? 2 : 1}>
        <div className={unfolded ? "week-head unfolded" : "week-head"}>
          <div className="week-days">
            <div className="week-side">
              {zone && <span>{zoneName(zone)}</span>}
              {zone && <span>{zoneName(localZone)}</span>}
            </div>
            {days.map((day) => (
              <div key={day} className="week-day" aria-current={day === today ? "date" : undefined}>
                {dateOf(day).toLocaleDateString("en-US", { weekday: "short" })}
                <span>{dateOf(day).getDate()}</span>
              </div>
            ))}
          </div>
          {strip.lanes > 0 && (
            <div className="week-strip">
              <div className="week-side">
                {strip.lanes > MOST_LANES && (
                  <button className="quiet" aria-expanded={unfolded} onClick={() => setUnfolded(!unfolded)}>
                    {unfolded ? "Less" : "More"}
                  </button>
                )}
              </div>
              <div className="week-lanes">
                {strip.items.filter((item) => item.lane < shownLanes).map((item) => {
                  const place = { gridColumn: `${item.from + 1} / ${item.to + 1}`, gridRow: item.lane + 1 };
                  return item.task ? (
                    <button key={item.key} className={item.task.repeatOf ? "week-task repeat" : "week-task"} style={place}
                      title={item.task.title}
                      aria-label={`Task: ${item.task.title}${item.task.repeatOf ? `, ${repeatLabel(item.task, today).toLowerCase()}` : ""}`}
                      onClick={() => onOpenTask(item.task)}>
                      <span aria-hidden="true">{item.task.repeatOf ? "↻ " : "○ "}</span>{item.task.title}
                    </button>
                  ) : (
                    <button key={item.key} className="week-event" style={{ ...place, ...colors(item.event) }}
                      title={item.event.title} onClick={() => onOpenEvent(item.event, days[item.from])}>
                      {item.event.title || "(No title)"}
                    </button>
                  );
                })}
                {fold && days.map((day, i) => {
                  const hidden = strip.items.filter((item) => item.lane >= shownLanes && item.from <= i && i < item.to).length;
                  return hidden > 0 && (
                    <button key={day} className="week-more" style={{ gridColumn: i + 1, gridRow: MOST_LANES }}
                      onClick={() => setUnfolded(true)}>
                      {hidden} more
                    </button>
                  );
                })}
              </div>
            </div>
          )}
        </div>

        <div className="week-body" style={{ height: px(24 * 60), "--hour": `${HOUR_HEIGHT}px` }}>
          <div className="week-side">
            {[zone, localZone].filter(Boolean).map((z) => (
              <div key={z} className="week-hours">
                {HOURS.slice(1).map((hour) => (
                  <span key={hour} style={{ top: px(hour * 60) }}>{hourLabel(dateOf(zoneDay, hour * 60), z)}</span>
                ))}
              </div>
            ))}
          </div>
          {days.map((day) => (
            <div key={day} className={canAdd ? "week-column can-add" : "week-column"} onClick={(e) => addAt(e, day)}>
              {dayBlocks(events, day).map((block) => {
                const { event, from, to, lane, lanes } = block;
                const name = event.title || "(No title)";
                return (
                  <button
                    key={block.key}
                    className={to - from < 45 ? "week-event short" : "week-event"}
                    style={{
                      ...colors(event),
                      top: px(from),
                      height: px(to - from) - 2,
                      left: `${(lane / lanes) * 100}%`,
                      width: `calc(${100 / lanes}% - 3px)`,
                    }}
                    title={`${name}\n${timeLabel(event, day)}`}
                    onClick={() => onOpenEvent(event, day)}
                  >
                    <b>{name}</b>
                    <span>{to - from < 45 && ", "}{blockTime(event, day, to - from < 45)}</span>
                  </button>
                );
              })}
              {day === today && <div className="week-now" style={{ top: px(minutesOf(now)) }} aria-hidden="true" />}
            </div>
          ))}
        </div>
      </div>

      <label className="week-zone muted">
        Second time zone
        <select value={zone} onChange={(e) => chooseZone(e.target.value)}>
          <option value="">None</option>
          {Intl.supportedValuesOf("timeZone").filter((z) => z !== localZone).map((z) => (
            <option key={z} value={z}>{z.replaceAll("_", " ")}</option>
          ))}
        </select>
      </label>
    </>
  );
}
