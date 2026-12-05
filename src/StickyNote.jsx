import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import TextEditor from "./TextEditor";
import { useNote } from "./useNote";
import "./App.css";

// The same names as COLORS in notes.rs. The shades are in App.css.
const COLORS = ["yellow", "orange", "pink", "purple", "blue", "green", "gray"];

function Icon({ children, filled }) {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" fill={filled ? "currentColor" : "none"} stroke="currentColor"
      strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      {children}
    </svg>
  );
}

/** The whole content of a sticky note's own window. */
export default function StickyNote({ noteId }) {
  const [error, setError] = useState("");
  const [color, setColor] = useState(null);
  const [onTop, setOnTop] = useState(null);
  const [picking, setPicking] = useState(false);
  const colorButton = useRef(null);
  const { note, values, edit, finish } = useNote(noteId, {
    updateCommand: "update_note_text",
    onSaved: () => {
      setError("");
      emit("notes-changed");
    },
    onError: setError,
  });

  const close = () => finish((id) => invoke("close_sticky", { id }), "Could not close the sticky note.");

  // Sent when the window is closed another way, such as with Alt+F4.
  useEffect(() => {
    const stop = listen("sticky-close", close);
    return () => { stop.then((unlisten) => unlisten()); };
  }, []);

  const shownColor = color ?? note?.color ?? "yellow";
  const shownOnTop = onTop ?? note?.on_top ?? true;

  async function pickColor(next) {
    closePicker();
    try {
      await invoke("set_note_color", { id: noteId, color: next });
      setColor(next);
      setError("");
      emit("notes-changed");
    } catch (e) {
      setError(`Could not change the color. ${e}`);
    }
  }

  function closePicker() {
    setPicking(false);
    colorButton.current?.focus();
  }

  async function togglePin() {
    try {
      await invoke("set_sticky_on_top", { id: noteId, onTop: !shownOnTop });
      setOnTop(!shownOnTop);
      setError("");
    } catch (e) {
      setError(`Could not change the pin. ${e}`);
    }
  }

  function drag(event) {
    if (event.button === 0 && !event.target.closest("button")) {
      getCurrentWindow().startDragging().catch((e) => setError(`Could not move the note. ${e}`));
    }
  }

  return (
    <div className="sticky" data-color={shownColor}>
      <div className="sticky-bar" onMouseDown={drag}>
        <button ref={colorButton} title="Color" aria-label="Color" aria-expanded={picking} onClick={() => setPicking(!picking)}>
          <Icon><path d="M8 1.8s4.5 4.7 4.5 8a4.5 4.5 0 0 1-9 0c0-3.3 4.5-8 4.5-8z" /></Icon>
        </button>
        <button title={shownOnTop ? "Stays on top. Click to unpin" : "Keep on top"} aria-label="Keep on top"
          aria-pressed={shownOnTop} onClick={togglePin}>
          <Icon filled={shownOnTop}><path d="M5.5 2h5l-.8 5 2.3 2.5H4L6.3 7zM8 9.5V14" /></Icon>
        </button>
        <button title="Put back in the app" aria-label="Put back in the app" onClick={close}>
          <Icon><path d="M4 4l8 8M12 4l-8 8" /></Icon>
        </button>
      </div>
      {picking && (
        <div className="swatches" role="group" aria-label="Note color" onKeyDown={(e) => e.key === "Escape" && closePicker()}>
          {COLORS.map((name) => (
            <button key={name} data-color={name} title={name} aria-label={name} aria-pressed={name === shownColor}
              autoFocus={name === shownColor} onClick={() => pickColor(name)} />
          ))}
        </div>
      )}
      {error && <div className="error" role="alert">{error}</div>}
      {values && (
        <>
          <input
            className="note-title"
            aria-label="Note title"
            placeholder="Title"
            maxLength={200}
            value={values.title}
            onChange={(e) => edit({ title: e.target.value })}
          />
          <TextEditor values={values} onChange={edit} />
        </>
      )}
    </div>
  );
}
