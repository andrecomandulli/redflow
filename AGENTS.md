# AGENTS.md

Instructions for AI agents working on this project.

## Project

**Redflow** (first called Task Dashboard): a personal dashboard for tracking tasks, productivity and projects, and for taking notes.

**Status:** first version works on Windows.

### Where things stand (2026-12-04)

- Project folder: `C:\Users\andre\Projects\task-dashboard`. This copy of AGENTS.md is the current one.
- Red approved the first-screen mockup: https://claude.ai/artifact/2L9EFSdbtYHE1fquHfUnMz
- Written: sidebar, add, complete, edit and delete tasks (delete asks first and is permanent), Today's focus, search, the dark look, SQLite storage, due dates, priorities, the My tasks page, projects with progress bars, the system tray, summary cards, notes with text formatting, sticky notes, and Google Calendar.
- Closing the window hides the app in the system tray. Quit is in the tray menu.
- Deleting a project keeps its tasks, without a project. Project names must be different from each other.
- Projects can be archived and brought back on the Projects page. An archived project keeps its tasks and notes but leaves the sidebar and the project pickers (it stays listed for a task or note already in it).
- Summary cards: Active (all unfinished), Completed today, Overdue, Upcoming (due after today), Done this week (with last week's total).
- The dashboard ends with "Finished this week": bars of tasks finished each day, Sunday to Saturday, with a hover label and a hidden table for screen readers. Each finish of a repeating task counts.
- Notes save automatically half a second after typing stops, and when the note closes or the app loses focus. A note can link to one project or one task. Deleting that project or task keeps the note.
- A note can be popped out as a sticky: a small window with its own color, pin, place and size, reopened when the app starts. While it is out, it can only be edited there, so two copies never overwrite each other.
- Formatted text is saved as editor JSON in `content`. `body` holds the same text without formatting, for search.
- Google Calendar: view, add, edit and delete events, on the Calendar page and in Today's events on the dashboard. Red's real account is connected. Setup steps are in `docs/google-calendar-setup.md`.
- The Calendar page opens as a week (Sunday to Saturday) with an hour grid; a list is one click away, and searching always shows a list. Clicking an event or task opens it in a window, and clicking an empty slot adds an event. An optional second time zone shows beside the local hours. The chosen view and time zone are kept in `localStorage`.
- The calendar also shows each repeating task's later dates, up to a year ahead, as dashed "↻" items. They are not tasks of their own: clicking one opens the real task. `withRepeats` in `src/calendar.js` must follow the same rules as `next_due` in `db.rs`.
- An event uses its own Google color when it has one (Google's named colors, mapped in `event_color` in `google.rs`), else its calendar's. Unanswered invitations are outlined, as in Google, and say "Not answered"; "Maybe" answers say so. Invitations show "Going? Yes / Maybe / No": Redflow reads the event's guest list from Google, changes only Red's answer and saves it with `sendUpdates=none`, so the organizer sees it in their calendar but gets no email (Red's choice). "No" hides the event, as Google does.
- Google holds the original events. The database keeps a copy (31 days back, 366 ahead) for offline viewing. It is refreshed at start, every 5 minutes and when the app gets focus. Changing events needs the internet.
- Editing or deleting a repeating event affects only that day. Guests are not emailed. Events Red can't change show "Open in Google".
- Settings holds Reminders and quick add, the Google Calendar connection, and Backups.
- Backups: copies of the database in `backups` next to `tasks.db` (`daily-YYYY-MM-DD.db`, `manual-…`, `before-restore-…`). One daily copy at start and checked hourly, 14 kept; 10 made by hand; 5 made before a restore. Restore checks the copy, saves the current data, replaces it and restarts the app. Red can also choose a second folder (such as OneDrive): every backup is then copied into a "Redflow backups" folder inside it, after each backup and hourly, and old ones are pruned there by the same rules. The choice is the `backup_extra_folder` setting. If the folder is missing, Settings says why the copy failed.
- Today's focus shows unfinished tasks that are overdue, due today or undated, plus those finished today. Tasks with a future date appear only in My tasks.
- When tasks are overdue, the dashboard opens with "Plan overdue tasks": Today, Tomorrow or another day for each, or all to today. Moving a repeating task restarts its repeats from the new date.
- Reminders are Windows notifications sent by a background thread every 30 seconds, also with the window closed: once a day at a chosen time (default 9:00) listing open tasks due today or overdue, and a chosen number of minutes (default 10) before each timed calendar event, skipping declined ones. Either can be turned off. Development builds show them as "Windows PowerShell"; installed builds show Redflow.
- Quick add: Ctrl+Shift+Space (Cmd on a Mac) in any program opens a small always-on-top box (window `quick-add`, made hidden at start). Enter adds the task with no date, today or tomorrow; Esc or clicking elsewhere hides it. Also in the tray menu. If another program owns the keys, Settings says so.
- The sidebar search looks through everything: tasks (including their checklist steps), projects, notes and calendar events, shown together on a Search page. Ctrl+F or Ctrl+K jumps to it; Esc clears it.
- A task can hold a checklist of steps (the `task_steps` table). The row shows "done/total"; deleting the task deletes its steps. When a repeating task moves to its next date, its steps are unticked.
- Automatic updates (from 0.4.1): Redflow checks GitHub's latest release 20 seconds after it starts and every 6 hours (`updates.rs`), shows "Redflow X is ready" with "Install and restart" or "Later", and has an Updates card in Settings. It installs only files signed with Red's private key, which lives in `%USERPROFILE%.tauriedflow-updater.key` (no password), never in the project. The public key is in `tauri.conf.json`. If the private key is lost, installed copies can't be updated and must be reinstalled by hand, so Red keeps a backup of it. Copies older than 0.4.1 have no updater: install 0.4.1 by hand once.
- Phone updates (Red's choice, 2026-12-06, instead of the Play Store for now): Android lets only the Play Store update an app silently, so the phone checks the same `latest.json` when it opens and when it comes back to the front (at most every 6 hours; `src/phone/usePhoneUpdate.js`), shows "Redflow X is ready" with Update and Later on Home, and has an Updates card in Settings (`src/phone/Updates.jsx`). Update downloads the phone file listed under `android.aarch64` (url and sha256; not under `platforms`, where the PC's updater wants a signature on every entry), checks its sha256, and hands it to Android (`src-tauri/src/phone/updates.rs` and the small Android plugin `InstallerPlugin.kt` in `gen/android/.../desktop/`, kept through release shrinking by `proguard-redflow.pro`). Android shows "Update this app?" and the person taps Update; the first time it opens "Install unknown apps" for Redflow, to be allowed once. Android installs an update only if it is signed with the same key, Redflow's phone key: `redflow-android.jks` with its password in `redflow-android.properties`, both in the same `.tauri` folder as the PC key (outside the project, never uploaded, never shown). `gen/android/app/build.gradle.kts` signs release builds with it (or the properties file named by `REDFLOW_ANDROID_SIGNING`). If the phone key is lost, phones must uninstall and reinstall Redflow once, so Red keeps a backup of both files with the PC key. Its certificate's SHA-256 starts 59:A7:64:8A. A development build can be pointed at a pretend server with `REDFLOW_PHONE_UPDATE_URL` set while building; on the emulator use `adb reverse tcp:<port> tcp:<port>` and `http://127.0.0.1:<port>`, because the emulator couldn't reach the PC through 10.0.2.2.
- To release: raise "version" in `src-tauri/tauri.conf.json`, commit, then run `node scripts/release.mjs --notes "What changed"` to build and check, and add `--publish` to create the GitHub release (installer, the phone file `Redflow_<version>_android-arm64.apk`, and `latest.json`). The script also builds the phone app for ordinary (arm64) phones and stops if it isn't signed with the phone key. Publish only when Red asks. Development builds can test against a pretend server with `REDFLOW_UPDATE_URL`.
- My tasks groups tasks as Overdue, Today, Upcoming, No date and Completed (latest 100).
- Latest release: 0.9.1 (2026-12-07), as an automatic update: an optional shortcut (like Ctrl+Space) to put a template in, so keywords can start the same way. 0.9.0 (2026-12-07) added Templates on the PC (keywords, the picker, #{input} questions, emoji, on/off switch and app lists). 0.8.x were the last before Templates. 0.7.0 (2026-12-06) added the off season switch. 0.6.1 added editable task types. 0.6.0 added the shift timer, cycle PDF, hours chart, Google Drive backups and export everything. 0.5.0 added the Hours & Invoices tracker. Releases go out as automatic updates; Red gets an installer only on request. First installer: 0.4.0 (2026-12-04), the first named Redflow: new look, repeating tasks, backups (with a second folder), reminders, quick add, search everything, checklists, archiving and daily planning. In `src-tauri/target/release/bundle/nsis/Redflow_0.4.0_x64-setup.exe`. 0.3.0 was the last named Task Dashboard.
- The app is named Redflow. The identifier `com.taskdashboard.desktop`, the project folder and the program file keep the old name, so Red's data and Google sign-in stay where they are. The next installer installs as a new app named Redflow: Red must uninstall Task Dashboard and leave its "delete app data" box unticked, or both copies would share one database.
- A daily or weekdays task may have no due date: it shows as "Every day" or "Every weekday" (its own group in My tasks, and in Today's focus), is never overdue, and is in the daily reminder. Ticking it marks it done for today; the next day `reopen_daily` (run on every task load) leaves a finished copy for that day and opens it again with its checklist unticked. A weekdays task without a date stays out of Today's focus and the reminder on Saturday and Sunday. Weekly and monthly tasks still need a date.
- Tasks can repeat daily, on weekdays (Monday to Friday: a Friday task moves to Monday), weekly or monthly, counted from the due date. A repeating task may have an end date ("until", the `repeat_until` column, layout version 11): ticking it when its next date would be past the end simply finishes it, the calendar shows no dates after it, and an every-day task without a date stops coming back and leaves Today's focus (My tasks says "ended"). Finishing one leaves a finished copy and moves the task to its first date after today; reopening the latest copy moves it back. Monthly tasks keep the chosen day (the 31st becomes the 30th or 28th in shorter months, then returns).
- Your name: the Dashboard greets you by the `your_name` setting (Settings → Your name, up to 40 characters, trimmed; empty removes it). With no name it says just "Good morning" and shows an "Add your name" link to Settings. Nothing is hard-coded, so each person who installs Redflow sees their own name.
- Off season: a switch in the sidebar above Settings (hover tip explains it), saved as the `off_season` setting ("1" when on). A daily or weekday task can be marked "Pause in off season" (the `seasonal` column, layout version 14; cleared for other repeats). A marked task says "Pauses in off season" all year (on the PC and the phone), so it's clear which ones the switch will pause (Red asked, 2026-12-06). While off season is on, marked tasks are listed greyed out under "Every day" with "Paused for off season", and are left out of Today's focus, overdue planning, the calendar and reminders (`db::PAUSED` is the shared SQL test; `list_tasks` returns `paused`). Turning it off moves dated marked tasks that fell behind to today (a weekday task to Monday at the weekend).
- Hours (sidebar item "Hours", tabs Overview, Cycle, Week, Stats, Logs) tracks paid hours and invoices. Billing cycles run 9th–23rd and 24th–8th, from 9 Jul 2026; `pay_cycles` always holds cycles through the end of next year (at least 2028, so 59 to start) and a day outside them gets its own cycle. Tables (layout version 12): `pay_cycles`, `time_entries`, `invoice_lines`, `rate_changes`, `pay_issues`. Dollars are whole cents; local amounts are decimals. A rate set on a cycle carries forward until a later cycle sets its own (only set values are stored; empty means inherited), and setting one adds a rate change log line. Pay is rounded once per task type per cycle. Task types live in the `task_types` table (layout version 13, `task_types.rs`), starting with Orientation, Messaging Shift, Shadowing, Meetings, Elearning, Other, and are edited on the Logs tab: add, rename, move up or down, remove. Entries and payments keep the type's name as text, so a rename updates `time_entries`, `invoice_lines` and the shift timer in one go. Removing a type nothing is logged under deletes it; one with history is hidden instead (not offered for new hours, still shown in its cycles' invoice lines, still allowed when editing its old entries) and can be shown again. At least one type must stay. New entries start on the second type in the list. Cycle status is worked out: Paid OK / Short / Over from received minus expected once any payment is entered, Awaiting when over with hours and no payment, else Pending. Totals and years count differences only for paid cycles; a cycle counts in the year it ends. Stats use cycles with hours; a month is two cycles. Weeks are Monday–Sunday across cycles, against a weekly target (default 35, setting `hours_weekly_target_minutes`). The dashboard shows "This week's hours", and quick add has a Task / Hours switch.
- Shift timer (`shift_timer.rs`, `src/ShiftTimer.jsx`): Start shift with a task type, on the Hours page, the Dashboard or the tray ("Start shift" / "Stop shift"). It is kept in the `hours_timer` setting, so it survives closing Redflow. Stop opens "Check your shift" (date = the day it started, time rounded to the minute) to edit, then Save adds it to the daily log; Resume carries on (the stopped time counts), Discard asks first. Stopping from the tray opens the Hours page.
- A cycle can be saved as a PDF: "Save as PDF" opens the print window with only a plain summary (`src/CyclePrint.jsx`, rendered outside #root so printing hides the app). Choose "Save as PDF" or "Microsoft Print to PDF" there.
- Stats starts with "Hours per cycle": bars for the last 12 cycles that have started, with the average as a dashed line, a hover/focus tooltip and a hidden table. Bar color #d95a5a (checked for contrast on the dark card).
- Backups: "Use Google Drive" sets Google Drive for desktop's folder (found by `drive.rs`: a drive letter's "My Drive", or My Drive / Google Drive in the home folder) as the second backup folder. Red chose Google Drive only, replacing any other second folder.
- Export everything (Settings, `export.rs`): a new "Redflow export YYYY-MM-DD HHMM" folder in Google Drive's "Redflow exports" folder or a picked folder, with CSV files (tasks, checklist steps, projects, notes, hours cycles, daily log, payments, rate changes, payment issues, weekly target) and each note as a .txt file. CSVs have a UTF-8 mark and text starting with = + - @ gets a leading ' so spreadsheets don't run it. They open in Google Sheets with Open with › Google Sheets; turning them into Sheets files automatically would need Sheets access from Google, not set up.
- The invoice comparison shows today's rate between two picked currencies (setting `hours_fx_from` / `hours_fx_to`) from Coinbase's public rates (no key, only the currency code is sent), kept 5 minutes and refreshed every 5 minutes while open, and converts the cycle's received and expected pay at it. Crypto codes are left out of the pickers.
- Git is set up. The code is in a public GitHub repository, andrecomandulli/redflow (remote `origin`, branch `main`), made public on 2026-12-04 for automatic updates. Push only when Red asks. Anyone can read it, so never commit passwords, keys, tokens or personal data. It holds code only: the database and backups stay on the computer.

## Owner

Red, the main user. The app may later be shared with others. Red builds with AI assistance and has no formal coding background.

- Explain choices and trade-offs in plain language.
- Give exact, copy-pasteable steps for anything Red has to run or configure.
- Say what changed and how to check that it works.

## Core areas

These describe the intended scope. Details are not final.

| Area | Purpose |
|---|---|
| Tasks | Create, edit, complete and prioritize tasks, with due dates |
| Projects | Group related tasks and show progress |
| Productivity | Show what got done over time |
| Notes | Capture notes, optionally linked to a task or project |
| Templates | PC only: a short keyword typed in any app turns into longer text, like BeefText |

## Platform

A native desktop app on Red's computer: its own window, opened like any other app, not a browser tab.

- No cloud hosting. Keep data on this computer. Google Calendar is the one exception, and it is optional.
- Work without an internet connection.

## Tech stack

- **App framework:** Tauri
- **Data:** SQLite, one local file on each user's computer
- **Screens:** React with JavaScript and plain CSS, built with Vite
- **Note formatting:** TipTap (free, MIT license, works offline)
- **Database access:** Rust, using the `rusqlite` library
- **Google Calendar:** Rust, using `ureq` (web requests), `keyring` (the computer's password store), `sha2`, `base64` and `getrandom` (secure sign-in), and Tauri's opener plugin (opens the browser)

Ask Red before adding frameworks, services or other major dependencies. Prefer few dependencies, free tools and data that can be exported and backed up.

## Platforms and sharing

- Windows is the primary platform. Red develops and tests on it.
- The app may be shared with Mac users, so keep code cross-platform: no Windows-only paths, shortcuts or APIs.
- Mac builds cannot be made on Windows. They need a Mac or a macOS build service such as GitHub Actions.
- Sharing without Mac security warnings needs Apple code signing and notarization (paid Apple Developer account).
- Each user's data stays on their own computer. Never bundle Red's data into a shared build.
- In progress (step 2 of docs/team-accounts-plan.md): moving to team accounts on Supabase, with Android to follow. Each person's data is private to them; sign-in is Google only, with a sign-up code; Red is the admin. Until this is finished and released, the app still uses the local SQLite file. Phase 2c is done in development builds: tasks, checklists, projects, off season, notes, hours (entries, cycles, payments, both logs), task types, the shift timer, the weekly target, local currency name, exchange pair and the greeting name all live online; each command checks `account::ENABLED` and keeps the local path for released builds (`ENABLED` is off in unit tests, so they keep checking the local code). `src-tauri/src/cloud.rs` holds the online helpers. Reading mostly goes through `cloud::snapshot`, which copies the tables needed into a fresh in-memory SQLite laid out like the local file, so the same tested reading code runs on it; changes go online, never into the copy (database functions in `supabase/migrations`, or plain table changes for simple rows). Still on each computer, by design: sticky note windows (the `note_windows` table, made only in development builds), reminder choices and what was already sent, the quick add keys, the backup folder, and the calendar (moves with Google sign-in in step 3). Phase 2e (`src-tauri/src/online_backup.rs`, `restore_everything` in the database, checked by `supabase/tests/restore_test.sql`): when online, the daily copy and "Back up now" save the person's online data as a file laid out exactly like the local one (built with `cloud::snapshot`), so the list, the second folder and Google Drive work unchanged. Each is stamped with the person's id (`backup_owner` in its settings) and a restore refuses another person's backup; a computer's file from before the move has no stamp and may be restored. A restore backs up what is online first, replaces it all in one transaction (a running shift timer stays), moves sticky windows to the notes' new ids, then restarts. The backup made just before the move is the `before-move` kind and is never cleared out. Online steps take the day from the computer (`date('now', 'localtime')`) and the time zone the window sends with `account_status`. `supabase/tests/tasks_test.sql` and `supabase/tests/notes_hours_test.sql` repeat the Rust tests against the online steps (the second also plays a second person who must see and change nothing); each must end with "ALL ... PASSED". Keep them in step when behavior changes. Phase 2d (`src-tauri/src/moving.rs`, the Move screen in `src/AccountGate.jsx`, `import_everything` in the database, checked by `supabase/tests/move_test.sql`): once per computer, in the main window, when the file has data, the account is empty and the local `moved_online` setting is unset, Redflow offers to move the file into the account. It backs up first, moves all in one transaction with new ids, refuses a second move, carries sticky windows over, then compares twelve numbers. Switch-over day, step by step, is docs/switch-over-day.md. Released builds use accounts since 0.8.0 (published 2026-12-06, `ENABLED = cfg!(not(test))`); the `switch-over` branch is merged and no longer needed. The real project has every database step applied and all five checks passed (2026-12-06). It was made after Supabase stopped giving signed-in people access to new tables by itself, so `20261210000001_table_access.sql` grants it out loud; any new table needs its own grant in its migration. Supabase refuses DELETE or UPDATE without a WHERE when it comes from the app (pg-safeupdate) but not from the connector's SQL, so database functions always name whose rows (`where user_id = (select auth.uid())`), and a step is only done once it has also been tried through the app.
- In progress (step 5, Android; Red's choices: all four main parts first, install from an APK file now and the Play Store after step 4, tested on the emulator and Red's phone). Phase 5a is done: Android Studio (with NDK and Command-line Tools) is installed, `ANDROID_HOME` and `NDK_HOME` are set for Red's Windows user, Rust has the four Android targets, and the emulator is "Medium_Phone_API_37.0". Use Android Studio's own Java for Android builds (`JAVA_HOME="C:/Program Files/Android/Android Studio/jbr"`); the system Java is 17. Build for the emulator with `npm run tauri android build -- --debug --apk --target x86_64` (`src-tauri/gen/android` is generated by `tauri android init` and kept in git, with `allowBackup="false"` added by hand). Phase 5b: the same code builds for phones. PC-only parts are behind `#[cfg(desktop)]` and `src-tauri/src/phone/` holds same-shaped stand-ins (tray, quick add, sticky windows, updates) that do nothing or say "That's only in Redflow for PC."; folder picking goes through `pick_folder`. Sign-ins are kept through `src-tauri/src/secrets.rs`: the system password store on a PC, a file in the app's private storage on a phone. On a phone the browser returns the sign-in through `redflow://auth/signed-in/<state>` (the deep-link add-on, phones only), which each Supabase project must list in its Redirect URLs as `redflow://**`. A debug build's WebView can be driven like the PC test copy after `adb forward tcp:9333 localabstract:webview_devtools_remote_<pid>`. Phase 5c, the phone layout (design F, "glanceable tiles", Red's pick from two rounds of designs): `src/main.jsx` shows `src/phone/PhoneApp.jsx` instead of `App` when the browser says Android or iPhone. Home is tiles (shift with Start/Stop and a live clock, today's tasks, this week's hours, the latest note, Add a task); Tasks has Today/Upcoming/All; adding or opening a task is a sheet from the bottom with when, priority, repeat (until a day, and Pause in off season for every-day tasks), project and the checklist; stopping a shift opens the "Shift ended" sheet (save to hours, keep going or discard). Notes reuse `NoteEditor` (with `phone`, no Make sticky); Hours shows the week, then one pay cycle at a time (‹ ›): its rates and date paid, its entries (tap to change or delete), what was paid per kind of shift, and links to Rate changes, Payment issues and Shift LOBs (what the phone calls kinds of shift; `src/phone/HoursLists.jsx`), all editable; `src/phone/forms.jsx` has the shared sheet form. Settings has name, weekly goal, off season, Google Calendar, Reminders, Shift LOBs, Admin (only for the admin) and Sign out. The exchange rate and the cycle PDF stay on the PC, and the phone says so. Backups are PC only and the phone doesn't mention them: a phone-only person relies on the online database (Red's choice, 2026-12-06). Phone reminders: a phone stops apps in the background, so instead of the PC's `send_reminders` loop (PC only) the phone sets Android alarms through the notification add-on: `src/phone/reminders.js` works out the next 7 times from the reminder choice in the phone's time zone and calls `schedule_phone_reminders`, which replaces the alarms (ids 7001–7007) with what is due each day, skipping days with nothing due. It runs again whenever the tasks change and when the app comes back to the front. Without the exact-alarm permission Android may hold one back a few minutes. Turning reminders on asks for the notification permission (the phone has no "Show a reminder now" button: Red took it out). Reminders before calendar events are alarms too (ids 7101–7160, `schedule_phone_event_reminders`), worked out by `eventAlarms` in `reminders.js` from the phone's copy of the events, a chosen number of minutes before (Off, 5, 10, 15, 30 or 60; the `eventMinutes` reminder choice), skipping all-day and declined events. The notification add-on's own list of pending alarms comes back empty on Android even when alarms are set; check with `adb shell dumpsys alarm` instead. Each screen and sheet is a `history.pushState` step, so the phone's Back button closes it. Styles are only in `src/phone/phone.css`, under `.phone`. When testing with scripts, tap with `adb shell input tap` rather than a script click: Android's Back skips history steps made without a real tap. Red installed 0.8.0 on their phone on 2026-12-06 (5d).
- Admin section (step 6, done 2026-12-06): only the admin sees it, as a card under Account in the PC's Settings (`src/AdminCard.jsx`) and as the Admin row and screen on the phone (`src/phone/AdminScreen.jsx`); both use `src/useAdmin.js`. It lists who joined (name, email, joined date, removed), removes someone or lets them back in (never the admin), and sets a new sign-up code (12+ characters; the current code is never shown). The Rust side (`admin_members`, `admin_set_removed`, `admin_set_signup_code` in `account.rs`) only passes the database's answer on: the database functions check that the caller is the admin.
- Phone calendar (done 2026-12-06, Red's choices: see events and get reminders, read only; connect on the phone itself, nothing stored online). Google won't let a phone app sign in through a browser, so `gen/android/.../GoogleCalendarPlugin.kt` asks Google Play services (`play-services-auth`, AuthorizationClient) for read-only access; Google shows its own account picker and Allow screen, so Red can pick their work account while signed in to Redflow with their personal email. `src-tauri/src/phone/google_calendar.rs` calls it; `google.rs` keeps the pass in memory for 45 minutes and asks Google again quietly after that, and the phone keeps only a "connected" mark in its secrets file. When Google won't answer quietly, the phone says to connect again and Settings shows Connect again. Syncing, the local copy and the calendar choices are the PC's own code (`google.rs`, `calendar.rs`). Screens: `src/phone/usePhoneCalendar.js` (syncs on opening and on coming back, at most every 15 minutes), `src/phone/CalendarScreens.jsx` (the Events tile on Home, the two-week Calendar screen, the Google Calendar tile in Settings). Google needs an Android client in the calendar's Google Cloud project with the package name and the release key's SHA-1 (step 7 of `docs/google-calendar-setup.md`); without it, Connect says Google doesn't recognize this Redflow. A debug build is signed with another key, so on the emulator real Google opens its screens but can't finish; test with `GOOGLE_TEST_URL` set when building (`option_env!`, development builds only), which makes the phone skip Google's screens and use the pretend server, reached through `adb reverse tcp:<port> tcp:<port>`.
- Supabase projects (organization "Redflow", us-east-2): **Redflow test** `nsmgvmvshavsulfbgtre` for all building and testing, and **Redflow** `cjrbtaixryzlomztxfwf`, the real one, untouched until Red's data moves. Database changes live in `supabase/migrations/` and are applied with the Supabase connector. `supabase/tests/protection_test.sql` plays people A, B and C and must end with "ALL PROTECTION CHECKS PASSED"; run it in the test project after every database change. Signing in (`src-tauri/src/account.rs`, `src/AccountGate.jsx`): Google through Supabase, with the sign-in kept in the password store under `<identifier>.account`. Only development builds sign in (`account::ENABLED`) and they use the test project; released builds use the real one once step 2 is done. The test project has two made-up people for automatic tests, t-admin@example.invalid (admin) and t-new@example.invalid, signed in with `account_test_sign_in` (development builds only); their password is kept only in the session scratchpad, never in the repo; if it's lost, set a new one with SQL in the test project. Google sign-in for Supabase uses a *Web application* client in a Google Cloud project named Redflow under Red's **personal** Google account (the calendar's Desktop client is a separate project under Red's work account). That project is in testing mode: only listed test users can sign in (Red's personal and work emails for now). Publishing needs a home page and privacy policy, which come with Google verification in step 4, along with the logo (`docs/redflow-logo-120.png`, 120×120). Red has joined the test project and is its admin. Each Supabase project needs its own redirect address added to that client (`https://<ref>.supabase.co/auth/v1/callback`), Google turned on with the client's ID and secret (typed by Red into Supabase, never into the chat), and `http://127.0.0.1:*/**` in its Redirect URLs. The public (publishable) key may be built into the app (Red's OK, 2026-12-06); the secret key and the database password never go in the code, on GitHub or into the chat.

- Templates (PC only, Red's request 2026-12-06: "exactly like BeefText"), built in four parts: 1) online storage, the Templates page, import and export (done in development builds); 2) typing a keyword in any app swaps in the text, pasted with its formatting, the clipboard put back afterwards, and every variable (`#{date}`, `#{clipboard}`, `#{cursor}`, `#{input:…}`, `#{combo:…}`, `#{key:…}`, `#{powershell:…}` and the rest, listed in `TemplatesPage.jsx`) (done in development builds). `src-tauri/src/expander.rs` holds what needs no Windows, with tests: finding the keyword at the end of what was typed (strict needs a space, a new line or nothing before it; the case must match; the longest wins) and turning a template into steps (paste, keys, wait, cursor back), each value worked out once so the plain and formatted text agree; dates use BeefText's format letters, `#{date}` and `#{time}` Windows' own short formats. `src-tauri/src/typing.rs` (Windows only, Microsoft's `windows` crate) watches the keyboard and mouse from its own thread, keeps the last 64 characters typed in the window in front (a click, arrows, Escape, a shortcut or another window start afresh), and skips Redflow's own windows, so keywords typed on the Templates page stay keywords. A second thread erases the keyword with Backspace, pastes each piece through the clipboard as text and "HTML Format" (a single paragraph is pasted as part of the line), presses keys, then waits 450 ms and puts back everything that was on the clipboard. What Redflow puts there is kept out of Windows' clipboard history, and the keys it presses are marked so the watcher skips them. `#{powershell:…}` runs the file with PowerShell, no window, for up to 20 seconds, allowed to run for that one time whatever the PC's script policy. `templates::ready` loads the templates at start, after each change and every 5 minutes, and keeps a copy in the app's folder (`templates-copy.json`) so they work at once and offline; signing out empties the list and deletes the copy. To test typing, use a window Redflow doesn't own: a small PowerShell WinForms window with a text box and a WebBrowser box (`designMode` content) that sends keys with SendKeys and reads what arrived worked; keys sent to a test Edge window from a background script did not arrive; 3) the picker and the `#{input}` window: the picker is a Templates tab in the quick add window (Ctrl+Shift+Space), next to Task and Hours, and opens near the text cursor; Task and Hours stay in the window's usual place, so the window moves when switching to or from Templates. A setting, "Shortcut opens" (Templates, Task or Hours; Templates by default, kept per PC), picks the tab the shortcut opens (done in development builds). The picker lists the enabled templates (best match first: keyword starts with the search, then keyword, name or text has it); arrows choose, Enter pastes, Esc closes. Before the window shows, `typing::remember_target` notes the window in front and its text cursor (from Windows' caret, or the mouse when an app doesn't report one); `put_near_cursor` puts the picker below the cursor, or above it when there's no room. Choosing pastes into the remembered window without erasing anything. `#{input:Question?}` opens the question window (`question.rs`) near the cursor and the template waits up to 10 minutes; Enter puts the answer in, Esc or clicking away leaves the keyword as typed. Each question has a number: the window also asks for the current question when it's shown or focused, and an answer counts only for its own question. The question window must stay listed in `capabilities/quick-add.json`, or it can't hear events. Testing note: the installed Redflow holds Ctrl+Shift+Space, so a test copy can't register it; change the shortcut in `quick_add.rs` for the test and change it back; 4) emoji, apps where templates are off, and settings (done in development builds): typing an emoji's name between two symbols (`:thumbs_up:` by default) swaps in the emoji, in any app and also at the end of a word. The names are each emoji's first name in the emojilib list (npm package `emojilib`, MIT; `emoji.rs` reads `node_modules/emojilib/dist/emoji-en-US.json` when compiled, so `npm install` must come before building), lower case, spaces and dashes as underscores; a template keyword wins over an emoji. The Templates page has a "Templates on/off" switch (the tray menu's "Turn templates off/on" does the same), an Emoji card (search, click copies the name) and a Settings card: emoji on/off, the symbols before and after the name (1 to 5 symbols, no letters, numbers or spaces), apps where templates stay off and apps where only emoji stay off. App lists are file names, one per line, `*` and `?` allowed, `KeePass` also matches `KeePass.exe` (`expander::app_matches`); Off and the app lists stop keywords and emoji typed; the picker still works. All of it is one setting, `templates_settings` (JSON), kept on each PC; `templates::apply_settings` hands it to the watcher (`typing::set_rules`) and the tray. When a typed keyword goes in is a setting too (`trigger` in `templates_settings`, Red's request 2026-12-07, like Beeftext): "instant" (as soon as it's typed, the default) or after a key: Ctrl+Space, Shift+Space, Space or Tab (`expander::TRIGGERS`). With a key, `typing::triggered` swallows it only when the text before it ends with a keyword (so keywords may start the same way, like /sig and /sig2), otherwise the key works as usual; a plain Space or Tab is typed again after the template. Emoji stay instant. Testing note: Red's installed Redflow (0.9.0 on) watches keys too, so test emoji in the test copy with other symbols (like `;`) or both copies swap them. Emoji names written inside a template (`Thanks :thumbs_up:`) are swapped for real emoji as it goes in, in the plain and formatted text (`emoji::replace_all`, in `typing::put_in`), following the same emoji on/off and app list; so chat apps like Zoom get real emoji. Redflow does not keep a list of the apps you type in (a "Used lately" list was taken out for privacy); it only looks at the app in front when a keyword is found. From the moment a keyword or emoji name is found until it's swapped in, `typing.rs` holds back new key presses and types them right after (not in Redflow's own windows, not shortcuts, at most 3 seconds), so typing on fast doesn't get erased; text typed that way isn't watched for keywords. Templates and their groups are stored online, private to each person (`supabase/migrations/20261211000001_templates.sql`, checked by `supabase/tests/templates_test.sql`, which must end with "ALL TEMPLATE CHECKS PASSED"), and are in backups, the move and restores. Keywords are one of each per person whatever the case, with no spaces, up to 40 characters. Strict works when the keyword is typed on its own; Loose also at the end of a longer word. The text keeps formatting as HTML (`html`, empty when there is none) next to plain text (`body`). Import reads Redflow's own .json, BeefText's .json and CSV (keyword, text, name); export writes .json (keeps groups and formatting) or CSV. The on/off switch, emoji settings and app lists are kept on each PC. The templates migration is on the test project only: apply it to the real project, and run its checks, before any release that has the Templates page.

## Design

- Clean and minimal, with no glow effects or heavy lines
- Dark only (Red's choice, 2026-12-04; the light/dark toggle was removed). Colors are shared variables at the top of `App.css`.
- Logo and icon: the "Bleed" R, a white R whose leg flows past the edge of a crimson tile (Red picked it from four options: https://claude.ai/artifact/NxkyApKByTRk1Ayt5aqzFx). The leg drops steeply and then sweeps right ("B2 · Strong drift", 2026-12-06), so the letter can't be mistaken for a P. The same leg is drawn in `app-icon.svg`, `app-icon-android.svg` and `src/icons.jsx`; change all three together. The source is `app-icon.svg`; after changing it, run `npx tauri icon app-icon.svg` and delete the `android` and `ios` folders it adds to `src-tauri/icons`. A dev build keeps the old icon until `src-tauri/build.rs` is touched. The phone icon is an Android "adaptive" icon: a white R on a clear layer (`app-icon-android.svg`, sized so phones' circle crop keeps the whole R) over a plain crimson color (`ic_launcher_background`, #B3202F, in `src-tauri/gen/android/app/src/main/res/values`). To remake it, run `npx tauri icon app-icon.svg -o <a scratch folder>` and copy its `android` folder into that `res` folder, then run `npx tauri icon app-icon-android.svg -o <another scratch folder>` and copy only its `ic_launcher_foreground.png` files over. Copying the `android` folder resets `ic_launcher_background.xml` to white: put #B3202F back. `mipmap-anydpi-v26/ic_launcher.xml` joins the two layers.
- Look, matched to colors measured from Red's reference screenshot: a near-black sidebar (#17181a) with gray icons and labels, where the open page is a soft red tint with a red icon, so the New task button is the only solid red there; a charcoal workspace (#27282c); lighter gray cards (#303136) with no borders and 20px corners; fields and the search pill #404146; search at the top right. Red #b13030 (`--accent`, Red's pick, darker than the reference's coral) is kept for main buttons, chart bars and checked boxes; red text uses #ec7a7a (`--accent-text`) so it is readable on the gray. Yellow #f9c55b (`--highlight`) marks today and warnings such as "overdue". Destructive confirm buttons use the danger tint, border and a warning icon, never a solid red. White on #b13030 is 6.3:1, easy to read. Icons are in `src/icons.jsx`.
- Metric units wherever measurements appear
- Readable contrast, keyboard access and layouts that work on small screens

### Layout reference

Inspired by a screenshot Red shared (an app called Cadence). Use it for ideas; do not copy its name or branding.

- Left sidebar: new task, search, main views, active projects, notes and settings
- Top of dashboard: date, greeting and a short note on what needs attention
- Summary cards: active, completed today, overdue, upcoming and weekly completion
- Main column: today's focus list and daily planning for overdue tasks
- Side column: weekly productivity bar chart and project progress bars

### First version

- Sidebar
- Add and complete tasks
- Today's focus list

Summary cards, the weekly chart, project progress and daily planning come later.

The screenshot also shows inbox, areas, habits and streaks, which are not in scope unless Red asks.

## Working rules

- Do not build an installer until Red asks for one. Test with `npm run tauri dev`.
- Red asked to keep building on suggestions: pick the next sensible step within the scope above, and explain it.
- Make small, focused changes. Get one feature working before starting the next.
- Ask before adding features, dependencies or paid services.
- Ask before deleting data or changing how it is stored.
- Never commit passwords, API keys or tokens. Never hard-code them.
- The Google client ID, secret and sign-in belong only in the computer's password store. Red types them into the app, never into a chat.
- Test a change before calling it done. If you could not test it, say so.
- Keep this file current when a decision is made or a command is added.

## Commands

Run these in the project folder.

| Command | What it does |
|---|---|
| `npm install` | Download the packages (first time only) |
| `npm run tauri dev` | Open the app for development; the first run takes several minutes |
| `cargo test --manifest-path src-tauri/Cargo.toml` | Test the task storage |
| `npm run tauri build -- --bundles nsis` | Make the Windows installer, in `src-tauri/target/release/bundle/nsis/` |

Quit any running copy from the tray before `npm run tauri dev`. Only one copy can run, so otherwise the running one opens instead of the new code.

Windows needs Node.js, Rust and Microsoft C++ Build Tools.

Installed copies update themselves from GitHub releases (see "Automatic updates" and "Phone updates" above; release with `scripts/release.mjs`). The installer is not code-signed, so Windows may show a warning.

### Where things are

- `src/App.jsx` and `src/App.css`: the screen, and its colors
- `src/AddTask.jsx` and `src/TaskRow.jsx`: the new task form, and one task in a list
- `src/TaskFields.jsx` and `src/dates.js`: project, priority, due date and repeat controls, and date wording
- `src/ProjectsPage.jsx`: the project list and progress bars
- `src/SummaryCards.jsx` and `src/WeekChart.jsx`: the counts at the top of the dashboard, and the weekly chart
- `src/NotesPage.jsx` and `src/NoteEditor.jsx`: the note list, and the open note
- `src/useNote.js`: loading and automatic saving, shared by the main editor and stickies
- `src/TextEditor.jsx`: the formatting buttons and text box
- `src/StickyNote.jsx` and `src-tauri/src/sticky.rs`: what a sticky shows, and its window. Sticky colors are listed in `StickyNote.jsx`, `notes.rs` and `App.css`.
- `src/rows.jsx`: edit and delete steps shared by tasks, projects and events
- `src/CalendarPage.jsx` and `src/events.jsx`: the Calendar page with its list and windows, Today's events, and one event with its form
- `src/WeekView.jsx` and `src/week.js`: the weekly grid, and where events go in it
- `src/useCalendar.js` and `src/calendar.js`: when to sync, and event dates and times
- `src/SettingsPage.jsx`: connecting Google and choosing calendars
- `src-tauri/src/google.rs` and `google_commands.rs`: sign-in and talking to Google, and the commands the screen calls
- `src/BackupsCard.jsx` and `src-tauri/src/backup.rs`: the Backups card, and making, pruning and restoring copies
- `src/RemindersCard.jsx`, `src-tauri/src/reminders.rs` and `settings.rs`: reminder settings and rules, and small saved choices
- `src/QuickAdd.jsx` and `src-tauri/src/quick_add.rs`: the quick add box (Templates picker, Task, Hours), its window, where it opens and key combination
- `src/TemplateQuestion.jsx` and `src-tauri/src/question.rs`: the small window that asks for `#{input:…}` answers (Windows only)
- `src/SearchResults.jsx`: searching everything
- `src/Checklist.jsx`: the steps inside a task
- `src/useUpdate.js`, `src/UpdatesCard.jsx`, `src-tauri/src/updates.rs` and `scripts/release.mjs`: automatic updates, and making a release
- `src/phone/usePhoneCalendar.js`, `src/phone/CalendarScreens.jsx`, `src-tauri/src/phone/google_calendar.rs`, `gen/android/.../GoogleCalendarPlugin.kt`: the phone calendar and its sign-in
- `src/phone/usePhoneUpdate.js`, `src/phone/Updates.jsx`, `src-tauri/src/phone/updates.rs`, `gen/android/.../InstallerPlugin.kt`: phone updates
- `src/TemplatesPage.jsx` and `src-tauri/src/templates.rs`: the Templates page (list, group chips, editor with variables, import and export), and template storage, file reading and writing, with tests
- `src-tauri/src/expander.rs` and `typing.rs`: typing templates in other apps (the keyword and variables, with tests; then the keyboard watcher, pasting and the clipboard, Windows only)
- `src/TemplateSettings.jsx` and `src-tauri/src/emoji.rs`: the Templates on/off switch, the settings card (emoji, app lists), the emoji list; emoji names and finding `:name:` as typed, with tests
- `src-tauri/src/calendar.rs`: the local copy of calendars and events, and its tests
- `src-tauri/src/notes.rs`: note storage and its tests
- `src-tauri/src/tray.rs`: the tray icon and its menu
- `src-tauri/src/hours.rs`: billing cycles, rates, pay, totals, stats and weeks, worked out from plain rows, with tests. `hours_store.rs`: its tables and the commands the Hours page calls. `task_types.rs`: the editable task types. `exchange.rs`: today's exchange rate.
- `src/HoursPage.jsx` (tabs, overview, week, stats, the dashboard card), `src/HoursCycle.jsx` (one cycle: rates, daily log, invoice comparison, exchange rate), `src/HoursLogs.jsx`, `src/TaskTypes.jsx` (the task types card), `src/useHours.js` and `src/hoursFormat.js`
- `src-tauri/src/db.rs`: storage and its tests. To change the layout, add a step to `migrate`; never edit an old step.
- `src-tauri/src/lib.rs`: the commands the screen can call
- Red's tasks: `%APPDATA%\com.taskdashboard.desktop\tasks.db`, outside the project. Changing `identifier` in `tauri.conf.json` makes the app look in a different folder.
- To test without touching Red's tasks, run with another identifier: `npm run tauri dev -- --config <file>`, where the file contains `{"identifier":"com.taskdashboard.test"}`. This also keeps the Google sign-in separate.
- To test the calendar without a Google account, set `GOOGLE_TEST_URL` to a pretend server's address. Only development builds read it; phone builds read it when they are built.

## Open decisions

- [ ] How Mac builds are made and whether to pay for Apple signing
- [ ] How to export data, and whether backups should also go off this computer
- [ ] Other integrations (for example Trello)
- [ ] Which productivity measures to track

## Decision log

| Date | Decision | Reason |
|---|---|---|
| 2026-12-04 | Created AGENTS.md | Set shared guidance before building |
| 2026-12-04 | Localhost desktop app | Red's choice |
| 2026-12-04 | Native desktop app instead of a browser-based localhost app | Red's preference |
| 2026-12-04 | Tauri with SQLite | Light native app with local data |
| 2026-12-04 | Windows first, keep Mac support possible | Red uses Windows and may share with Mac users |
| 2026-12-04 | Light and dark mode toggle | Red's choice |
| 2026-12-04 | First version: sidebar, tasks and Today's focus | Charts need real task data first |
| 2026-12-04 | React for the screens | Red's choice |
| 2026-12-04 | Project moved to the Projects folder | Keeps it apart from Claude's own files |
| 2026-12-04 | First-screen mockup approved | Red's choice |
| 2026-12-04 | Installers only when Red asks | Avoid a new one after every change |
| 2026-12-04 | Added due dates and priorities to saved tasks | Needed for My tasks and later summary cards |
| 2026-12-04 | Closing the window keeps the app in the tray | Red's choice |
| 2026-12-04 | Added Tauri's single-instance plugin | Stops a second copy starting while the app is hidden |
| 2026-12-04 | Added projects; deleting one keeps its tasks | Avoids losing tasks by accident |
| 2026-12-04 | Added notes, saved automatically | Nothing typed should be lost |
| 2026-12-04 | Sticky notes stay on top unless unpinned | Red's choice |
| 2026-12-04 | TipTap for text formatting | Red approved the add-on |
| 2026-12-04 | Google Calendar: show and change events | Red's choice |
| 2026-12-04 | Red's own Google Cloud project, sign-in kept in the password store | Free, and no secrets in the project |
| 2026-12-04 | Weekly calendar view, based on Google Calendar's | Red's choice |
| 2026-12-04 | Renamed the app Redflow, kept the identifier | Red's choice; keeps data and sign-in |
| 2026-12-04 | Crimson colors, amber for warnings | Red's choice; red warnings would blend in |
| 2026-12-04 | Repeating tasks move forward and leave a finished copy | Keeps notes linked and history counted |
| 2026-12-04 | Redflow logo: the Bleed R on crimson | Red's choice; replaced a tick icon Red disliked |
| 2026-12-06 | R's leg drops, then sweeps right | Red: the old shallow leg could read as a stylized P |
| 2026-12-06 | Phone updates: the app finds and downloads them, Android asks to confirm | Red's choice over Obtainium or the Play Store for now; signed with a phone key kept beside the PC key |
| 2026-12-04 | Daily local backups, 14 kept, with restore | Red's choice; protects against mistakes and damaged files |
| 2026-12-04 | Weekly chart: one red bar series, no chart library | Red's choice; keeps dependencies few |
| 2026-12-04 | Events keep Google colors and invitation answers | Red asked for a view closer to Google Calendar |
| 2026-12-04 | Archive projects instead of only deleting them | Keeps finished work out of the way without losing it |
| 2026-12-04 | Daily planning card for overdue tasks | From the original layout; Red's choice |
| 2026-12-04 | Private GitHub copy of the code | Off-computer copy of the code; Red approved |
| 2026-12-04 | Second backup folder, reminders, quick add, search everything, checklists | Red's choice of 5 suggestions; adds Tauri's official dialog, notification and global-shortcut plugins |
| 2026-12-04 | Dark-only look: crimson-rose sidebar, obsidian workspace, bordered cards, outlined destructive buttons | Red's reference screenshot and notes; cool rose to match cool grays |
| 2026-12-04 | Dark sidebar and the reference's charcoal, gray and coral colors | Red found the red sidebar off; colors measured from the reference |
| 2026-12-04 | Main color #b13030 instead of coral | Red's choice; white text on it is also easier to read |
| 2026-12-04 | Automatic updates from signed GitHub releases | Red's choice; repository made public for it; signed so only Red's builds install |
| 2026-12-04 | Daily tasks without a date ("Every day") | Red's choice, for things done the same day |
| 2026-12-04 | Answer invitations in Redflow, without emailing the organizer | Red's choice |
| 2026-12-04 | "Weekdays" repeat, separate from "Daily" | Red's choice: some daily tasks aren't for weekends |
| 2026-12-04 | Repeating tasks can have an end date ("until") | Red's choice, over a start date or "every N days" |
| 2026-12-04 | Releases go out as automatic updates; installers only when Red asks | Red's choice |
| 2026-12-04 | Hours & invoice tracker inside Redflow, with Hours as one sidebar item with tabs | Red's design; one item keeps the sidebar short |
| 2026-12-04 | Cycle status worked out from payments, not picked by hand | Default Red accepted |
| 2026-12-04 | Live exchange rate from Coinbase's public rates | Red wanted updates more than once a day, with no sign-up |
| 2026-12-04 | Shift timer with a review before saving | Red's choice |
| 2026-12-04 | Cycle export as PDF through the print window | Red chose PDF only; the print window needs no new library |
| 2026-12-04 | Backups: Google Drive for desktop as the one second folder | Red's choice |
| 2026-12-04 | Export everything as CSV files for Google Sheets, no Excel | Red's choice |
| 2026-12-04 | Editable task types; a used type is hidden, not deleted | Red asked for editable types; hiding keeps past hours and pay intact |
| 2026-12-05 | Off season switch above Settings; paused tasks greyed out | Red's choices |
| 2026-12-06 | Team accounts on Supabase: private data per person, Google sign-in with a sign-up code, Red as admin, internet only, Google verification instead of a Workspace-internal app | Red's choices |
| 2026-12-06 | Greeting name is a setting, not hard-coded | Red: teammates will use Redflow too (first step toward accounts on Supabase) |
| 2026-12-06 | No backups for phone-only people for now; they rely on the online database (Supabase free plan, no restorable backups) | Red accepted the risk over phone backups or Supabase Pro |
| 2026-12-06 | Templates, like BeefText, all its features, with formatting; stored online; its own sidebar item, one list with group chips, picker near the cursor | Red's choices |
| 2026-12-06 | The template picker is a tab of the quick add window, opened by its shortcut by default; "Shortcut opens" setting (Templates, Task or Hours); picker near the cursor, Task and Hours in the usual place | Red's choices (option B) |
| 2026-12-06 | Templates use Microsoft's `windows` crate (typing and pasting into other apps) and the emojilib emoji list | Red approved both |
| 2026-12-06 | Phone calendar: read only with reminders, connected on the phone, nothing stored online; adds Google's `play-services-auth` | Red's choices; Google allows no browser sign-in for phone apps, and Red approved the library |
