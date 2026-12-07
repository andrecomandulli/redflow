import React from "react";
import ReactDOM from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import App from "./App";
import PhoneApp from "./phone/PhoneApp";
import AccountGate from "./AccountGate";
import QuickAdd from "./QuickAdd";
import StickyNote from "./StickyNote";
import TemplateQuestion from "./TemplateQuestion";

// Sticky note windows are labelled "note-" and the note's id. See sticky.rs.
const label = getCurrentWindow().label;
const sticky = label.match(/^note-(\d+)$/);
// Phones get their own layout, made for one hand and small screens.
const phone = /Android|iPhone|iPad/i.test(navigator.userAgent);

ReactDOM.createRoot(document.getElementById("root")).render(
  <React.StrictMode>
    {sticky ? <StickyNote noteId={Number(sticky[1])} />
      : label === "quick-add" ? <QuickAdd />
      : label === "template-question" ? <TemplateQuestion />
        : <AccountGate>{phone ? <PhoneApp /> : <App />}</AccountGate>}
  </React.StrictMode>,
);
