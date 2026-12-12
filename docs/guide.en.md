# Spacewise user guide

> Versión en español: [guide.es.md](guide.es.md). Both versions say the same thing; if they ever differ, the Spanish one wins.

This guide is for people who are not technical. It explains, screen by screen, what Spacewise does and how to use
it without worry. Button and screen names are the ones you see in the English version of the app.

## Contents

1. [What Spacewise is and what it does not do](#1-what-spacewise-is-and-what-it-does-not-do)
2. [Installing](#2-installing)
3. [First scan and the Summary screen](#3-first-scan-and-the-summary-screen)
4. [Explore](#4-explore)
5. [Cleanup](#5-cleanup)
6. [Scheduled cleanup](#6-scheduled-cleanup)
7. [Settings](#7-settings)
8. [Updates](#8-updates)
9. [The command line (spacewise-cli)](#9-the-command-line-spacewise-cli)
10. [Privacy, problems and reports](#10-privacy-problems-and-reports)

## 1. What Spacewise is and what it does not do

Spacewise shows you what is using the space on your drives and helps you free what you do not need: temporary
files, program caches, update downloads and similar things.

What it **does**:

- Measures your drives and shows the result in charts and lists.
- Suggests what can be cleaned, with an explanation of **what you lose** in each case.
- Shows a **preview** before touching anything. Until you confirm, nothing is moved or deleted.

What it **does not** do:

- **It never deletes anything outside its rules.** It only cleans known places, kept in a closed list inside the
  program. Your documents, photos and other personal files are not on that list. System areas appear as "Protected
  area": they are measured only, with no actions.
- **By default, everything goes to the Recycle Bin.** You can recover it from there. Permanent deletion exists only
  for a few safe rules and asks for an extra confirmation (see [Cleanup](#5-cleanup)).
- **It does not use the network,** except to check for a new version (and that can be turned off in Settings).
- The app always runs without administrator rights. Only when you ask for something that needs them does Windows ask
  you first (see [Cleaning with administrator rights](#cleaning-with-administrator-rights)).
- **It does not clean removable drives** (a USB stick, for example): they are scanned and shown, so you can see what
  they hold, but with no clean button. Network drives, CD drives and RAM disks are not scanned.

## 2. Installing

### Before you start

- Spacewise is for **Windows 10 (version 22H2 or later) and Windows 11, 64-bit**.
- It needs **WebView2** (Microsoft's page engine). If it is not installed, the app says so and opens no window.

### Installer

The installer installs Spacewise **for your user only**, in `C:\Users\usuario\AppData\Local\Programs\Spacewise`.
It does not ask for administrator rights and does not let you pick another folder.

While the paid signature is not in place, Windows may show a **SmartScreen** warning ("Windows protected your PC")
when you open the installer. This is normal for a program without a paid signature. To continue, click "More info"
and then "Run anyway". If you prefer to check the download first, the [signing guide](signing.en.md) explains how
to look at its hash (SHA-256).

### Portable version

The portable version is a zip that is not installed. Unzip it into a folder of its own that is empty, and open
`Spacewise.exe`.

**You can put it in any folder**: the Desktop, Downloads, `D:\Tools`, a USB stick. The portable version does not refuse to start because of the permissions of its folder or the drive it sits on. Its `data\` folder gets its own permissions whenever that is possible (on a FAT32 or exFAT drive it is not, so it stays unprotected). What does need NTFS is the drive you **scan**: FAT32 and exFAT drives are listed, marked "Unsupported format", but cannot be scanned.

What is different in the portable version:

- **Scheduled tasks only in a folder of its own on a fixed drive.** With the `portable` file, on a fixed drive (not a
  USB stick or a network drive) and in a folder only your user can write to, the
  [Scheduled cleanup](#6-scheduled-cleanup) section works with the `spacewise-cli.exe` of that folder. If you move the
  folder, those tasks do nothing and Spacewise tells you the next time you open it.
- **It updates itself only when you confirm.** If there is a new version, it tells you. When the release carries the
  signed portable zip, "Download" fetches it, checks its signature and swaps the programs the next time you open
  Spacewise; if the swap fails, the previous programs stay. Otherwise it offers "Open the downloads page".
- **It does not add its folder to the DLL search path:** the program never loads libraries from there. That does not
  remove the need to put it in a folder of your profile.

**Where it keeps its data.** It depends on a **file** called `portable` (no extension) that must be in the same folder
as `Spacewise.exe`:

- **With the `portable` file:** data goes to the `data` folder next to the `.exe`. If `portable` is a folder, or
  `data` cannot be trusted (for example, another user can write in it), the app does not start and says so; it never
  silently switches to the other location.
- **Without it:** data goes to `C:\Users\usuario\AppData\Local\Spacewise`, the same as the installed version.

**How to update the portable version by hand.** Download the new zip from the downloads page, unzip it into a new,
empty folder, copy your `portable` file there and, if you want to keep your data, the `data` folder. When you have
checked the new one works, delete the old folder.

## 3. First scan and the Summary screen

When you open Spacewise you see the list of **Drives** on the left (with how much free space each has) and the
**Summary**, **Explore**, **Cleanup** and **Settings** sections.

1. Pick a drive. If none is picked, the app says "Pick a drive to start."
2. Click **Scan this drive**. You see how much has been read so far and "Largest so far". You can click **Cancel**
   at any time; if you cancel, nothing is saved and the drive's previous saved scan is kept.
3. When it finishes, the Summary shows:
   - **What the drive is used for:** a bar by category (Games, Apps, System, Development, Other, Temporary files
     and caches, Personal files, Cloud, Free and "System and unaccounted"). **View as table** gives the same as a
     table with size and share of the drive.
   - **What can be freed:** the list of recommendations, largest first, each with its risk level (Safe, Review or
     Dangerous), whether it comes back on its own and what you lose.

The scan only reads names and sizes: it does not open your files. Cloud files (OneDrive, for example) that are not
downloaded count as 0 bytes on your drive and are not downloaded.

### Saved scans

When a scan finishes, Spacewise saves it on your computer, one per drive. The next time you open the app, or after
scanning another drive, the Summary of that drive shows **Last scan of** with its date, its bar by category and an
**Explore** button. Only one scan is kept in memory at a time: **Explore** loads that saved scan in place of the one in
memory, which stays saved too.

A saved scan is for looking, not for cleaning: its recommendations are marked "estimated from the scan of" its date,
and **Cleanup** says "These results are from … and may have changed. Scan again to clean" with a **Scan now** button.

### Scan with administrator permissions

The **Scan with administrator permissions** link reads the drive's file index instead of going folder by folder. Windows
asks you first. The result is the same, and it also includes the folders your user cannot read. It is usually faster too.
If the index of a drive cannot be read, Spacewise does the normal scan, which is still the default and asks for nothing.

The next scan with administrator permissions of the same drive reads only what changed since the last one, as long as
Windows still keeps the record of those changes; otherwise it reads the whole index again.

## 4. Explore

**Explore** lets you see, folder by folder, what takes the most room. You need to have scanned the drive first
(otherwise it says "Scan a drive in Summary to explore it"). After closing the app, or after scanning another drive,
Explore offers the drive's saved scan, with its date: click **Explore** to load it. You can go down to any depth, and
**Show in Explorer** still works for the folders that still exist.

- You can change the **Chart type** between **Rings** and **Tiles**.
- Click a block to go into that folder; the **Path** at the top lets you go back.
- Small things are grouped as "Others (N items)" and cannot be opened.
- System areas appear as "Protected area: measured only, no actions."

This is look-only: nothing is deleted from Explore. On a saved scan, Explore does not offer to add anything to the
cleanup.

## 5. Cleanup

The **Cleanup** screen shows the recommendations list and is where you clean.

### Choosing what to clean

At the top you see "Up to … could be freed." Tick what you want to clean (**Choose …**) and below you see how many
you chose and their size. Each recommendation tells you:

- its risk: **Safe**, **Review** or **Dangerous**;
- **What you lose**: one plain sentence about what you will no longer have (for example, the local copy of npm
  packages, which npm downloads again when it needs it);
- how it is cleaned: **To the Recycle Bin**, **Delete** or **Tool command**;
- **Comes back on its own**, when the program recreates it.

Safe recommendations come ticked; risky ones you have to tick on purpose.

### Informational-only rules

Some rules are not cleaned from Spacewise and only inform you: a removable drive, or something dangerous to touch that
has no official tool to clean it. Others are **guide only**: Spacewise runs nothing, it gives
you the official command and a **Copy** button so you paste it yourself in your terminal, if you want. And some have the **Open Settings** button,
which opens the matching Windows Settings page (the app only opens pages from a closed list).

### Cleaning with administrator rights

What belongs to Windows (its temporary files, Windows Update downloads that are already installed, error reports, the
previous installation…) is in a separate group, **Need administrator permissions**, never ticked for you.

1. Tick what you want and click **Clean with administrator permissions**.
2. Spacewise shows the list and asks you to confirm. **None of this goes to the Recycle Bin**: it cannot be undone. The
   most delicate items (hibernation and the Windows component store) also ask you to tick a box, and are done with the official Windows tool.
3. Windows shows its own prompt for `spacewise-helper.exe`, a small program that sits next to the app. While there is no
   paid signature it says "Unknown publisher". If you say no, nothing is done.

When it ends you see the result of each rule. The helper closes by itself when it is done, or after a minute without
work: no service or task is left with administrator rights.

If the Windows prompt makes you type the password of **another** account, the action is not done: the helper only
answers to the account that opened Spacewise.

### Review cleanup

**Review cleanup** opens a screen with one card per selected item: what is lost, how it is cleaned (to the Recycle
Bin, permanently or by the tool itself, in which case you see the **exact command**) and the affected paths. On the
right, the **Will be freed** panel shows the total, how much goes to each destination and how much free space will be
left. You can click **Simulate without deleting** to see what would happen without changing anything, or **Back to
the list** to change the selection. When you agree, click **Clean**. Nothing has been deleted until then.

### Recycle Bin versus permanent deletion

- The normal way is **To the Recycle Bin**. You see "Moved to the Recycle Bin: …". Note: the space is not really
  freed until you empty the Recycle Bin; there is **Empty the Recycle Bin…** for that (it deletes **everything** in
  the Recycle Bin, not only what Spacewise moved).
- If Windows cannot send an item to the Recycle Bin (for example, because it is bigger than the Recycle Bin quota of
  its drive), it is not deleted silently: it stays where it is.
- Only for a few safe rules the box **Delete permanently, skipping the Recycle Bin** appears. If you tick it, the app
  warns you ("deleted for good… cannot be undone") and then **Windows asks for the final confirmation** in a dialog
  that the app cannot click for you.

### External tools and "unknown version"

Some cleanups use an official program (for example npm, pip or uv). Spacewise runs it with fixed arguments, without
going through a shell, and first **verifies** it (signature and version). The preview shows the state:

- **Verified tool:** it runs normally.
- **Unknown version: needs your confirmation:** the program looks genuine but is not a version the app knows. It
  does not run until you click **Approve this tool** (and confirm in the Windows dialog).
- **Untrusted / Not verified:** it never runs. This happens if the signature is not valid, the publisher is not the
  expected one, or the files do not match the known version.

Three cases worth understanding:

- **`cargo-cache` installed with `cargo install`** always shows as "unknown version". This is normal: it is built on
  your machine and has no signature or published hash that Spacewise could know in advance. You decide whether to
  approve it; in scheduled tasks, which run with nobody in front, it is skipped.
- **Corepack shims.** If `pnpm` or `yarn` are wrappers (shims) installed by corepack, Spacewise does not launch
  corepack: it looks for the real package in the corepack cache and verifies that one.
- **"Revocation not checkable".** The signature looks valid, but Spacewise could not check whether the certificate
  was revoked (it only looks at the local Windows cache, without connecting). The result is "unknown version", never
  "verified".

### Operations log

**Show log** lists everything that has been done, with the "original path, to restore from the Recycle Bin".
**Export log…** saves it to a file.

#### Restoring what was sent to the Recycle Bin

What Spacewise moved to the Recycle Bin is restored like any deleted file: open the **Windows Recycle Bin**, find the
item and choose "Restore". If you do not remember where it came from, look at its "original path" in the operations
log. The log is in your data folder (`<data>\operations\`, see
[the command line](#9-the-command-line-spacewise-cli)) and rotates at 10 MB, with at most 5 files. If you already
emptied the Recycle Bin, the item cannot be restored.

## 6. Scheduled cleanup

It is in **Settings**, in the **Scheduled cleanup** section. **Spacewise does not stay open:** Windows runs the
cleanup at the chosen time, only as your user and without administrator rights. It is only in the installed version.

To create one, click **New task** and choose:

- the **Drive**;
- the **Frequency** (**Every day** or **Chosen days**) and the **Time**;
- the **Mode**: **Only scan and notify** (moves nothing) or **Clean** (sends the chosen rules to the Recycle Bin);
- the **Rules**, among the safe ones. You must have scanned the drive first to be able to choose them. Rules that
  use an external tool only run if the tool is verified in that run.

Each task shows its next run ("Next run" in the list). You can **Edit** or **Delete** a task.

**The safety brake.** If a rule is about to move much more than usual, it is skipped. It is tuned with three numbers:
the **times the median** (how many times more than normal), the **minimum in GB** and the **reference runs** (how
many earlier runs define "normal"). A rule is skipped only if **both** things happen: it exceeds that many times its
median and also the minimum. You can turn it off ("Brake off").

**Last result and notices.** Each task shows its "Last run": "Scan done" or "Cleanup done" (with how much could be
freed or was moved to the Recycle Bin), "Did not run", "The task was not valid" or "Failed", with the reason, the
braked rules and the warnings. A result you have not seen is marked **Unseen**, and when you open the app the notice
"Last scheduled run:" appears, which you can remove with **Dismiss notice**.

## 7. Settings

- **Language:** Español or English.
- **Accessibility:** "Use patterns as well as color" adds stripes and dots to the bars, the Explore map and the risk
  badges, so you can tell them apart without relying on color (useful with color blindness).
- **Size shown:** "On disk" (what it really takes) or "Logical" (the sum of each file's bytes).
- **Theme:** System (the default, follows Windows light or dark mode), Light or Dark. It applies right away.
- **Projects and Steam folders:** detected on their own and no longer edited here. If an installed tool (Steam, or
  development tools) cannot be found, **Cleanup** says so on its screen with a **Choose folder** button; if the tool
  is not installed, its rules simply do not appear.
- **Updates:** see [Updates](#8-updates).
- **Saved scans:** how many saved scans there are and how much they take, with **Delete saved scans**. Deleting them
  touches nothing on your drives; the next scan of each drive saves it again.
- **Local data → Delete local data…:** deletes the preferences, the saved scans and the operations log, and the
  settings go back to the defaults. In the installed version it also removes Spacewise's scheduled tasks in Windows;
  in the portable one no task is touched (it creates none). It **does not delete** what you already sent to the
  Recycle Bin and does not uninstall the program. When done, it tells you how many files and folders it removed.

## 8. Updates

In Settings, "Check for updates when the app opens" is on or off as you like, and **Check now** checks right away.
When it is off, the app makes no network request. **Nothing is ever installed without your confirmation:** if there
is a new version you see its "What is new" and choose **Install** or **Not now**. Each update is signed and the app
rejects any that do not match.

The portable version has no automatic install: a notice appears with **Open the downloads page**.

## 9. The command line (spacewise-cli)

`spacewise-cli.exe` is the console version of the engine. It is for people who want to use it from a script or a
PowerShell window; otherwise you can ignore it.

**How to launch it.** It is a `windows`-subsystem program, so from `cmd.exe` or PowerShell it **does not wait or print
reliably**. From a console, launch it like this:

```bat
start /wait spacewise-cli.exe <subcommand>
```

Type `spacewise-cli --help` (or `spacewise-cli <command> --help`) to see the help.

| Command | What it does |
| --- | --- |
| `spacewise-cli scan C:` | Scans a drive or folder, read-only. Writes a JSON report. `--top 10` changes how many large items it lists (20 by default). |
| `spacewise-cli plan C:` | Scans and saves a cleanup plan with the safe candidates. Gives a plan id. |
| `spacewise-cli clean <plan-id>` | Runs that saved plan (to the Recycle Bin). With `--dry-run` it only counts what it would do, touching nothing. |
| `spacewise-cli clean --task <id>` | Runs a scheduled task. This is what Windows launches; you normally do not use it. |
| `spacewise-cli bench <drive>` | Measures a full scan, read-only. **Prints its result as JSON** when attached to the console. |
| `spacewise-cli wait-idle` | Waits until no other `spacewise-cli` is running (`--timeout <seconds>`, 60 by default; `--kill-on-timeout` ends those processes when the deadline passes). The installer uses it. |
| `spacewise-cli tasks remove-all` | Deletes Spacewise's scheduled tasks. The uninstaller uses it. Installed version only: the portable one refuses it. |

Example of a manual cleanup, simulated first:

```powershell
spacewise-cli plan C:
spacewise-cli clean <plan-id> --dry-run
spacewise-cli clean <plan-id>
```

Exit codes: 0 all good, 1 error, 2 wrong use (nothing was touched), 5 another cleanup is running.

`wait-idle` uses different codes: **0** it became free (nothing had to be ended), **3** the deadline passed and the
processes holding it were ended, **4** the deadline passed and it could not be released (the installer aborts the
update with a message).

The CLI problem log is at `<data>\logs\spacewise-cli.log`, where `<data>` is
`C:\Users\usuario\AppData\Local\Spacewise` (installed, or portable without a `portable` file) or the `data` folder
next to the program (portable with a `portable` file). Cleanup
operations are recorded in `<data>\operations\`.

## 10. Privacy, problems and reports

**Privacy.** No telemetry; the only thing that leaves your computer is the update check, and it can be turned off.
Everything else stays on your PC. Details in [Privacy](privacy.en.md).

**Troubleshooting**

- **The antivirus complains or blocks something.** Spacewise moves files and uses an installer without a paid
  signature, and some antivirus programs are wary of that. Check your download's hash with the
  [signing guide](signing.en.md) and, if it matches, add the program folder to your antivirus exceptions.
- **Cloud notices.** OneDrive or other cloud files that are not downloaded count as 0 local bytes, and Spacewise
  neither touches nor downloads them. Freeing space from those files is done from the cloud program itself.
- **The portable version does not start.** It is almost always because it sits in a folder where others can write,
  or on a drive that is not NTFS. Move it to a folder in your profile, such as
  `C:\Users\usuario\Apps\Spacewise`.
- **"Another cleanup is running."** Only one cleanup can run at a time; wait for it to finish.

**Reporting a bug.** Open an issue in [GitHub Issues of `ZahiriNatZuke/spacewise`](https://github.com/ZahiriNatZuke/spacewise/issues).
Say what you were doing, what you expected and what happened, without paths or personal data. If the problem is a
**security** one, do not post it: use GitHub Security Advisories as [SECURITY.md](../SECURITY.md) explains.
