//! Stand-ins for the PC-only parts on a phone (Android): the tray icon, the quick-add keys,
//! sticky note windows and automatic updates. Each keeps the PC part's shape, so the rest of
//! Redflow is the same on both; a phone just has nothing to show or does nothing.

/// Said when the phone is asked for something only the PC version does.
pub const PC_ONLY: &str = "That's only in Redflow for PC.";

pub mod quick_add;
pub mod sticky;
pub mod tray;
pub mod updates;
pub mod google_calendar;
