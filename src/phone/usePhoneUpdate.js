import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

const CHECK_EVERY = 6 * 60 * 60 * 1000;
const LAST_CHECK = "redflow-phone-update-checked";

/** A newer Redflow for the phone. It checks when the app opens and when it comes back to the front
 * (at most every 6 hours on its own); "Update" downloads it and opens Android's "Update this app?" box. */
export function usePhoneUpdate() {
  const [available, setAvailable] = useState(null); // null, or { version, notes }
  const [state, setState] = useState("idle"); // idle, checking, current, downloading
  const [problem, setProblem] = useState("");
  const [later, setLater] = useState(false);

  async function check(quiet = false) {
    if (!quiet) { setState("checking"); setProblem(""); }
    try {
      const found = await invoke("check_for_update");
      localStorage.setItem(LAST_CHECK, String(Date.now()));
      setAvailable(found);
      if (found) setLater(false);
      if (!quiet) setState(found ? "idle" : "current");
    } catch (e) {
      if (!quiet) { setProblem(String(e)); setState("idle"); }
    }
  }

  useEffect(() => {
    const due = () => Date.now() - Number(localStorage.getItem(LAST_CHECK) || 0) > CHECK_EVERY;
    const first = setTimeout(() => check(true), 4000);
    const onShow = () => { if (document.visibilityState === "visible" && due()) check(true); };
    document.addEventListener("visibilitychange", onShow);
    return () => { clearTimeout(first); document.removeEventListener("visibilitychange", onShow); };
  }, []);

  async function install() {
    setState("downloading");
    setProblem("");
    try {
      // Android takes over from here; once installed, the new version opens in Redflow's place.
      await invoke("install_update");
      setState("idle");
    } catch (e) {
      setProblem(String(e));
      setState("idle");
    }
  }

  return { available, state, problem, later, check, install, dismiss: () => setLater(true) };
}
