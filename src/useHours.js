import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/** The Hours page's data, and a way to change it and load it again. */
export function useHours(onError) {
  const [report, setReport] = useState(null);
  const [rateChanges, setRateChanges] = useState([]);
  const [issues, setIssues] = useState([]);
  // Every task type, hidden ones too, for the editor on the Logs tab.
  const [taskTypes, setTaskTypes] = useState([]);
  // The shift timer: { timer, last_task_type }.
  const [timer, setTimer] = useState(null);

  const refresh = useCallback(async () => {
    const [next, changes, found, shift, types] = await Promise.all([
      invoke("hours_report"), invoke("list_rate_changes"), invoke("list_pay_issues"), invoke("timer_status"),
      invoke("list_task_types"),
    ]);
    setTaskTypes(types);
    setTimer(shift);
    setReport(next);
    setRateChanges(changes);
    setIssues(found);
  }, []);

  useEffect(() => {
    refresh().catch((e) => onError(`Could not load your hours. ${e}`));
    // Hours logged from quick add.
    const stops = ["hours-changed", "timer-changed"].map((name) => listen(name, () => refresh().catch(() => {})));
    return () => stops.forEach((stop) => stop.then((unlisten) => unlisten()));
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

  return { report, rateChanges, issues, timer, taskTypes, refresh, change };
}
