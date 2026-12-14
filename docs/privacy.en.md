# Spacewise Privacy

> Versión en español: [privacy.es.md](privacy.es.md). Both versions say the same thing.

Spacewise is built to run on your machine and not send your data to anyone. This page explains which data the app
touches, where it is stored, and what leaves your machine.

## Summary

- **No telemetry.** The app does not send usage statistics, crash reports or your file paths.
- **Only one network connection:** the update check against GitHub Releases. You can turn it off in Settings; when it
  is off, the app opens no connection at all.
- **Your data stays on your machine**, in a folder of your user profile.
- **You can delete it** from Settings, with «Delete local data».

## What Spacewise stores

Everything is stored in `%LOCALAPPDATA%\Spacewise\` (for example, `C:\Users\user\AppData\Local\Spacewise\`):

| Data | What it is for | Where | How long it is kept |
|---|---|---|---|
| Preferences (including the folders left alone) | Remember your settings and which paths are never proposed for cleaning | `%LOCALAPPDATA%\Spacewise\` | Until you change them or delete the data |
| Saved scans (one per drive) | Show each drive's last scan when the app opens, and explore it without scanning again | `%LOCALAPPDATA%\Spacewise\scans\` | Until the next full scan of that drive, or until deleted |
| Scan history | Chart the used space of each drive over time and say which folders grew | `%LOCALAPPDATA%\Spacewise\history\` (one file per drive) | The last 30 scans per drive, or until deleted |
| Allowed tools | Remember which programs you gave permission to: path, SHA-256 hash and date | `%LOCALAPPDATA%\Spacewise\` | Until you remove the permission or delete the data |
| Operation log | Know what was sent to the Recycle Bin or deleted, so it can be restored | `%LOCALAPPDATA%\Spacewise\` | Until deleted; rotated by size |
| App diagnostics (`spacewise.log`) | Help find errors | `%LOCALAPPDATA%\Spacewise\logs\` | Rotated: 10 MB per file, 5 files |
| CLI diagnostics (`spacewise-cli.log`) | The same, for the command line | `%LOCALAPPDATA%\Spacewise\logs\` | Rotated: 10 MB per file, 5 files |

Notes on this data:

- **The saved scan of each drive keeps the names of its folders and files**, with their sizes, categories and cloud
  attributes, so Summary and Explore can show the last scan after the app is closed. It never keeps what the files
  contain, and it never leaves your machine. It is one compressed file per drive (`<volume serial>.sws`), checked
  with a SHA-256 when it is read: a damaged or altered file is discarded. A cancelled or failed scan leaves the
  previous one untouched.
- **You can delete the saved scans** from Settings, in **Advanced → Saved scans**, which also shows how much space they take.
  "Delete local data" removes them as well.
- **Version 0.2.1 kept a map of large folders** in the app window's storage. Version 0.3.0 deletes it when it starts.
- **The scan history keeps, for each completed scan, the date, the drive's capacity and used space, the bytes per
  category and the size of folders of 1 MiB or more down to three levels below the root**, with their relative path
  (for example `Users\user\Downloads`). It never keeps file names. It is fully validated when read; if it is not
  valid it is not shown and the next scan starts a new one. "Delete local data" removes it.
- **File paths appear in the operation log**, because without them nothing can be restored. That log never leaves
  your machine.
- **Diagnostic logs are sanitized before they are written**: your user name, the computer name and the domain are
  replaced, and anything that looks like a token or a secret is hidden. Even so, review them before you share them.
- **The data does not contain passwords or keys.** If you find one, report it as explained in
  [SECURITY.md](../SECURITY.md).

## Portable version

If the app is in portable mode (a file named `portable` next to the `.exe`), the data goes to a `data\` folder next to
the program instead of `%LOCALAPPDATA%\Spacewise\`. That folder has its own permissions, which limit access to your
user. The portable version starts from any folder; if `data\` cannot be protected (for example on a FAT32 or exFAT USB stick, or when other accounts can write there), it keeps working without that protection and leaves a warning in the log.

## Network connections

The app opens only one connection: the update check. The Google Drive map reads names and sizes from the drive that Google's
program creates on your computer: it downloads none of your files and does not connect on its own. **Open in Google** opens
a page in your browser, and only when you click it.

- It goes to **GitHub Releases** (`github.com` and the domain where GitHub serves the files).
- It runs **at startup**, in the background, if updates are turned on (they are on by default).
- It **sends no identifiers** of the machine or the user.
- **If there is a new version, the app tells you and asks before** downloading or installing anything. It never
  installs without your confirmation.
- A network failure during that check does not show any error that blocks you.

To turn it off: open Settings and disable the update check. With it off, the app makes no network requests.

The WebView2 connections (the engine behind the app window), such as those for SmartScreen or component checks, are
disabled through the app's configuration.

## Permissions

Spacewise works without administrator rights. Only when you ask for a cleanup or a scan that needs them, Windows asks you
and, if you accept, a separate program (`spacewise-helper.exe`) does the work and closes when it ends. It sends nothing
either: it only talks to the app, inside your computer.

## How to delete your data

1. Open **Settings**, go to **Advanced** and click **Delete local data…**.
2. Confirm in the **Delete local data?** dialog with the **Delete** button. The same dialog says what
   happens to the Spacewise scheduled tasks in Windows: the installed version removes them, and the portable one removes
   only those that run that same copy.
3. To remove the app completely, uninstall it from Windows «Apps». Uninstalling also removes your user's scheduled
   tasks.

## What we do not do

- We do not sell or share data.
- We do not upload your files to any service.

## Questions

If something on this page does not match what you see in the app, it is a mistake in the documentation or in the app.
For a security problem, open a private report as described in [SECURITY.md](../SECURITY.md); otherwise, open a normal
issue.
