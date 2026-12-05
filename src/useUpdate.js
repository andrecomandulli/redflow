import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/** A newer version of Redflow, found at start, every few hours, or with "Check for updates". */
export function useUpdate() {
  const [version, setVersion] = useState("");
  // null, or { version, notes } for a newer version that can be installed.
  const [available, setAvailable] = useState(null);
  const [state, setState] = useState("idle"); // idle, checking, current, installing
  const [problem, setProblem] = useState("");
  const [later, setLater] = useState(false);

  useEffect(() => {
    invoke("app_version").then(setVersion).catch(() => {});
    const stop = listen("update-available", (event) => {
      setAvailable(event.payload);
      setLater(false);
    });
    return () => { stop.then((unlisten) => unlisten()); };
  }, []);

  async function check() {
    setState("checking");
    setProblem("");
    try {
      const found = await invoke("check_for_update");
      setAvailable(found);
      setState(found ? "idle" : "current");
    } catch (e) {
      setProblem(`Could not check for updates. ${e}`);
      setState("idle");
    }
  }

  async function install() {
    setState("installing");
    setProblem("");
    try {
      // When this works, Redflow closes and the new version opens.
      await invoke("install_update");
    } catch (e) {
      setProblem(`Could not install the update. ${e}`);
      setState("idle");
    }
  }

  return { version, available, state, problem, later, check, install, dismiss: () => setLater(true) };
}
