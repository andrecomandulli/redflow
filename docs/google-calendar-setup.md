# Connect Google Calendar

You do this once. It takes about 10 minutes and is free. You do not need to add a payment card.

Google only lets an app into your calendar if the app is registered. These steps register your own copy, so nobody else is involved. Google moves its buttons around now and then, so a label may differ slightly.

Use the same Google account as your calendar.

If you already did this under the old name, Task Dashboard, it keeps working. To show the new name on Google's sign-in page, change the App name on https://console.cloud.google.com/auth/branding

## 1. Create a project

1. Open https://console.cloud.google.com/projectcreate
2. Name it `Redflow` and click **Create**.
3. Check that `Redflow` is the project selected at the top of the page. Check this again on each page below.

## 2. Turn on the calendar

1. Open https://console.cloud.google.com/apis/library/calendar-json.googleapis.com
2. Click **Enable**.

## 3. Describe the app

1. Open https://console.cloud.google.com/auth/branding and click **Get started**.
2. App name: `Redflow`. Support email: yours. Click **Next**.
3. Audience: **External**. Click **Next**.
4. Contact email: yours. Click **Next**.
5. Agree to the policy, click **Continue**, then **Create**.

## 4. Publish it

Do not skip this. Without it, Google signs you out every 7 days.

1. Open https://console.cloud.google.com/auth/audience
2. Click **Publish app** and confirm. The status changes to **In production**.

"Publish" does not share your calendar or put the app in a store. If Google suggests verification, you can ignore it for personal use.

## 5. Get the client ID and secret

1. Open https://console.cloud.google.com/auth/clients and click **Create client**.
2. Application type: **Desktop app**. Name: `Redflow`. Click **Create**.
3. Keep the window with the **client ID** and **client secret** open until step 6 is done. Google may not show the secret again. If you lose it, create another client.

Do not paste the secret into a chat, an email or a project file.

## 6. Sign in from the app

1. In Redflow, open **Settings**.
2. Paste the client ID and the client secret, and click **Sign in with Google**.
3. Your browser opens. Choose your account.
4. Google may say it hasn't verified this app. That is expected, because the app is your own. Check that it names `Redflow`, then click **Advanced** and **Go to Redflow**.
5. Tick **both** calendar boxes and continue.
6. Go back to the app. Your calendars are listed in Settings, and you choose which ones to show.

## 7. On your phone (once)

Google lets phone apps in only if the phone app is registered too. It takes 5 minutes and uses the same project, so do it in the account where you did steps 1 to 6.

1. Open https://console.cloud.google.com/auth/clients and check that `Redflow` is the project selected at the top.
2. Click **Create client**.
3. Application type: **Android**. Name: `Redflow phone`.
4. Package name: `com.taskdashboard.desktop`
5. SHA-1 certificate fingerprint: `37:BE:DE:B9:62:27:9D:FE:F6:A8:90:C9:EF:E0:3D:E3:50:A0:3E:A7`
   This identifies Redflow's own phone app, so no other app can pretend to be it. It is not a secret.
6. Click **Create**. There is no secret to copy this time.
7. On the phone, open Redflow, then **Settings**, then **Connect Google Calendar**.
8. Google shows the accounts on the phone. Pick the one with your calendar. If it isn't listed, choose **Add another account** and sign in to it there, in Google's own screen.
9. Google may say it hasn't verified this app, as in step 6. Check that it names `Redflow`, then continue, and allow Redflow to see your calendars and events.

The phone only *reads* your calendar: it shows events on Home and on the Calendar screen, and can remind you before them (Settings, Reminders). To add or change events, use Google Calendar or Redflow on your PC.

## Good to know

- The secret and the sign-in are kept in your computer's password store, not in the project or the task database.
- A copy of your events, from a month back to a year ahead, is kept on this computer so you can see them offline. Changing events needs the internet.
- Changes you make in the app are made in Google Calendar too. Deleting an event in the app deletes it in Google.
- For an event that repeats, only the day you pick is changed.
- **Disconnect** in Settings removes the events and the sign-in from this computer. Nothing is deleted in Google.

## If something goes wrong

| What you see | What to do |
|---|---|
| Google says access is blocked, or the app is being tested | Do step 4 |
| The app says the ID or secret is wrong | Copy both again from step 5, without spaces |
| The app says a permission is missing | Sign in again and tick both boxes |
| Google says the Calendar API is not enabled | Do step 2 with the right project selected, and wait a few minutes |
| You are signed out every week | Do step 4, then sign in again |
| The phone says Google doesn't recognize this Redflow | Do step 7, checking the package name and fingerprint, and wait a few minutes |
| The phone asks you to connect again | Tap **Connect Google Calendar** in Settings. This happens if you removed Redflow's access in your Google account |
