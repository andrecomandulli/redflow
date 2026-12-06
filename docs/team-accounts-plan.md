# Plan: team accounts on Supabase (step 2)

Written 2026-12-06. This is a plan only. Nothing in it is built yet.

## The goal

Redflow keeps everyone's tasks, notes, hours and invoices in an online database (Supabase) instead of a file on one PC. That lets the same person use Redflow on their PC and, later, on their Android phone. It also lets teammates have their own accounts.

## Already decided

- Every person has their own account, and all their data is private to them. Nothing is shared between teammates.
- People sign in with Google only. A new person enters a **sign-up code** once.
- Red is the admin and is the only one who sees the Admin section. The database refuses admin actions from anyone else.
- Redflow carries Supabase's **public** key. The **secret** key and the database password never go in the code, on GitHub or into the chat.
- Internet only. If the connection is down, Redflow says so instead of saving.
- Google verification comes later, in step 4. Until then, sign-in runs in Google's testing mode: up to 100 people, who sign in again every 7 days.

## How it fits together

- **Redflow on each device** keeps all of its own logic: repeating tasks, off season, hour totals, invoices and the PDF. The phone app will reuse that same logic later.
- **Supabase** stores the data. Every table has a rule that a signed-in person can only ever read and change their own rows.
- Actions that change several things at once, such as turning off season off or renaming a task type, run as one step inside the database. That way they either fully happen or don't happen at all.

## The phases

Each phase ends with something tested before the next one starts.

### 2a. Foundations in Supabase

1. **Connect Supabase to Claude.** Red approves the Supabase connector in the browser. Red's password never comes to Claude. With it, I can create the tables and check the protection rules myself.
2. **Set up a second, free Supabase project called "Redflow test".** All building and testing happens there, so Red's real data is never touched while work is in progress.
3. **Create the tables:** tasks, projects, checklist steps, notes, task types, time entries, pay cycles, pay issues, rate changes, invoice lines, the running timer, and per-person settings. Also:
   - a profiles table holding each person's name and the admin mark;
   - a sign-up code table, where the code is stored only in scrambled form.
4. **Protection on every table, locked by default,** plus automatic checks. These sign in as person A and try to read and change person B's data, and they must get nothing.
5. **Allow Google sign-in only,** and turn off email sign-ups.

### 2b. Signing in to Redflow

1. When Redflow starts, it shows **Sign in with Google**. The sign-in is kept in the Windows password store, as it is today.
2. The first time, Redflow asks for the **sign-up code**. Sign-up pauses after a few wrong tries.
3. Google sign-in reuses Red's existing Google Cloud project. Red adds Supabase as a sign-in place and types the Google secret into Supabase's own website. Claude guides this step but never sees the secret.
4. There will be a **Sign out** option in Settings.

### 2c. Switching Redflow's data over

Redflow has about 150 places that read or save data. They switch from the file to Supabase one area at a time, and each area is tested before the next:

1. Tasks, projects and checklist steps.
2. Notes.
3. Hours: entries, task types, pay cycles, invoices and the shift timer.
4. Per-person settings: name, off season and the currency pair.

These things **stay on each device**, because they belong to that computer:

- reminder times;
- quick add;
- the backup folder;
- sticky note windows;
- the copy of Google Calendar events.

### 2d. Moving Red's data

Red keeps using Redflow every day, so the copy happens on the day of the switch, not before; anything added in between would otherwise be missing online. That is why backups (2e) are built before the switch.

1. Redflow offers **Move my data** once, the first time someone signs in on a computer whose file has data and whose account is still empty. **Start with an empty account instead** is the other choice.
2. It makes a backup of the file first, then moves everything in one go: all of it arrives, or none of it does. Links between tasks, projects, notes and hours follow. A second move is refused.
3. It then shows the numbers on this computer and online side by side: tasks, finished tasks, checklist steps, projects, notes, task types, pay cycles, hour entries, hours, money received, rate changes and payment issues.
4. The file on the computer is never changed, and stays as a fallback for at least a few months.

Built and rehearsed on 2026-12-06 with a copy of Red's data in the test project (all twelve numbers matched; the copy was deleted afterwards).

Switch-over day (step by step in docs/switch-over-day.md):

1. Red turns on Google sign-in for the real project, as for the test one.
2. Claude applies the database steps in `supabase/migrations` to the real project and sets a starting sign-up code (Red changes it later in the Admin section).
3. With Red's yes, 0.8.0 is published with accounts turned on.
4. Red signs in, joins, presses **Move my data** and checks that the numbers match.

### 2e. Backups after the move

The free Supabase plan has no backups of its own, so Redflow keeps making them. Built on 2026-12-06:

1. Once a day, and with **Back up now**, Redflow saves the person's online data as a file laid out exactly like today's backups. The 14 daily copies, the second folder and Google Drive work as before.
2. Each backup is stamped with whose data it is. Restoring someone else's backup is refused.
3. Restoring first backs up what is online now, then replaces it all in one go: if anything fails, nothing changes. A running shift timer is left alone, and sticky windows stay with their notes.
4. The backup made just before the move ("Before moving online") is never cleared out.

Checked with database tests and a run in the test copy (back up, change, restore, someone else's backup refused).

## What changes for Red day to day

- Redflow needs internet. Saving takes a fraction of a second longer, because it goes online.
- If Supabase isn't used for a week, the free plan pauses it. With daily use, that doesn't happen.
- Nothing changes in Red's installed Redflow until the whole of step 2 is finished and published, probably as 0.8.0.

## What Red needs to do

1. Approve the Supabase connector (a browser sign-in).
2. Create the "Redflow test" project, with Claude's guidance.
3. Turn on Google sign-in in Supabase's website, with Claude's guidance.
4. Never paste the secret key, the database password or the Google secret into the chat.
   - The project address and the **public** key are fine to share.

## Size

Expect step 2 to take several sessions. The phone app (step 5) starts after it.
