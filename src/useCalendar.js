import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";

const SYNC_EVERY = 5 * 60_000;
const SYNC_ON_FOCUS_AFTER = 60_000;
const NOTHING = { has_client: false, signed_in: false, synced_at: null, calendars: [], events: [] };

/** The local copy of Google Calendar, kept up to date while the app runs. */
export function useCalendar(onError) {
  const [status, setStatus] = useState(NOTHING);
  const [syncing, setSyncing] = useState(false);
  // Shown next to the events instead of at the top: being offline is not a mistake.
  const [syncProblem, setSyncProblem] = useState("");
  // The Google page to visit while a sign-in is waiting for the browser.
  const [signInUrl, setSignInUrl] = useState("");
  const signedIn = useRef(false);
  const running = useRef(null);
  const lastSync = useRef(0);

  async function load() {
    const next = await invoke("google_status");
    signedIn.current = next.signed_in;
    setStatus(next);
  }

  async function runSync() {
    lastSync.current = Date.now();
    setSyncing(true);
    try {
      await invoke("google_sync");
      setSyncProblem("");
    } catch (e) {
      setSyncProblem(String(e));
    }
    // Also after a failure: Google may have signed the user out.
    await load().catch((e) => setSyncProblem(String(e)));
    setSyncing(false);
  }

  /** Gets the latest from Google. A sync that is already running is reused. */
  function sync() {
    if (!signedIn.current) return Promise.resolve();
    running.current ??= runSync().finally(() => { running.current = null; });
    return running.current;
  }

  useEffect(() => {
    load().then(sync).catch((e) => onError(`Could not load your calendar. ${e}`));
    const timer = setInterval(sync, SYNC_EVERY);
    const onFocus = () => {
      if (Date.now() - lastSync.current > SYNC_ON_FOCUS_AFTER) sync();
    };
    window.addEventListener("focus", onFocus);
    return () => {
      clearInterval(timer);
      window.removeEventListener("focus", onFocus);
    };
  }, []);

  /** Runs one change and reloads the local copy. Returns whether it worked. */
  async function change(command, args, failure) {
    try {
      await invoke(command, args);
      await load();
      onError("");
      return true;
    } catch (e) {
      onError(`${failure} ${e}`);
      return false;
    }
  }

  /** `client` is { id, secret }, or null to use the saved one. Returns whether it worked. */
  async function signIn(client) {
    let url = "";
    try {
      url = await invoke("google_start_sign_in", { client });
      onError("");
      setSignInUrl(url);
      // If the browser does not open, Settings still shows the link.
      openUrl(url).catch(() => {});
      await invoke("google_finish_sign_in");
      await load();
      sync();
      return true;
    } catch (e) {
      if (!String(e).includes("cancelled")) onError(`Could not connect to Google. ${e}`);
      return false;
    } finally {
      setSignInUrl((current) => (current === url ? "" : current));
    }
  }

  async function setShown(calendar, shown) {
    if (await change("set_calendar_shown", { id: calendar.id, shown }, "Could not change the calendar.")) {
      // A sync that is already running may have skipped this calendar.
      await running.current;
      sync();
    }
  }

  const key = (event) => ({ calendarId: event.calendar_id, id: event.id, etag: event.etag });

  return {
    ...status,
    syncing,
    syncProblem,
    signInUrl,
    sync,
    signIn,
    setShown,
    cancelSignIn: () => invoke("google_cancel_sign_in"),
    disconnect: () => change("google_disconnect", {}, "Could not disconnect."),
    addEvent: (calendarId, details) =>
      change("add_event", { calendarId, details }, "Could not add the event."),
    updateEvent: (event, details) =>
      change("update_event", { ...key(event), details }, "Could not change the event."),
    deleteEvent: (event) => change("delete_event", key(event), "Could not delete the event."),
    respond: (event, answer) =>
      change("respond_to_event", { calendarId: event.calendar_id, id: event.id, answer }, "Could not send your answer."),
  };
}
