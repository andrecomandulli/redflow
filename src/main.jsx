import React from "react";
import ReactDOM from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import App from "./App";
import StickyNote from "./StickyNote";

// Sticky note windows are labelled "note-" and the note's id. See sticky.rs.
const sticky = getCurrentWindow().label.match(/^note-(\d+)$/);

ReactDOM.createRoot(document.getElementById("root")).render(
  <React.StrictMode>
    {sticky ? <StickyNote noteId={Number(sticky[1])} /> : <App />}
  </React.StrictMode>,
);
