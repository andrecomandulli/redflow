# Switch-over day

The day Redflow moves from the file on Red's computer to Red's online account. Everything is built and rehearsed in the test project; this is the order for the real one. Plan about an hour. Pick a day when Red can check the numbers calmly afterwards.

The code that turns accounts on for released versions is kept apart, on the `switch-over` branch (version 0.8.0), so nothing goes live by accident. It is merged into `main` only on the day, at step 4.

## Before the day

1. **Does anyone else have Redflow installed?** 0.8.0 reaches every installed copy as an automatic update. Each person then needs to sign in with Google and enter the sign-up code. While Google sign-in is in testing mode, only the emails listed as test users in Google Cloud can sign in, and they sign in again every 7 days. Add anyone who needs it to the test users list first, or wait.
2. **Back up the keys.** Copy the whole `.tauri` folder in Red's user folder (the PC update key and the phone key with its password file) somewhere safe, such as a USB stick or a password manager. Releases can't be updated without them.
3. **Make sure the branch is up to date.** If `main` changed since the `switch-over` branch was made, Claude merges `main` into it and runs the checks again.

## On the day

### 1. Red: turn on Google sign-in for the real project

The same steps as for the test project. The Google secret is typed into Supabase's website only, never into the chat.

1. In Google Cloud, open the **Redflow** project under Red's **personal** account, then the *Web application* sign-in client. Under **Authorized redirect URIs**, add `https://cjrbtaixryzlomztxfwf.supabase.co/auth/v1/callback`, and save.
2. In Supabase, open the **Redflow** project (not "Redflow test"). Go to **Authentication → Sign In / Providers → Google**. Turn it on and fill in the client's ID and secret. If the secret can't be seen in Google Cloud any more, add a new secret on the client's page and use that.
3. On the same page, turn **Email** off, so only Google sign-in is possible.
4. Go to **Authentication → URL Configuration**. Under **Redirect URLs**, add `http://127.0.0.1:*/**` (the PC) and `redflow://**` (the phone).

### 2. Claude: set up the real database

1. Apply each file in `supabase/migrations`, in order, to the real project (`cjrbtaixryzlomztxfwf`).
2. Run every check in `supabase/tests`. Each must end with "PASSED". They play made-up people and undo everything they did.
3. Run Supabase's security check. Only the four admin and joining steps may be listed.

### 3. Red: choose the sign-up code

At least 12 characters. Red types it only into Supabase, never into the chat.

1. In the real project, open **SQL Editor** and run this, with the code in place of `YOUR CODE HERE`:

   ```sql
   insert into private.signup_code (code_hash)
   values (extensions.crypt('YOUR CODE HERE', extensions.gen_salt('bf')))
   on conflict (only_one) do update set code_hash = excluded.code_hash, changed_at = now();
   ```

2. Keep the code somewhere safe, such as a password manager. Anyone who joins later needs it.

### 4. Claude: publish 0.8.0, only with Red's yes

1. Merge the `switch-over` branch into `main`.
2. Build, then publish with `node scripts/release.mjs --notes "..." --publish`. The release carries the PC installer and the phone app (`Redflow_0.8.0_android-arm64.apk`).

### 5. Red: sign in and move

1. Let Redflow update (or restart it), then **Sign in with Google** and enter the sign-up code.
2. Claude makes Red the admin of the real project.
3. Redflow offers **Move my data**. Press it. A backup ("Before moving online") is made first.
4. Check that each pair of numbers on the screen matches. If any differ, stop and tell Claude. The file on the computer is never changed, so nothing is lost.
5. Look over the Dashboard, My tasks, Notes and Hours.

### 6. Red: put Redflow on the phone

Only after the numbers matched, so the phone opens on Red's real data.

1. On the phone, open the 0.8.0 release page on GitHub (Claude gives the link) and download `Redflow_0.8.0_android-arm64.apk`.
2. Open the download. Android asks to allow installing from that browser or Files app: allow it once, then tap **Install**. Android may warn that the app is from an unknown developer; that is expected for an app outside the Play Store.
3. Open Redflow, **Sign in with Google** (the same account), and turn on reminders in Settings if wanted.
4. From then on, the phone offers each new version itself ("Redflow X is ready").

## If something goes wrong

- **Before Move is pressed:** nothing has changed for Red's data. Claude can publish a version with accounts off again, and Redflow keeps using the file.
- **After Move:** the file on the computer is untouched and the "Before moving online" backup is kept for good. A Redflow version with accounts off would read the file again, but anything added online since the move would need copying back.
- Daily backups of the online data start the day after the move (that day's daily copy is already made from the file).
