# Spacewise

Spacewise is a disk analyzer and cleaner for Windows. It shows what is using your disk space, finds caches and
leftovers that can be recovered safely, and removes them with clear confirmations. It is free and open source under
the MIT license.

> Versión en español: [README.es.md](README.es.md)

![Spacewise Summary after scanning drive C: a bar splits the used space into games, apps, system, other and personal files, and below it a table lists what can be recovered, with size, risk and whether it comes back](docs/screenshot.en.png)

Built with Tauri 2, Rust and React.

## What it does

- **Scans fixed disks** (C: first) and shows where the space goes, with a size bar per folder.
- **Shows removable and USB drives** so you can see what they hold. Spacewise never cleans them.
- **Finds recoverable space** with a rule list. Each candidate has a size, an explanation, and a risk level.
- **Sends deletions to the Recycle Bin by default**, so you can restore them.
- **Deletes permanently only in a few cases**, and only after two confirmations (see the guide).
- **Protects sensitive folders**: protected areas are measured and shown with a padlock, but never offer actions.
- **Sends no telemetry.** The only network request is the update check, which you can turn off.
- **Works without administrator rights.** Windows' own leftovers need admin rights: they are cleaned only when
  you ask, through a separate helper and after the Windows prompt.
- **Comes as an installer or as a portable zip** that keeps its data next to the program.

## Documentation

- [User guide (English)](docs/guide.en.md)
- [Security policy](SECURITY.md) and [how to report a vulnerability](SECURITY.md#reporting-a-vulnerability)
- [Privacy](docs/privacy.en.md) (what data is stored and what leaves your machine)
- [Signing and checking downloads](docs/signing.en.md)
- [Threat model](docs/security/threat-model.md)
- [Rules format](docs/rules/README.md)

## Download

Get the latest version from the [Releases page](https://github.com/ZahiriNatZuke/spacewise/releases/latest).

- **Installer** (`Spacewise-<version>-setup-x64.exe`): installs the app per user, in the fixed folder
  `%LOCALAPPDATA%\Programs\Spacewise`, without administrator rights. There is no page to choose another folder. It
  keeps itself up to date (you confirm each update) and can schedule cleanups.
- **Portable** (`Spacewise-<version>-portable-x64.zip`): unzip it into a folder of your own that is empty and open
  `Spacewise.exe`. To keep all its data next to the program, create an empty file named `portable` (no extension)
  next to `Spacewise.exe` before opening it. With the `portable` file and on a fixed drive it can schedule tasks with its own CLI, and it can download and apply a signed update after you confirm. The portable version works from any folder; only NTFS drives are scanned.

**Check your download.** Each release has a `SHA256SUMS` file. In PowerShell, compute the hash and compare it with
the matching line:

```powershell
Get-FileHash -Algorithm SHA256 .\Spacewise-<version>-setup-x64.exe
```

If they do not match, do not run the file. More details are in [the signing guide](docs/signing.en.md).

**Windows SmartScreen.** The installer has no Authenticode signature yet, so Windows may show a warning when you run
it (the portable zip is unsigned in the same way). To run it anyway, after checking the SHA-256 above, choose
"More info" and then "Run anyway"; for the zip, unzip it and open `Spacewise.exe` the same way. The signing guide explains
why and how to verify the file.

**Requirements:** Windows 10 22H2 or Windows 11, 64-bit (x64). The changes in each version are in the
[changelog](CHANGELOG.md).

## Status

Spacewise is at version 0.1.0, the first public release. The [user guide](docs/guide.en.md) describes the app as it
is today.

## Contributing and security

Security problems: report them privately, as described in [SECURITY.md](SECURITY.md). Please do not open a public
issue for them.

## License

MIT. See [LICENSE](LICENSE).
