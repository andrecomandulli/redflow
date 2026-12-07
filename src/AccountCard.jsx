import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import AdminCard from "./AdminCard";

/** Who is signed in, with Sign out, and the Admin section for the admin. Hidden in builds without accounts. */
export default function AccountCard() {
  const [status, setStatus] = useState(null);

  useEffect(() => {
    invoke("account_status").then(setStatus).catch(() => {});
  }, []);

  async function signOut() {
    await invoke("account_sign_out").catch(() => {});
    window.location.reload();
  }

  if (!status?.enabled || !status.signedIn) return null;
  return (
    <>
    <section className="card" aria-labelledby="account-heading">
      <h2 id="account-heading">Account</h2>
      <div className="calendar-bar">
        <span>Signed in as {status.email}</span>
        <button className="secondary" onClick={signOut}>Sign out</button>
      </div>
    </section>
    {status.isAdmin && <AdminCard />}
    </>
  );
}
