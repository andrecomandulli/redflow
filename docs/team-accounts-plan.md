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

1. Before anything else, take a full backup and a full export of the current file.
2. Copy everything into Red's account.
3. Check that the numbers match: tasks, notes, hours and totals.
4. Keep the old file untouched, as a fallback, for at least a few months.

### 2e. Backups after the move

The free Supabase plan has no backups of its own, so Redflow keeps making them. Each one is an export of the person's own data, saved to their backup folder and Google Drive, and can be restored from.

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
