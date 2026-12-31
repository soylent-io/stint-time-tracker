# History

Below its top row, the main window lists your finished entries. A running entry is shown in the top row, above the list.

## Order and days

- Entries are sorted by **end time**, newest first.
- They are grouped under day headers ("Today", "Yesterday", then the date) in your computer's time zone. Each header shows that day's total as `HH:MM:SS`.
- Totals include the running entry, so the one beside **Today** is the time you worked today so far and grows while an entry runs. A running break counts as break time, not as work.
- An entry belongs to the day it **ended**.
- Every day an entry covers has a header, also a day on which no entry ended (the start day of an overnight entry): that header shows the day's total and no rows.

## This month

**This month** in the tray / menu bar menu (without a tray icon and on phones: at the bottom of the main window) opens a small window about the current calendar month. It updates every second while an entry runs:

- **Total**: all time tracked this month, including the running entry. Breaks are left out.
- **Days with tracked time**: how many days of the month have work time.

An entry that crosses the start of the month counts only from midnight, and days after today do not count yet. The numbers cover the whole month, however much of the history is loaded. While older entries are still being fetched from the provider, or could not be fetched, the window says so, because the total may be too low.

### Experimental: today's goal

This may change or go away. To switch it on, quit Stint and set this in [`settings.toml`](troubleshooting.md#settings), then start Stint again:

```toml
[experimental]
this_month_goal = true
work_day_hours = 8
```

The window then also shows:

- **Full working days**: the total divided by the length of a working day, rounded down. It comes from the sum, not from the calendar.
- **Today's goal**: how much work today brings the month to full working days. It stays the same until midnight. With 8-hour days:
  - 41:20 before today is 1:20 over 5 days, so the goal is 6:40;
  - 39:20 before today is 0:40 short of 5 days, so the goal is 8:40.
- **Today: done**: the work time since midnight, the same as beside **Today** in the history.
- **Today: left**: how much is missing until the goal; 00:00:00 once it is reached.
- **Today: over**: the time beyond the goal, shown only once there is some. It makes tomorrow's goal smaller.

`work_day_hours` is the length of a working day, up to 24 hours; for 7 hours 30 minutes write `7.5`. With the goal on, Settings → **Working day** changes it too.

The goal uses only the month's total, not a calendar: it compares the time before today with the nearest whole number of working days. So it does not know about days off or skipped days, and when more than half a working day has added up over or short, it takes it for the opposite. Each month starts from zero.

## Entries crossing midnight

An entry that ends on a later day shows how many days later, e.g. `23:30 – 01:15 (+1)`. It is listed under the day it ended. Day totals count only the part inside each day: here, 00:30:00 goes to the first day and 01:15:00 to the second, also when nothing else was tracked on the first day. Breaks crossing midnight are split the same way, and days with a daylight-saving change count their real length (23 or 25 hours). The row shows the full duration.

## Rows

Each row shows, from the left, the sync mark, the start and end time with the duration (`HH:MM:SS`), the client, project and activity as "Acme / Website · Design" (activity only when the provider has activities), and the description. Fields that are not set stay empty.

Client, project and activity stay on one line; a long label is cut off at the row's width, and hovering it shows the full text. When the provider gives the project a color (Clockify, Toggl, solidtime, Kimai), the label is drawn on that color, else on the client's color (Kimai); the text is black or white, whichever reads better on it. Jibble and local-only entries have no colors.

Click a value of a row (a time, the client/project label or the description) to edit it in place (see [Editing](editing.md)); the value is highlighted while the pointer is over it. The row's own icons act on their own; hover one for its name: **Start again** (round arrow) and **Delete** (trash bin).

The scrollbar sits beside the rows, so it never covers their icons.

Times follow your system's clock format (24-hour or AM/PM). The app reads the format when it starts, so restart it after changing that setting.

## Sync markers

With a provider connected, each row shows:

- **Synced** (blue checkmark): the provider has the entry as shown.
- **Not synced** (gray cross in a circle): a change is still waiting to be sent, was rejected, or was made while another provider was active. Click it to see why, e.g. the provider's error message; a rejected change has a **Retry** button.

In local-only mode, rows have no marker.

## Older entries

The list starts with the last 14 days. Older entries load 14 days at a time when you scroll near the end, or when you press **Show older entries**. New entries from the provider are fetched for each loaded period as it loads ("Loading…"). After three empty periods in a row, the list ends with "No older entries".

After you scroll back to the top, the app drops the oldest periods beyond about 1,000 rows. Scrolling down loads them again.

## Refresh and Start again

**Refresh** (the reload icon at the far left of the top row) fetches every loaded period and the catalog from the provider again, e.g. after you changed something in the provider's web app. The status at the bottom shows "Checking…" meanwhile. The list also refreshes when the window opens and every 5 minutes while it is open.

**Start again** on a row starts a new entry now, with that row's client, project, activity and description.
