# History

Below the toolbar, the main window lists your finished entries. A running entry is shown above the list, so it always comes first.

## Order and days

- Entries are sorted by **end time**, newest first.
- They are grouped under day headers ("Today", "Yesterday", then the date) in your computer's time zone. Each header shows that day's total as `h:mm`.
- An entry belongs to the day it **ended**.

## Entries crossing midnight

An entry that ends on a later day shows how many days later, e.g. `23:30 – 01:15 (+1)`. It is listed under the day it ended. Day totals count only the part inside each day: here, 0:30 goes to the first day and 1:15 to the second. The row shows the full duration.

## Rows

Each row shows the start and end time, the duration, the project, client and activity (activity only when the provider has activities), and the description. Fields that are not set stay empty.

Times follow your system's clock format (24-hour or AM/PM). The app reads the format when it starts, so restart it after changing that setting.

## Sync markers

With a provider connected, each row shows:

- **✓ synced**: the provider has the entry as shown.
- **not synced**: a change is still waiting to be sent, was rejected, or was made while another provider was active. Click it to see why, e.g. the provider's error message; a rejected change has a **Retry** button.

In local-only mode, rows have no marker.

## Older entries

The list starts with the last 14 days. Older entries load 14 days at a time when you scroll near the end, or when you press **Show older entries**. New entries from the provider are fetched for each loaded period as it loads ("Loading…"). After three empty periods in a row, the list ends with "No older entries".

After you scroll back to the top, the app drops the oldest periods beyond about 1,000 rows. Scrolling down loads them again.

## Refresh and Start again

**Refresh** (top right of the main window) fetches every loaded period from the provider again, e.g. after you changed something in the provider's web app. The list also refreshes when the window opens and every 5 minutes while it is open.

**Start again** on a row starts a new entry now, with that row's client, project, activity and description.
