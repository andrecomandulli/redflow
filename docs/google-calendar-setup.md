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
