import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

const SAVE_DELAY = 500;
const EMPTY_NOTE = { title: "", body: "", content: null, projectId: null, taskId: null };

// Saves run one at a time, and opening a note waits for them. This way a note
// that is closed and quickly reopened never shows, or saves, older text.
let queue = Promise.resolve();
function enqueue(action) {
  const result = queue.then(action);
  queue = result.catch(() => {});
  return result;
}

const isBlank = (note) => !note.title.trim() && !note.body.trim();

/**
 * Loads one note and saves it automatically. A `noteId` of null starts a new note.
 * `updateCommand` is the command that saves changes to an existing note.
 */
export function useNote(noteId, { updateCommand, onSaved, onError }) {
  const [note, setNote] = useState(null);
  const [values, setValues] = useState(noteId ? null : EMPTY_NOTE);
  const [status, setStatus] = useState("");
  const id = useRef(noteId);
  const latest = useRef(EMPTY_NOTE);
  const saved = useRef(EMPTY_NOTE);
  const timer = useRef(null);
  const closed = useRef(false);

  useEffect(() => {
    if (!noteId) return;
    let current = true;
    enqueue(() => invoke("get_note", { id: noteId }))
      .then((loaded) => {
        if (!current) return;
        latest.current = saved.current = {
          title: loaded.title,
          body: loaded.body,
          content: loaded.content,
          projectId: loaded.project_id,
          taskId: loaded.task_id,
        };
        setNote(loaded);
        setValues(latest.current);
      })
      .catch((e) => current && onError(`Could not open the note. ${e}`));
    return () => { current = false; };
  }, []);

  const hasUnsavedText = () =>
    latest.current !== saved.current && Boolean(id.current || !isBlank(latest.current));

  function save() {
    clearTimeout(timer.current);
    if (!hasUnsavedText()) return;
    enqueue(async () => {
      if (closed.current || !hasUnsavedText()) return;
      const details = latest.current;
      try {
        if (id.current) await invoke(updateCommand, { id: id.current, details });
        else id.current = await invoke("add_note", { details });
        saved.current = details;
        if (latest.current === details) setStatus("Saved");
        onSaved(id.current);
      } catch (e) {
        setStatus("Not saved");
        onError(`Could not save the note. ${e}`);
      }
    });
  }

  // Saves at once when the note is closed, or when its window loses focus. Quitting
  // from the tray always takes focus away first.
  useEffect(() => {
    window.addEventListener("blur", save);
    return () => {
      window.removeEventListener("blur", save);
      save();
    };
  }, []);

  function edit(change) {
    latest.current = { ...latest.current, ...change };
    setValues(latest.current);
    setStatus("Saving…");
    clearTimeout(timer.current);
    timer.current = setTimeout(save, SAVE_DELAY);
  }

  /**
   * Runs a last action, such as a delete, after which this editor stops saving.
   * Text is saved first, and if that fails the action does not run. `discard`
   * skips the saving. Returns whether the action worked.
   */
  function finish(action, failure, { discard = false } = {}) {
    if (discard) clearTimeout(timer.current);
    else save();
    return enqueue(async () => {
      if (closed.current || (!discard && hasUnsavedText())) return false;
      try {
        if (id.current) await action(id.current);
        closed.current = true;
        return true;
      } catch (e) {
        onError(`${failure} ${e}`);
        return false;
      }
    });
  }

  return { note, values, status, edit, finish, isBlank: !values || isBlank(values) };
}
