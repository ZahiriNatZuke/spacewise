# Spacewise

Spacewise is a disk analyzer and cleaner for Windows. It shows what is using your disk space, finds caches and
leftovers that can be recovered safely, and removes them with clear confirmations. It is free and open source under
the MIT license.

> Versión en español: [README.es.md](README.es.md)

![Spacewise Summary after scanning drive C: a bar splits the used space into games, apps, system, other and personal files, and below it says how much can be recovered and what the Recycle Bin takes](docs/screenshot.en.png)

Built with Tauri 2, Rust and React.

## What it does

- **Scans fixed, removable and network drives** and shows where the space goes, with a bar by category and a map of
  folders. A fixed drive needs NTFS to be scanned.
- **Is careful outside fixed drives.** Network drives are scanned, never cleaned. A removable or USB drive is only
  cleaned if it is NTFS with its Recycle Bin on: files only, always to the Recycle Bin, after a separate confirmation.
- **Finds recoverable space** with a rule list, and separates what comes back by itself from what is worth checking
  first. You can see the files of each cleanup before you confirm.
- **Tells you the space you really gained**, measured on the drive, and what the Recycle Bin still holds.
- **Sends what it removes itself to the Recycle Bin by default**, so you can restore it. What external tools (npm,
  pnpm…) and administrator cleanups remove does not go there and cannot be recovered; the app says so before you confirm.
- **Offers permanent deletion only for a few safe cleanups**, after two confirmations (see the guide).
- **Protects sensitive folders**: protected areas are measured and shown with a padlock, but never offer actions.
- **Sends no telemetry.** It only connects to check for updates, which you can turn off, and to send an error report if
  you allow it.
- **Explains itself.** A guided tour on example data goes through each feature click by click, and the whole guide is in
  the app, offline.
- **Speaks English, Spanish, Brazilian Portuguese, French and Italian.**
- **Works without administrator rights.** Windows' own leftovers need admin rights: they are cleaned only when
  you ask, through a separate helper and after the Windows prompt.
- **Comes as an installer or as a portable zip** that keeps its data next to the program.

## How it looks

![Explore: the drive as tiles of folders colored by category, with a panel next to it about the chosen folder](docs/screenshot-explore.en.png)

![Cleanup: the cleanups in groups, with what happens if you do each one and its size](docs/screenshot-cleanup.en.png)

![History: a chart with every cleanup and, in the open one, a bar for each thing cleaned](docs/screenshot-history.en.png)

The screenshots use sample data.

## Documentation

- User guide: [English](docs/guide.en.md), [Español](docs/guide.es.md), [Português](docs/guide.pt.md),
  [Français](docs/guide.fr.md), [Italiano](docs/guide.it.md). It is also inside the app: the `?` button or F1
- [Security policy](SECURITY.md) and [how to report a vulnerability](SECURITY.md#reporting-a-vulnerability)
- [Privacy](docs/privacy.en.md) (what data is stored and what leaves your machine)
- [Signing and checking downloads](docs/signing.en.md)
- [Threat model](docs/security/threat-model.md)
- [Rules format](docs/rules/README.md)

## Download

Get the latest version from the [Releases page](https://github.com/ZahiriNatZuke/spacewise/releases/latest).

- **Installer** (`Spacewise_<version>_x64-setup.exe`): installs the app per user, in the fixed folder
  `%LOCALAPPDATA%\Programs\Spacewise`, without administrator rights. There is no page to choose another folder. It
  keeps itself up to date (you confirm each update) and can schedule cleanups.
- **Portable** (`Spacewise-<version>-portable-x64.zip`): unzip it into a folder of your own that is empty and open
  `Spacewise.exe`. To keep all its data next to the program, create an empty file named `portable` (no extension)
  next to `Spacewise.exe` before opening it. With the `portable` file and on a fixed drive it can schedule tasks with its own CLI, and it can download and apply a signed update after you confirm. The portable version works from any folder.

**Check your download.** Each release has a `SHA256SUMS` file. In PowerShell, compute the hash and compare it with
the matching line:

```powershell
Get-FileHash -Algorithm SHA256 .\Spacewise_<version>_x64-setup.exe
```

If they do not match, do not run the file. More details are in [the signing guide](docs/signing.en.md).

**Windows SmartScreen.** The installer has no Authenticode signature yet, so Windows may show a warning when you run
it (the portable zip is unsigned in the same way). To run it anyway, after checking the SHA-256 above, choose
"More info" and then "Run anyway"; for the zip, unzip it and open `Spacewise.exe` the same way. The signing guide explains
why and how to verify the file.

**Requirements:** Windows 10 22H2 or Windows 11, 64-bit (x64). The changes in each version are in the
[changelog](CHANGELOG.md).

## Status

Spacewise is at version 0.8.1. The [user guide](docs/guide.en.md) describes the app as it
is today.

## Contributing and security

Security problems: report them privately, as described in [SECURITY.md](SECURITY.md). Please do not open a public
issue for them.

## License

MIT. See [LICENSE](LICENSE).
