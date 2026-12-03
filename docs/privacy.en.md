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
| Preferences | Remember your settings | `%LOCALAPPDATA%\Spacewise\` | Until you change them or delete the data |
| Last scan | Show the result without scanning again | `%LOCALAPPDATA%\Spacewise\` | Until the next scan, or until deleted |
| Operation log | Know what was sent to the Recycle Bin or deleted, so it can be restored | `%LOCALAPPDATA%\Spacewise\` | Until deleted; rotated by size |
| App diagnostics (`spacewise.log`) | Help find errors | `%LOCALAPPDATA%\Spacewise\logs\` | Rotated: 10 MB per file, 5 files |
| CLI diagnostics (`spacewise-cli.log`) | The same, for the command line | `%LOCALAPPDATA%\Spacewise\logs\` | Rotated: 10 MB per file, 5 files |

Notes on this data:

- **File paths appear in the operation log**, because without them nothing can be restored. That log never leaves
  your machine.
- **Diagnostic logs are sanitized before they are written**: your user name, the computer name and the domain are
  replaced, and anything that looks like a token or a secret is hidden. Even so, review them before you share them.
- **The data does not contain passwords or keys.** If you find one, report it as explained in
  [SECURITY.md](../SECURITY.md).

## Portable version

If the app is in portable mode (a file named `portable` next to the `.exe`), the data goes to a `data\` folder next to
the program instead of `%LOCALAPPDATA%\Spacewise\`. That folder has its own permissions, which limit access to your
user. The folder of the program must not be writable by other users: if it is, the app refuses to start in portable
mode. Put it inside your user profile (for example `C:\Users\user\Spacewise`), not in the root of a drive or in a
shared folder.

## Network connections

The app opens only one connection: the update check.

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

Spacewise does not need administrator rights. Some areas of the system can only be read with administrator rights;
in that case the app shows them as information and does not try to get around the permission.

## How to delete your data

1. Open **Settings** and choose **Delete local data**.
2. Confirm the dialog. If you have active Spacewise scheduled tasks, the same dialog tells you they will be deleted
   too: those are the tasks in the Task Scheduler of your user account (folder `\Spacewise\<SID>\`).
3. To remove the app completely, uninstall it from Windows «Apps». Uninstalling also removes your user's scheduled
   tasks.

<!-- TODO(T36): pendiente de la UI: confirmar el texto exacto del diálogo y la ruta de Ajustes cuando T28-T33 estén hechas -->

## What we do not do

- We do not sell or share data.
- We do not upload your files to any service.

## Questions

If something on this page does not match what you see in the app, it is a mistake in the documentation or in the app.
For a security problem, open a private report as described in [SECURITY.md](../SECURITY.md); otherwise, open a normal
issue.
