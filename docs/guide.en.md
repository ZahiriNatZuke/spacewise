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
  program. Your documents and photos are not on that list (in Downloads it can only suggest installers, for you to check).
  System areas show as protected, with a padlock: they are measured only. Only if you ask for it (duplicates or expert
  mode) does anything else go to the Recycle Bin.
- **What Spacewise cleans itself goes to the Recycle Bin,** and you can recover it from there. What external tools
  (npm, pnpm…) and administrator cleanups remove does not go there and **cannot be recovered**; the app says so before
  you confirm. Permanent deletion of the rest is optional, only for a few safe rules, and asks for an extra confirmation
  (see [Cleanup](#5-cleanup)).
- **It does not use the network,** except to check for a new version (and that can be turned off in Settings) and, only
  if you allow it, to send error reports.
- The app always runs without administrator rights. Only when you ask for something that needs them does Windows ask
  you first (see [Cleaning as administrator](#cleaning-as-administrator)).
- **It does not clean network drives,** although it scans them. **On removable drives** (a USB stick, for example) it only
  cleans if the drive is NTFS with its Recycle Bin on: only files, always to the Recycle Bin, after a separate
  confirmation that names the drive; nothing comes ticked, and tool and administrator cleanups do not act there. Other
  removable drives are scanned but not cleaned. CD drives and RAM disks are not scanned.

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

**You can put it in any folder**: the Desktop, Downloads, `D:\Tools`, a USB stick. The portable version does not refuse to start because of the permissions of its folder or the drive it sits on. Its `data\` folder gets its own permissions whenever that is possible (on a FAT32 or exFAT drive it is not, so it stays unprotected). What does need NTFS is the fixed drive you **scan**: a fixed drive in FAT32 or exFAT is listed, marked "Unsupported format". USB sticks and removable drives are scanned in any format, but the administrator scan only exists on NTFS.

What is different in the portable version:

- **Scheduled tasks only in a folder of its own on a fixed drive.** With the `portable` file, on a fixed drive (not a
  USB stick or a network drive) and in a folder only your user can write to, the
  [Scheduled cleanup](#6-scheduled-cleanup) section works with the `spacewise-cli.exe` of that folder. If you move the
  folder, those tasks do nothing and Spacewise tells you the next time you open it.
- **It updates itself only when you confirm.** If there is a new version, it tells you. When the release carries the
  signed portable zip, "Download" fetches it, checks its signature and swaps the programs the next time you open
  Spacewise; if the swap fails, the previous programs stay. Otherwise it offers "Open the downloads page".
- **It does not add its folder to the DLL search path:** the program never loads libraries from there.

**Where it keeps its data.** It depends on a **file** called `portable` (no extension) that must be in the same folder
as `Spacewise.exe`:

- **With the `portable` file:** data goes to the `data` folder next to the `.exe`. If it cannot write there, or `data` is a
  link or a file, the app does not start and says so; it never silently switches to the other location.
- **Without it:** data goes to `C:\Users\usuario\AppData\Local\Spacewise`, the same as the installed version.

**How to update the portable version by hand.** Download the new zip from the downloads page, unzip it into a new,
empty folder, copy your `portable` file there and, if you want to keep your data, the `data` folder. When you have
checked the new one works, delete the old folder.

## 3. First scan and the Summary screen

When you open Spacewise you see the list of **Drives** on the left (with how much free space each has), the **Cloud** if
you use Google Drive for desktop, and the **Summary**, **Explore**, **Cleanup**, **Duplicates**, **History**, **Settings** and
**About** sections. With the keyboard, Alt and a number from 1 to 7 opens each one.

The first time, the welcome lets you scan right away, **Take the tour** or **Read the guide**. The tour shows you each
feature click by click, with an example drive: it does not read or touch yours. This guide is also inside the app,
offline: click **?** at the top right, or press F1, and it opens at the topic of the screen you are on. From there you can
search, repeat the tour or take only the one of a topic.

The window remembers its size and its place. If that display is no longer connected, it opens centered on the main one.

1. Pick a drive.
2. Click **Scan now**. You see how much has been read and "Largest so far". You can click **Cancel scan** at any time; if
   you cancel, nothing is saved and the drive's previous scan is kept.
3. When it finishes, the Summary shows:
   - **What the drive is used for:** a bar by category (Games, Apps, System, Development, Other, Temporary files and
     caches, Personal files, Cloud, "System and unaccounted" and Free). **View as table** gives the same as a table with
     size and share of the drive.
   - **How much could be freed:** one sentence with what comes back by itself and another with what is worth checking
     first. **Choose what to clean** takes you to [Cleanup](#5-cleanup).
   - **In the Recycle Bin:** what the Recycle Bin of that drive takes, with **Empty the Recycle Bin…**.
   - **What has changed:** the folders that grew most (in red, with a plus) or shrank most (in green, with a minus) since
     the scan before. Click one to see it on the map. It appears from the second scan of the drive on.

The scan only reads names and sizes: it does not open your files. Cloud files (OneDrive, for example) that are not
downloaded count as 0 bytes on your drive and are not downloaded.

A size with **up to** in front is a maximum: part of it is decided by the tool that cleans (npm, pnpm, Windows…) and
cannot be known beforehand.

### Differences with Windows

The sum of what was scanned almost never matches, to the byte, what Windows says is used, and that is normal:

- **The scan adds up to more.** Some files share the same space on the drive: Windows keeps one copy and shows it in
  several folders (common with Windows components and some development tools). Others live in the cloud and only take
  space when you open them. Spacewise adds each file where it appears; Windows counts what is really used. Summary says
  so with the sentence "What was scanned adds up to … more than Windows counts".
- **Windows counts more.** Those are system folders and folders of other accounts your user cannot open, plus what
  Windows reserves for itself. They show as **System and unaccounted**.
  [Scanning as administrator](#scanning-as-administrator) includes those folders.

Nothing is missing or extra on your drive: they are two ways of counting.

### Saved scans

When a scan finishes, Spacewise saves it on your computer, one per drive. The next time you open the app, the Summary of
that drive shows its last scan with its date, and **Explore** can open its map.

A saved scan is for looking, not for cleaning: files may have changed since then. To clean, click **Scan now**.

While the app stays open, the scans made in it are kept in memory: you can go from one drive to another and back without
waiting, and they are still good for cleaning. With huge drives, the oldest one may have to be opened again.

### Scanning as administrator

The arrow next to **Scan now** opens **Scan as administrator…**. It reads the drive's file index instead of going folder by
folder, and Windows asks you first. It also includes the folders your user cannot read, and it is usually faster. If the
index of a drive cannot be read, Spacewise does the normal scan.

The next scan as administrator of the same drive reads only what changed since the last one, as long as Windows still
keeps the record of those changes; otherwise it reads the whole index again.

While it reads the index of a large drive, the program that works as administrator can use several hundred MB of memory
(about 770 MB with seven million files); it gives them back when it ends.

If the folder where Spacewise sits can be written by other accounts of the PC (for example `D:\Tools` on many PCs, a
shared folder or a USB stick in exFAT), the option is shown switched off and says why: from there Spacewise does not ask
for administrator rights, so nobody else can swap the program that would receive them. Move Spacewise to a folder only
you can change, for example inside your user folder; the installed version already sits in one.

If you have Windows Sandbox or Windows containers, their layers (`C:\ProgramData\Microsoft\Windows\Containers\Layers` and
`BaseImages`) are only measured this way. The normal scan does not go into them, because opening them makes Windows pile up
memory until you restart, and they show under "System and unaccounted".

### Cloud

If a drive holds the Google Drive cache, the Summary says how much it takes and how to make it smaller. Spacewise does not
touch that cache. In OneDrive folders that allow it, **Free up space (stays in the cloud)** leaves the content only on the
internet: the files still show and download when you open them.

Choosing **Google Drive** on the left shows what it uses on this PC. The map tells apart what the files Google Drive shows add up to, what Windows says is used (usually your whole Google account) and what is downloaded here. **View the map** shows its folders by size, reading
only names and sizes and downloading nothing; nothing can be cleaned from there. **Open in Google** opens the storage of
your account in the browser.

## 4. Explore

**Explore** lets you see, folder by folder, what takes the most room. It needs a scan of the drive; if there is only a
saved one, click **Open the saved map**.

- Choose between **Tiles** and **Rings**.
- **One click selects and a double click opens.** With the keyboard, the arrows move, Space selects, Enter opens and
  Backspace goes up one level. The path at the top takes you to any earlier level.
- The panel on the right is about what is selected: size, path, which categories are inside and its folders from largest
  to smallest. If the folder has something to clean, **Add to cleanup** is there.
- **Copy path**, next to the path, copies it to paste in File Explorer or in a console.
- What is too small to draw goes together as "N small items".
- The padlock marks what is protected: Spacewise does not touch it.

### Duplicates

**Duplicates** has its own section in the bar on the left. It finds files with the same content on the chosen drive. Each
group comes closed, with the file name, how many copies there are and how much it frees; open it to see where each copy is
and tick the ones you do not need. Nothing is touched until you choose and confirm, at least one copy always stays and what
you chose goes to the Recycle Bin. It needs a scan made now.

## 5. Cleanup

Cleaning needs a scan made since you opened the app. If there is none, the screen says so and offers **Scan now**.

### Choosing what to clean

Each row is one cleanup, with what happens if you do it and its size. If it covers several folders, you can open it and
leave some out. They come in groups:

- **Comes back by itself:** programs create it again when they need it. It comes ticked. In **User temp folder**, what was created or changed in the last 24 hours is kept.
- **Check it first:** you may still need it. You tick it yourself.
- **Recycle Bin:** what you already deleted and still takes up space.
- **Needs administrator:** cleaned separately (see [below](#cleaning-as-administrator)).
- **To do by hand:** Spacewise runs nothing; it gives you the official command with a **Copy** button, or **Open
  Settings** to go to the matching Windows screen.
- **Protected:** measured only.

Cleanups that use a tool (npm, pnpm, uv…) say right here whether Spacewise runs it on its own, because it is verified,
or why not: it needs your permission (with **Allow…** in the same row), it can't be trusted, a configuration file blocks
it or it is not installed. What can't be done has no checkbox and is not counted in the total.

At the bottom you see how many you chose and what they add up to. Click **Continue**.

### Reviewing and cleaning

The **This is what will be cleaned** screen shows the exact list. Nothing has been deleted yet.

- At the top, two separate figures: what **Goes to the Recycle Bin** and what is **Freed when you confirm**.
- **See files** opens the list of files of a cleanup, by folder and with a search box. If a file frees nothing, it says
  why: protected, only in the cloud or shared with another folder. When a tool does the cleaning there is no list, because
  the tool decides what is not needed.
- A cleanup done by a tool is left out, with its reason, when its folder holds something you excluded: the tool empties
  the whole folder and could not spare it. When it holds a protected place (a personal or a cloud folder), that cleanup
  is not offered.
- **Details** shows how it is cleaned, the folders and, if it uses a tool, the **exact command**.
- **Remove** leaves a cleanup out, and **Back to choosing** keeps what you had ticked.
- **Simulate without deleting** checks everything without changing anything.

The button that cleans says what is about to happen, for example "Move 5.5 GB to the Recycle Bin".

While it cleans you see the progress and a list of what is done, with what each step freed. **Stop** ends at once the
tool that is running; if a folder is being moved, it finishes that folder, and nothing else starts. If a tool keeps waiting
because another program is using its cache (for example uv with other uv programs open), Spacewise stops it after a few
seconds and tells you it was in use. If you close the window while it is cleaning, Spacewise asks first: **Keep cleaning** or **Stop and close**. An administrator cleanup that already started finishes on its own.

The title, the times, the progress bar and **Stop** always stay at the top; only the list scrolls.

When a tool cleans, the **terminal view** shows its command and what it answers. If it works without writing anything, it
says how long it has been running and how much space it has freed; uv can take several minutes. If you stop it halfway,
the result says what it freed until then. You can go to another
screen: a notice at the top tells you how it is going and lets you come back.

### The result

When it ends you see the space you really gained, measured on the drive, and what is in the Recycle Bin, which **still
takes up space until you empty it**. What could not be cleaned comes first, with the reason in plain words and **Retry what
failed**. If a folder was cleaned only in part, for example because a program was using it, it says so and counts only what
left.

### Recycle Bin and permanent deletion

- Normally what Spacewise cleans goes to the Recycle Bin, and it can be restored from there. What tools and administrator cleanups remove does not.
- **Empty the Recycle Bin…** deletes **everything** in the Recycle Bin of **that drive**, not only what Spacewise moved.
  Those of other drives are left alone. First it tells you how much there is and then Windows asks for the final
  confirmation. If something else reached the Recycle Bin in the meantime, it deletes nothing and tells you.
- Each drive's Recycle Bin has a limit. If one item alone doesn't fit, it is not deleted silently: it stays where it is.
  If what you send altogether goes over the limit, Windows deletes for good what doesn't fit, without asking; so the
  review screen says so first and offers to delete it for good knowingly or to send less. If it happens anyway, the result
  says it was deleted for good, not "in the Recycle Bin".
- Only for a few safe cleanups, **Delete forever, skipping the Recycle Bin** appears inside **Details**. It asks you to
  confirm in the app and then in a Windows dialog that the app cannot click for you.

### Cleaning as administrator

What belongs to Windows (its temporary files, Windows Update downloads that are already installed, error reports, the
previous installation…) is under **Needs administrator**, never ticked for you.

1. Tick what you want and click **Clean as administrator…**. Each of these cleanups runs as a whole: folders cannot be left
   out.
2. Confirm the list. **None of this goes to the Recycle Bin**: it cannot be undone. The most delicate items (hibernation
   and the Windows component store) also ask you to tick a box, and are done with the official Windows tool.
3. Windows shows its own prompt for `spacewise-helper.exe`, a small program that sits next to the app. While there is no
   paid signature it says "Unknown publisher". If you say no, nothing is done.

The helper closes by itself when it is done, or after a minute without work: no service or task is left with administrator
rights. If the Windows prompt makes you type the password of **another** account, the action is not done: the helper only
answers to the account that opened Spacewise.

### External tools and permissions

Some cleanups use an official program (for example npm, pip or uv). Spacewise runs it with fixed arguments, without going
through a shell, and first **verifies** it (signature and version):

- **Verified tool:** it runs normally.
- **Needs your permission:** the program looks genuine but is not a version the app knows. The cleanup stays out until you
  click **Allow…** and confirm in the Windows dialog. The permission covers only that exact file, and you can remove it in
  **Settings → What gets cleaned → Allowed tools**.
- **Untrusted or not verified:** it never runs. This happens if the signature is not valid, the publisher is not the
  expected one, or the files do not match the known version.

Three cases worth understanding:

- **`cargo-cache` installed with `cargo install`** always asks for permission. This is normal: it is built on your machine,
  with no signature or published hash that Spacewise could know in advance. In scheduled cleanups, which run with nobody in
  front, it is skipped.
- **Corepack shims.** If `pnpm` or `yarn` are wrappers (shims) installed by corepack, Spacewise does not launch corepack: it
  looks for the real package in the corepack cache and verifies that one.
- **Revocation not checked.** The signature looks valid, but Spacewise could not tell whether the certificate was revoked
  (it only looks at the local Windows cache, without connecting). It asks for your permission in that case too.

### History

**History** shows how the drive has filled up and every cleanup. A chart on top, with a column per cleanup, tells what is already free (green) from what went to the Recycle Bin
(blue): pick one to open it. Inside, each thing has its bar, largest first, with what was cleaned, what was not and why. Each bar
opens to show its paths. Which folders grew or shrank is in the [Summary](#3-first-scan-and-the-summary-screen).

**Export log…** saves the whole log to a file.

What Spacewise moved to the Recycle Bin is restored like any deleted file: click **Open the Recycle Bin**, find the item
and choose "Restore". If you already emptied it, that is not possible. The log is in your data folder
(`<data>\operations\`, see [the command line](#9-the-command-line-spacewise-cli)) and rotates at 10 MB, with at most 5
files.

## 6. Scheduled cleanup

It is in **Cleanup**, behind the **Schedule…** button. **Spacewise does not stay open:** Windows runs the cleanup at the
chosen time, only as your user and without administrator rights. It needs the installed version, or the portable one under
the conditions explained in [Portable version](#portable-version).

A task is for the chosen drive. Click **New task** and choose:

- the **Frequency** (**Every day** or **Chosen days**) and the **Time**;
- the **Mode**: **Only scan and notify** (moves nothing) or **Clean** (sends files to the Recycle Bin; what a tool cleans does not go there). When
  you save a task that cleans, Windows asks you to confirm it in a separate window, every time you save it;
- **What it can clean**, among the safe items. You must have scanned the drive first. Items that use an external tool run
  only if it is verified at that moment.

When you save it, the task **approves what the preview shows at that moment**. When it runs it cleans only that: anything
new or in another folder is skipped and reported. You can **Edit** or **Delete** a task.

**If it is about to move too much.** A cleanup that is about to move much more than usual is skipped. Under **Adjust** you
change how many **times the usual amount** is allowed, the **minimum in GB** and how many **cleanups to compare with**. It is
skipped only if both things happen: it exceeds that many times and also the minimum.

**Last result.** Each task shows its **Last run**, with how much was moved to the Recycle Bin or could be freed, and the
reason if it was not done. If a folder was in use and was cleaned only in part, it counts what was really moved. When you
open the app, a notice shows the result you have not seen.

## 7. Settings

Everything is on a single screen. The links on the left take you to each group.

**General**

- **Language:** Español, English, Português (Brazil), Français or Italiano. The first time it uses the one of Windows, or English if it is not on the list.
- **Theme:** System (the default, follows Windows light or dark mode), Light or Dark.
- **Accent color:** the one of links, of what is selected and of the tone of the whole window. It can be the Spacewise green or the one you have in Windows.
- **Window background:** **Solid**, **Mica** or **Acrylic**. Mica takes the colors of your wallpaper and acrylic
  shows a blur of what is behind, in the side bar and the title bar; the content stays on a plain background, so it reads well. They need Windows 11 22H2 and the
  Windows transparency effects turned on; otherwise the solid one stays and the app says why.
- **Patterns as well as color:** adds stripes and dots to the bars and the map, so you can tell them apart without relying
  on color. With a Windows contrast theme they are always on.

**What gets cleaned**

- **Folders left alone:** they are measured, but Spacewise never suggests cleaning them or deletes them.
- **Allowed tools:** the programs you gave permission to, with **Remove permission**.
- **Scheduled cleanup:** a link to its screen, in Cleanup.

Projects and Steam folders are detected on their own. If Steam or your development tools are installed and their folder
cannot be found, **Cleanup** says so with a **Choose folder** button.

**Privacy**

- **Send error reports:** **Ask**, **Always** or **Never**, and what is sent. See
  [Privacy](privacy.en.md#error-reports).
- **Check for updates when the app opens:** see [Updates](#8-updates).

**Advanced**

- **Size shown:** "On disk" (what it really takes) or "Logical" (the sum of each file's bytes).
- **Expert mode:** lets you send to the Recycle Bin, from Explore, personal folders that are normally protected (Documents,
  Pictures, Downloads…). Every order asks again, and it turns off when the app closes.
- **Saved scans:** how many there are and how much they take, with **Delete scans…**. It touches nothing on your drives.
- **Delete local data…:** deletes the preferences, the folders left alone, the permissions, the saved scans, the history and
  the operations log. It also removes Spacewise's scheduled tasks in Windows; the portable version, only
  those that run that same copy. It **does not
  delete** what you already sent to the Recycle Bin and does not uninstall the program.

## 8. Updates

In Settings, "Check for updates when the app opens" is on or off as you like, and **Check now** checks right away. When it
is off, the app looks for nothing on its own. **Nothing is ever installed without your confirmation:** if there is a new
version you see what is new and choose **Install** or **Not now**. Each update is signed and the app rejects any that do not
match.

The portable version can download the new one and apply it the next time you open Spacewise, also only if you confirm (see
[Portable version](#portable-version)).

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
| `spacewise-cli tasks remove-all` | Deletes the scheduled tasks of this copy of Spacewise (those of a portable copy stay). The uninstaller uses it. Installed version only: the portable one refuses it. |
| `spacewise-cli data clear --yes` | Deletes what the app keeps (settings, history, log and scans). The uninstaller uses it when you tick the box to delete the data. Installed version only: the portable one refuses it. |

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

**Privacy.** No telemetry. The only things that leave your computer are the update check, which can be turned off, and an
error report if you allow it. Everything else stays on your PC. Details in [Privacy](privacy.en.md).

**If Spacewise crashes**, the next time you open it (or right away, if it is still open) a notice tells you and asks whether
to send the error so it can be fixed: **Never send**, **Just this once** or **Always send**. **See everything that is sent**
shows the exact text. It carries no paths, file names or who you are, and it is published on the Spacewise page on GitHub.
Closing the notice without choosing sends nothing.

**Troubleshooting**

- **The antivirus complains or blocks something.** Spacewise moves files and uses an installer without a paid
  signature, and some antivirus programs are wary of that. Check your download's hash with the
  [signing guide](signing.en.md) and, if it matches, add the program folder to your antivirus exceptions.
- **Cloud notices.** OneDrive or other cloud files that are not downloaded count as 0 local bytes, and Spacewise
  neither touches nor downloads them. Freeing space from those files is done from the cloud program itself.
- **The portable version does not start.** It is almost always because it cannot write in its `data` folder. Move it to a
  folder in your profile, such as `C:\Users\usuario\Apps\Spacewise`.
- **"Another cleanup is running."** Only one cleanup can run at a time; wait for it to finish.

**Reporting a bug or suggesting an idea.** In **About**, **Report a problem** and **Suggest an idea** open GitHub with the form
started; you need an account. You can also open an issue by hand in [GitHub Issues of `ZahiriNatZuke/spacewise`](https://github.com/ZahiriNatZuke/spacewise/issues).
Say what you were doing, what you expected and what happened, without paths or personal data. If the problem is a
**security** one, do not post it: use GitHub Security Advisories as [SECURITY.md](../SECURITY.md) explains.
