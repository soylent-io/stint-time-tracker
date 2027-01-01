# Install

Downloads are on the [Releases](https://github.com/soylent-io/stint-time-tracker/releases) page. The iOS app comes through TestFlight. File names follow `stint_<version>_<os>_<arch>[-unsigned].<ext>`. An `-unsigned` file was built without code-signing credentials: it works, but the OS warns before the first launch (see below).

To check a download, put it next to `SHA256SUMS` from the same release:

```bash
sha256sum -c SHA256SUMS --ignore-missing
```

On macOS use `shasum -a 256 -c SHA256SUMS --ignore-missing`. On Windows, compare the output of `Get-FileHash <file>` with the line in `SHA256SUMS`.

Settings and logs live in your user data folders and are kept on uninstall, except on phones and tablets (see `docs/troubleshooting.md`).

## macOS (12 or later)

1. Download `stint_<version>_macos_arm64.dmg` (Apple silicon) or `…_macos_x86_64.dmg` (Intel).
2. Open the `.dmg` and drag **Stint - Time Tracker** onto **Applications**.
3. Start it from Applications or Launchpad. From then on it [updates itself](updates.md).

**Unsigned build (`-unsigned.dmg`, only for release candidates):** macOS blocks the first launch ("cannot be opened because Apple cannot check it for malicious software"). In Finder, right-click (or Control-click) the app in Applications, choose **Open**, then **Open** again. On macOS 15 and later, if there is no Open button: try to open the app once, then go to **System Settings → Privacy & Security**, click **Open Anyway** next to the message about Stint, and confirm. This is needed only once.

**Check the signature (optional):** files without `-unsigned` are signed and notarized by Apple, and so is the app, which also starts offline. In Terminal:

```bash
spctl -a -vv "/Applications/Stint - Time Tracker.app"
```

It prints `accepted`, `source=Notarized Developer ID` and, at the end of the `origin` line, the developer's Team ID in brackets. An unsigned build is `rejected`.

```bash
codesign -dv "/Applications/Stint - Time Tracker.app"
```

It shows the same Team ID as `TeamIdentifier`; an unsigned build has `Signature=adhoc`. The Team ID is the same in every version.

**Uninstall:** quit the app and move it from Applications to the Trash.

## Windows (10/11, x64)

1. Download `stint_<version>_windows_x86_64.msi`.
2. Run it. It installs for your user only, to `%LOCALAPPDATA%\Programs\Stint`, and needs no administrator rights.
3. Start **Stint - Time Tracker** from the Start menu.

Stint [updates itself](updates.md). A newer `.msi` also replaces the installed version; Installed apps keeps one entry.

**Unsigned build (`-unsigned.msi`):** Microsoft Defender SmartScreen shows "Windows protected your PC". Click **More info**, then **Run anyway**.

**Uninstall:** Settings → Apps → Installed apps → Stint - Time Tracker → Uninstall.

## iPhone and iPad (iOS 15 or later)

For invited testers:

1. Install [TestFlight](https://apps.apple.com/app/testflight/id899247664) from the App Store.
2. Open the invitation e-mail or link on the device and tap **Accept**, then **Install**.

TestFlight installs newer versions and keeps your data. A TestFlight build runs for 90 days.

**Uninstall:** hold the icon, **Remove App → Delete App**. This deletes settings and entries on the device.

## Android (8.0 or later)

1. Download `stint_<version>_android_universal.apk` on the phone and open it.
2. The first time, Android asks to allow the browser or file app to install unknown apps: allow it and go back.
3. Tap **Install**. Play Protect may offer to scan the app first.

To update, open the newer APK; your data stays. Android refuses an older version than the installed one.

A `-debug-signed.apk` is for tests only: a later release cannot update it.

**Uninstall:** hold the icon, **App info → Uninstall**. This deletes settings and entries on the phone.

## Linux (x86_64)

Debian 12+, Ubuntu 22.04+ and derivatives:

```bash
sudo apt install ./stint_<version>_linux_x86_64.deb
```

Fedora 40+ (openSUSE: best effort, package names may differ):

```bash
sudo dnf install ./stint_<version>_linux_x86_64.rpm
```

The package installs `/usr/bin/stint`, the desktop entry (**Stint - Time Tracker** in the application launcher), icons and AppStream metadata, and pulls in the runtime libraries.

Remove it with `sudo apt remove stint` or `sudo dnf remove stint`.

Stint tells you about [new versions](updates.md); install them the same way.

Packages are not signed yet; they will be once there is a package repository.
