import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

/** The Admin section's data: who has joined, and the two things the admin can change.
 * The database refuses all of it to anyone but the admin; the screens only hide it. */
export function useAdmin() {
  const [members, setMembers] = useState(null);
  const [error, setError] = useState("");

  const refresh = useCallback(async () => {
    try {
      setMembers(await invoke("admin_members"));
      setError("");
    } catch (e) {
      setError(`Could not load the people who joined. ${e}`);
    }
  }, []);

  useEffect(() => { refresh(); }, [refresh]);

  /** Removes someone's access or gives it back. Returns whether it worked. */
  async function setRemoved(member, removed) {
    try {
      await invoke("admin_set_removed", { person: member.user_id, removed });
      await refresh();
      return true;
    } catch (e) {
      setError(`Could not change ${member.name || member.email}'s access. ${e}`);
      return false;
    }
  }

  /** Returns "" when the new code was saved, or what went wrong. */
  async function setCode(code) {
    try {
      await invoke("admin_set_signup_code", { code });
      return "";
    } catch (e) {
      return String(e);
    }
  }

  return { members, error, refresh, setRemoved, setCode };
}

export function joinedOn(member) {
  return new Date(member.joined_at).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
}
