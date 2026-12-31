# Accounts, local-only mode and syncing

Stint keeps every time entry on your computer first. An **account** connects
Stint to a time-tracking service (a *provider*, e.g. Jibble), so entries are
also recorded there. Without an account, Stint runs in **local-only** mode.

## First launch

On the first launch with no account, a welcome dialog offers:

- **Account** — a drop-down with **Local** (use local-only mode) and **Add
  new…**, which shows the **Provider** drop-down of the available providers,
  sorted by name (see below).

The dialog appears only once: choosing either option, or closing the dialog,
counts as an answer. Everything it offers stays available under
**Settings → Accounts**.

## Connecting a provider

The same steps run in the welcome dialog and in the dialog that **Settings →
Accounts → Account → Add new…** opens (**Cancel** closes it):

1. **Choose the provider** in the **Provider** drop-down (e.g. "Jibble").
2. **Create credentials.** The dialog lists the provider's steps and a link to
   the page where credentials (e.g. an API client ID and secret) are created.
3. **Enter the credentials** and press **Verify**. Stint asks the provider who
   they belong to. Nothing is saved yet.
   - Rejected credentials show the provider's message; fix them and verify
     again, or press **Back** to return to the choices.
   - If the provider cannot be reached, the dialog says so and offers **Retry**.
4. **Connected as** shows your name and organization. Pick the **default sync
   mode** when the provider offers more than one, and read any policy warnings
   (e.g. organization rules that block API time entries).
5. **Finish** saves the account and makes it current. From the welcome dialog,
   finishing opens the main window with the Start dialog.

Secrets (API keys, client secrets, tokens) are stored only in the operating
system's credential store: Keychain on macOS and iOS, Windows Credential
Manager, the Secret Service on Linux (GNOME Keyring, KWallet), or a file
encrypted with a key of the Android Keystore. They never appear in Stint's
settings file, database or logs, and phone backups leave them out. On Linux without a Secret Service the
account cannot be added and Stint names the missing service.

## Settings → Accounts

- **Account** — a drop-down with **Local**, your accounts (provider, person
  and organization; ⚠ when one needs attention) and **Add new…**. Choosing an
  account makes it current: Stint syncs with it from now on. Refused while an
  entry runs: stop it first. **Add new…** connects another account, which
  becomes current.
- **Remove** — right of the selector, for the selected account (not for
  Local). Asks first and says how many unsynced changes would be lost.
  Removing deletes the account's secret, cached catalog, sync status and
  queued changes. Your entries stay on this computer.
- With an account selected:
  - **Default sync mode** — when the provider offers several.
  - **⚠ Needs attention** — the provider rejected the credentials, or they are
    missing (e.g. after restoring a phone backup); syncing for the account is
    paused. **Enter new credentials** repeats the connection
    steps for that account.

  The account's clients, projects and activities reload when it becomes
  current, with **Refresh** in the main window and every hour; archived items
  are not offered.
- With **Local** selected, the **Local catalog** section has a **Client**
  drop-down with **Manage**: rename the client, or delete it (Stint says how
  many projects go with it and how many time entries have it). **Add new…** at
  the end of the drop-down adds a client. Below, **Projects** lists the
  client's projects: click a name to rename it (Enter saves, Escape keeps the
  old name), the bin icon deletes one after asking (with its number of time
  entries), and the last line with **Add project** adds one. Time entries keep
  the names they were saved with.

## Which provider syncs

Only the **current** account syncs, live and without prompts. Each entry keeps a
separate sync status per provider; the history shows only the current one:
**synced** or **not synced** (nothing in local-only mode). Hover or select a
not-synced entry to see the provider's error and retry it.

When you edit or delete an entry, the change goes to the current provider.
Other providers that have the entry remember that it is *outdated* or *pending
delete* and receive the change when they become current again.

The provider wins: when you create, stop, change or delete an entry in Stint
on another device or in the provider's own app, Stint takes that over on the
next sync. Only a change made in this Stint that is not sent yet (e.g. while
offline) is kept and sent. Corrections made by someone else (e.g. a manager)
and entries in approved or locked periods win even over such a change.

## Catch-up sync ("Sync N entries to <provider>?")

When an account becomes current (connected, logged in again, or made current)
and it is missing entries, has outdated ones or pending deletes, Stint asks
once:

> Sync 40 entries to Jibble?

- **Sync** sends them: new entries oldest first, then updates and deletes.
- **Not now** sends nothing; the footer of the main window then shows
  "40 entries not in Jibble" until they are sent. Click it to get the question
  again; it also returns on the next switch.
- **Details** shows how many are new, updated and deleted, and lists new entries
  whose client, project or activity name the provider does not have (matched by
  name, ignoring case). They are sent without those fields unless you untick
  **Include entries with unmatched names**; excluded entries stay unsynced for
  that provider.

No question appears when the provider already has everything.

## Connection status

The status bar at the bottom of the main window shows the current account's connection, always as
an icon and text:

| Status | Meaning |
|---|---|
| ⌂ Local only | No account is current; nothing is sent anywhere. |
| … Checking… | Stint is checking the connection (e.g. the window opened after a while). |
| ✓ Online | The last request succeeded and nothing is waiting. |
| ↻ Syncing · 3 changes pending | Changes are being sent. |
| ⚠ Offline since 10:42 · 3 changes waiting | Two requests in a row (or a request and a check) failed at the network level. Stint checks every 30 seconds and right after a network change (and, once idle detection lands, after wake or unlock), and sends the waiting changes once the provider answers. |
| ✖ Jibble error: … | The provider answered with an error (e.g. maintenance). This is not "offline". |
| ✖ Jibble rejected the credentials: … | The account needs attention. |

Click the status while Offline or on a provider error to **retry now**. On
rejected credentials, clicking opens the account settings.
