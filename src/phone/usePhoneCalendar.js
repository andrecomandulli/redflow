import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { scheduleReminders } from "./reminders";

/** Copies newer events from Google when Redflow opens or comes back, at most this often. */
const SYNC_AFTER = 15 * 60_000;

/** Google Calendar on the phone: read only, connected through Google's own screens on the phone itself.
 * Events are kept in a copy on the phone, so they show offline; reminders before them are phone alarms. */
export function usePhoneCalendar() {
  const [status, setStatus] = useState(null);
  const [syncing, setSyncing] = useState(false);
  const [connecting, setConnecting] = useState(false);
  const [problem, setProblem] = useState("");
  const lastSync = useRef(0);
  // While Google's own screens are open, coming back to Redflow must not start an update of its own.
  const connectingNow = useRef(false);

  async function load() {
    const next = await invoke("google_status");
    setStatus(next);
    return next;
  }

  async function sync() {
    setSyncing(true);
    try {
      await invoke("google_sync");
      lastSync.current = Date.now();
      setProblem("");
    } catch (e) {
      setProblem(String(e));
    } finally {
      await load().catch(() => {});
      setSyncing(false);
      scheduleReminders().catch(() => {});
    }
  }

  useEffect(() => {
    const syncIfDue = async () => {
      const current = await load().catch(() => null);
      if (current?.signed_in && !connectingNow.current && Date.now() - lastSync.current > SYNC_AFTER) await sync();
    };
    syncIfDue();
    const onShow = () => document.visibilityState === "visible" && syncIfDue();
    document.addEventListener("visibilitychange", onShow);
    return () => document.removeEventListener("visibilitychange", onShow);
  }, []);

  async function connect() {
    setConnecting(true);
    connectingNow.current = true;
    setProblem("");
    try {
      await invoke("google_phone_connect");
      await sync();
    } catch (e) {
      // Android says Redflow is visible again just after Google's screen closes. An update then would
      // only fail for the same reason and hide this message, so it waits for the usual interval.
      lastSync.current = Date.now();
      setProblem(String(e));
    } finally {
      connectingNow.current = false;
      setConnecting(false);
    }
  }

  /** Returns whether it worked, for the Disconnect button. */
  async function disconnect() {
    try {
      await invoke("google_disconnect");
      setProblem("");
      await load();
      scheduleReminders().catch(() => {});
      return true;
    } catch (e) {
      setProblem(`Could not disconnect. ${e}`);
      return false;
    }
  }

  async function setShown(calendar, shown) {
    await invoke("set_calendar_shown", { id: calendar.id, shown }).catch((e) => setProblem(String(e)));
    await sync();
  }

  return {
    connected: Boolean(status?.signed_in),
    // Calendars from before a disconnect are cleared, so any left mean the copy is still there.
    calendars: status?.calendars ?? [],
    events: status?.events ?? [],
    syncedAt: status?.synced_at ?? null,
    syncing,
    connecting,
    problem,
    // Shown with any problem, so a phone whose access Google took back (or that was removed in the
    // Google account) can connect again, and still can if that first try fails.
    needsConnect: Boolean(problem),
    sync,
    connect,
    disconnect,
    setShown,
  };
}
