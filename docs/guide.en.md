# Spacewise user guide

> Versión en español: [guide.es.md](guide.es.md). Both versions say the same thing; if they ever differ, the Spanish one wins.

This guide explains what Spacewise does, what it deletes and what it does not, how to undo a cleanup, and how to use
the portable version. It describes the behavior defined in the specification; the interface may change a little
before the first release.

<!-- TODO(T36): pending UI (T28-T33). The screens, buttons and interface text in this guide are described from the
specification and must be checked against the app once it is finished. -->


## Contents

1. [Before you start](#1-before-you-start)
2. [Scanning your disk](#2-scanning-your-disk)
3. [Protected areas and removable drives](#3-protected-areas-and-removable-drives)
4. [Cleaning: the Recycle Bin by default](#4-cleaning-the-recycle-bin-by-default)
5. [Restoring what went to the Recycle Bin](#5-restoring-what-went-to-the-recycle-bin)
6. [Permanent deletion](#6-permanent-deletion)
7. [Guide-only and informational rules](#7-guide-only-and-informational-rules)
8. [Official tools (npm, pip, uv and others)](#8-official-tools-npm-pip-uv-and-others)
9. [Privacy and update check](#9-privacy-and-update-check)
10. [Portable version](#10-portable-version)
11. [Command line (spacewise-cli)](#11-command-line-spacewise-cli)
12. [Installation and signing](#12-installation-and-signing)
13. [Security](#13-security)

## 1. Before you start

- Spacewise is for **64-bit Windows 10 (version 22H2 or later) and Windows 11**.
- It needs **WebView2** (Microsoft's web rendering engine). If it is missing, the app says so and does not open a
  window.
- Normal use does not need administrator rights. Some system areas can only be cleaned with administrator rights;
  in the current version they are shown as information and are not touched.

## 2. Scanning your disk

A scan covers:

- **fixed disks** (C: first, then the rest);
- **removable and USB drives**, which are scanned and shown but never cleaned (see section 3).

Network drives and CD or RAM drives are not part of the analysis.

The result shows each folder with its size and a bar. A file that has several links (hardlinks) is counted only
once, so totals are not inflated. For example, the `uv` cache shares files with Python virtual environments, so its
apparent size can be much larger than the space it really frees; the app says so in the rule's explanation.

## 3. Protected areas and removable drives

**Protected areas.** Some sensitive folders and files are measured and shown in the charts with their size and a
**padlock**. They never offer any action: no cleaning, no deletion, no inclusion in a preview. Spacewise does not
touch them even if a rule mentions them.

**Removable and USB drives.** They are scanned and shown so you can see what they hold. On them, every candidate is
**information only**: there is no clean button. If you plug in a USB stick, Spacewise lists it next to C: and D:,
but it deletes nothing from it.

## 4. Cleaning: the Recycle Bin by default

Spacewise proposes candidates from the rule list. Each candidate shows:

- the **size** that can be recovered;
- an **explanation** of what it is and what happens if you delete it;
- a **risk level**: `seguro` (safe), `revisar` (review) or `peligroso` (dangerous).

You can select the candidates you want. By default, **everything goes to the Windows Recycle Bin**, so you can
restore it as long as the Recycle Bin is not emptied.

Keep in mind:

- After a cleanup, the app distinguishes **"moved to the Recycle Bin"** from **"freed"**. Space is not freed until you
  empty the Recycle Bin.
- Emptying the Recycle Bin is a **separate step**, with its own confirmation.
- If Windows cannot send an item to the Recycle Bin (for example, because it is larger than the Recycle Bin quota of
  its drive), that item is marked **not recycled** and is not deleted silently. It stays where it is.

## 5. Restoring what went to the Recycle Bin

Anything moved to the Recycle Bin can be restored from the **Windows Recycle Bin**, like any deleted file.
Spacewise keeps an **operations log** with the original path of each item, so you can tell where it came from. The
log is stored in your data folder (see section 10) and is rotated when it passes 10 MB.

If you emptied the Recycle Bin, the item can no longer be restored from it. That is why permanent deletion, in the
next section, requires a double confirmation.

## 6. Permanent deletion

Permanent deletion, which skips the Recycle Bin, is **only offered** for candidates that meet **all** of these
conditions:

- their rule deletes files directly (`delete` or `recycle`), rather than running an external command;
- their risk is `seguro`, and the tool or Windows recreates them without loss (`regenerates`);
- they do not need administrator rights.

In the current version, **fourteen rules** meet these conditions. The app marks them as such. For any other rule,
deletion always goes to the Recycle Bin.

Permanent deletion has **two confirmations**:

1. A **first dialog in the app** lists what will be deleted forever and how much space it takes. Nothing is
   pre-selected.
2. A **second dialog, a native Windows dialog**, asks for an action different from the first click: tick the box
   **"I understand that this cannot be undone"** and press **"Delete permanently"**. The default button is
   **Cancel**.

Without the second confirmation, Spacewise deletes nothing permanently.

## 7. Guide-only and informational rules

Three kinds of rules are not run by the app:

- **Informational rules**: those that need administrator rights and those with `peligroso` risk. They show size and
  explanation, and the official action as copyable text or as a link to the matching Windows Settings page
  (`ms-settings:`). They have no run button.
- **Guide-only rules** (`guide_only`): they show the official command with a "Copy" button. The app does not run it;
  you can run it yourself in your terminal if you choose to.
- Candidates on removable drives, which are always informational (section 3).

## 8. Official tools (npm, pip, uv and others)

For some caches, the tool's own cleanup is better than deleting files by hand, for example `uv cache prune` or
`npm cache clean --force`. In those cases Spacewise:

- runs the tool's program with **fixed arguments**, without going through a shell or a `.cmd` file;
- looks for the real tool. If `pnpm` or `yarn` are **corepack shims** (wrappers that Node installs for the tool),
  Spacewise does not launch corepack; it looks for the real package in the corepack cache.

**Checking the executable.** Before running an external program, Spacewise checks its signature and version. The
result can be:

- **verified**: the signature and version match the table of known versions;
- **untrusted**: the signature is invalid, the publisher is not the expected one, or the files do not match the known
  version. Spacewise **never runs it**;
- **unknown version**: the program is not in the table of known versions. This is the normal case for `cargo-cache`
  when you installed it with `cargo install`, because it is compiled on your machine and has no official signature.
  Spacewise **asks for your confirmation** before using it, showing its path, its SHA-256 and the reason. In
  unattended mode (scheduled tasks) it is skipped.

The phrase **"revocation not checkable"** means that the signature looks valid, but Spacewise could not check whether
the certificate was revoked (for example, without a connection or in cache-only mode). In that case the result is
**unknown version**, never "verified".

## 9. Privacy and update check

- **No telemetry.** Spacewise does not send analytics, crash reports, paths, or identifiers of the computer or the
  user.
- **One network connection**: the update check against the versions published on GitHub. At startup it looks for a
  newer version. If there is one, it **asks you first** before downloading or installing anything. It never installs
  without your confirmation.
- **You can turn it off** in **Settings**. With the check off, the app makes no network request at all. A network
  failure during the check shows no blocking error.
- Your data (settings, last scan, operations log and history) stays on your computer.

## 10. Portable version

The portable version is a zip file that needs no installation. To use it:

1. Unzip the file into an **own, empty folder**, for example `%USERPROFILE%\Apps\Spacewise`.
2. Open `Spacewise.exe`. To keep the data next to the program, create a **file** named `portable` (no extension) in
   the same folder as the `.exe`. A folder with that name does not count.
3. With that file, the data goes to the `data\` folder next to the `.exe`. Without it, the data goes to
   `%LOCALAPPDATA%\Spacewise\`, as in the installed version.

Differences from the installed version:

- **It does not register scheduled tasks.** The scheduling section does not appear, and the portable command-line
  tool rejects task commands. If you need scheduled cleanups, use the installed version.
- **Updates only notify.** If there is a newer version, the app shows its version number and a button that opens the
  repository's releases page in your browser. It does not download or install anything.
- **It does not add its folder to the DLL search path.** You can put it anywhere, even in Downloads, without the
  program loading DLLs from that folder.
- **It leaves no traces outside its folder and `%LOCALAPPDATA%\Spacewise\`**: it writes no registry keys of its own.

**How to update the portable version by hand.** Download the new zip, unzip it into a new empty folder, copy your
`portable` file there and, if you want to keep your data, the `data\` folder. Once you have checked that the new
copy works, delete the old folder.

## 11. Command line (spacewise-cli)

`spacewise-cli.exe` is the console version of the engine. It is used to scan, plan and clean from a script, and for
the scheduled tasks of the installed version.

It is a `windows`-subsystem application, so from `cmd.exe` or PowerShell it **does not reliably wait or print**. To
use it from a console, launch it like this:

```bat
start /wait spacewise-cli.exe <subcommand>
```

Main subcommands: `scan`, `plan`, `clean`, `bench`, `tasks` (installed version only) and `wait-idle`.

- `bench` prints its result as JSON when attached to the console.
- `wait-idle` waits until no other cleanup is running. It returns an exit code:
  - **0**: free; nothing had to be stopped.
  - **3**: the process holding the wait was forcibly stopped when the time limit expired.
  - **4**: it could not be freed; the installer stops the update with a message.

## 12. Installation and signing

<!-- TODO(T35): instalación y firma -->

Installation steps, an explanation of signing (test mode and production signing), and how to check the installer
against `SHA256SUMS` will be added when the first release is published.

## 13. Security

- Spacewise does not delete anything outside the candidates it shows, nor anything in protected areas or on removable
  drives.
- Cleanups go to the Recycle Bin, except for the case in section 6, which requires two confirmations.
- If you find a security problem, report it privately, as explained in [SECURITY.md](../SECURITY.md).
- The threat model, with what we protect against and the risks we accept, is in
  [docs/security/threat-model.md](security/threat-model.md).
