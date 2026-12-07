import { useEffect, useRef } from "react";

/** "1:23:45" for a number of milliseconds. */
export function clock(ms) {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  const two = (n) => String(n).padStart(2, "0");
  return `${Math.floor(seconds / 3600)}:${two(Math.floor(seconds / 60) % 60)}:${two(seconds % 60)}`;
}

/** "3 h 12 min", "45 min". */
export function spoken(minutes) {
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  if (!h) return `${m} min`;
  return m ? `${h} h ${m} min` : `${h} h`;
}

export const timeOf = (ms) => new Date(ms).toLocaleTimeString("en-US", { hour: "numeric", minute: "2-digit" });

export function BackIcon() {
  return (
    <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round"
      strokeLinejoin="round" aria-hidden="true" focusable="false"><path d="M15 6l-6 6 6 6" /></svg>
  );
}

export function PlusBig() {
  return (
    <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round"
      aria-hidden="true" focusable="false"><path d="M12 5v14M5 12h14" /></svg>
  );
}

export function StopIcon() {
  return (
    <svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" focusable="false">
      <rect x="6" y="6" width="12" height="12" rx="2" /></svg>
  );
}

/** The top of a screen: Back, then its name. */
export function ScreenHead({ title, onBack, children }) {
  return (
    <div className="ph-head">
      <button className="ph-icon-button" aria-label="Back" onClick={onBack}><BackIcon /></button>
      <h1>{title}</h1>
      {children}
    </div>
  );
}

/** A panel that slides up from the bottom over a dimmed screen. Tapping the dim area closes it. */
export function Sheet({ label, onClose, children }) {
  const panel = useRef(null);
  useEffect(() => {
    panel.current?.focus();
  }, []);
  return (
    <div className="ph-sheet-wrap">
      {onClose && <button className="ph-dim" aria-label="Close" tabIndex={-1} onClick={onClose} />}
      {!onClose && <div className="ph-dim" aria-hidden="true" />}
      <div ref={panel} className="ph-sheet" role="dialog" aria-modal="true" aria-label={label} tabIndex={-1}>
        <div className="ph-grabber" aria-hidden="true" />
        {children}
      </div>
    </div>
  );
}

/** Round buttons to pick one of a few choices. */
export function Chips({ label, options, value, onChange, strong }) {
  return (
    <div className="ph-chips" role="group" aria-label={label}>
      {options.map(([id, text]) => (
        <button key={id} type="button" className={strong && value === id ? "ph-chip strong" : "ph-chip"}
          aria-pressed={value === id} onClick={() => onChange(id)}>{text}</button>
      ))}
    </div>
  );
}
