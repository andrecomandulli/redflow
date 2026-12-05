import { useEffect, useRef, useState } from "react";
import { WarningIcon } from "./icons";

/**
 * Shared behavior for a list row that can be viewed, edited or deleted.
 * `mode` is "view", "edit" or "confirm" (asking before a delete).
 */
export function useRowMode() {
  const [mode, setMode] = useState("view");
  const [busy, setBusy] = useState(false);
  const editButton = useRef(null);
  const deleteButton = useRef(null);
  const returnFocusTo = useRef(null);

  // Puts keyboard focus back on the button that opened the edit or delete step.
  useEffect(() => {
    if (mode === "view") {
      returnFocusTo.current?.current?.focus();
      returnFocusTo.current = null;
    }
  }, [mode]);

  function open(next) {
    returnFocusTo.current = next === "edit" ? editButton : deleteButton;
    setMode(next);
  }

  function cancel() {
    if (!busy) setMode("view");
  }

  /** Runs a save or delete, and returns to "view" if it worked. */
  async function run(action) {
    if (busy) return;
    setBusy(true);
    const worked = await action();
    setBusy(false);
    if (worked) setMode("view");
  }

  function onKeyDown(event) {
    if (event.key === "Escape") cancel();
  }

  return { mode, busy, open, cancel, run, onKeyDown, editButton, deleteButton };
}

export function RowButtons({ row, name, onEdit }) {
  return (
    <>
      <button ref={row.editButton} className="quiet" aria-label={`Edit ${name}`} onClick={onEdit}>Edit</button>
      <button ref={row.deleteButton} className="quiet" aria-label={`Delete ${name}`} onClick={() => row.open("confirm")}>
        Delete
      </button>
    </>
  );
}

export function ConfirmDelete({ row, question, label = "Delete", onDelete }) {
  return (
    <div className="row" role="group" aria-label={`Confirm ${label.toLowerCase()}`} onKeyDown={row.onKeyDown}>
      <span className="question">{question}</span>
      <button className="quiet danger" disabled={row.busy} onClick={() => row.run(onDelete)}><WarningIcon />{label}</button>
      <button className="quiet" autoFocus onClick={row.cancel}>Cancel</button>
    </div>
  );
}
