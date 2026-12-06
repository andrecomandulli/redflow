import React from "react";
import ReactDOM from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import App from "./App";
import AccountGate from "./AccountGate";
import QuickAdd from "./QuickAdd";
import StickyNote from "./StickyNote";

// Sticky note windows are labelled "note-" and the note's id. See sticky.rs.
const label = getCurrentWindow().label;
const sticky = label.match(/^note-(\d+)$/);

ReactDOM.createRoot(document.getElementById("root")).render(
  <React.StrictMode>
    {sticky ? <StickyNote noteId={Number(sticky[1])} /> : label === "quick-add" ? <QuickAdd /> : <AccountGate><App /></AccountGate>}
  </React.StrictMode>,
);
