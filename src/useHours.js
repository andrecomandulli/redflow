import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/** The Hours page's data, and a way to change it and load it again. */
export function useHours(onError) {
  const [report, setReport] = useState(null);
  const [rateChanges, setRateChanges] = useState([]);
  const [issues, setIssues] = useState([]);

  const refresh = useCallback(async () => {
    const [next, changes, found] = await Promise.all([
      invoke("hours_report"), invoke("list_rate_changes"), invoke("list_pay_issues"),
    ]);
    setReport(next);
    setRateChanges(changes);
    setIssues(found);
  }, []);

  useEffect(() => {
    refresh().catch((e) => onError(`Could not load your hours. ${e}`));
    // Hours logged from quick add.
    const stop = listen("hours-changed", () => refresh().catch(() => {}));
    return () => { stop.then((unlisten) => unlisten()); };
  }, [refresh, onError]);

  /** Runs a command and reloads. Returns { value } when it worked, or { error } to show by the form. */
  const change = useCallback(async (command, args = {}) => {
    try {
      const value = await invoke(command, args);
      await refresh();
      return { value };
    } catch (e) {
      return { error: String(e) };
    }
  }, [refresh]);

  return { report, rateChanges, issues, refresh, change };
}
