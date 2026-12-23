# Changelog

All notable changes to Spacewise are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.9.0] - 2026-12-23

A full review of 0.8.1 (interface, behaviour, performance, security and accessibility) and its fixes.

### Changed

- **"User temp files" keeps what was used in the last 24 hours.** A file or folder created or written in the last day stays,
  and the list of files says so. An installer waiting for a restart no longer loses its files, and neither does a program
  that is still writing a file inside an old folder.
- **Steam downloads are only offered when their game is no longer in the library.** A download in progress or paused is left
  alone, and it is checked again right before cleaning.
- **Three cache cleanups reach less.** JetBrains: only caches, indexes, logs and temporary files, never the local history or
  the plugins. Microsoft Teams: only its browser caches. VS Code: its workspace state (with the chat histories) is now a
  cleanup of its own that asks to be reviewed and only goes to the Recycle Bin. A scheduled task that cleaned one of the
  three skips the folders it no longer knows, and says so, until you save it again.
- **The pnpm metadata cache is a cleanup of its own**, sent to the Recycle Bin as a folder. Choosing it no longer runs
  `pnpm store prune` on a store you did not choose.
- **Closing the window during a cleanup asks first**: keep cleaning, or stop and close. The same while it frees up space
  of a cloud folder; while it empties the Recycle Bin, it closes when that is done.
- **An update shows that it is downloading**, with its progress, and gives up if the connection stalls. An update does not
  start during a cleanup, and a cleanup does not start during an update.
- **Uninstalling with "delete the application data" ticked also removes the scans, the history and the settings.** It left
  them behind.
- **A scheduled run that Windows stops (on battery, or after two hours) shows as interrupted**, one that could not start
  leaves its reason, and a tool that fails in it counts as skipped, with a notice.
- **The welcome and the guided tour no longer promise that everything can be recovered**: what goes to the Recycle Bin can,
  what tools and administrator cleanups remove cannot.
- **The guides, the README, the privacy note and the threat model say what the app does today**: removable NTFS drives can
  be cleaned to their Recycle Bin, network drives are scanned and never cleaned, error reports are a second connection, and
  the installer has the name that is published.
- New: `spacewise-cli data clear --yes`, used by the uninstaller.

### Fixed

- **A tool no longer cleans what you excluded.** A cache cleaned by npm, pnpm, yarn, uv, pip or dotnet that holds a
  folder you excluded is left out, with its reason, in the app, in `spacewise-cli` and in scheduled cleanups. One that
  holds a protected place, such as a personal or a cloud folder, is not offered. The
  folder is read again from the drive right before the tool starts, and before an administrator cleanup, so what you
  created or excluded after the scan counts too.
- **Duplicates no longer sends away the last good copy.** The copy that stays is checked again: if it changed since the
  search, nothing is sent.
- **A disconnected drive no longer costs you all the settings.** A marker whose folder is missing only switches its own
  cleanup off; exclusions and the rest stay.
- **The list of small items on the map opens.** It always showed an error.
- **Editing a scheduled task keeps it on its drive.** It moved to the drive selected at that moment.
- **Scheduling sees every cleanup of the scan**, not only the 200 largest.
- **Cleanup no longer loses its progress screen or starts on its own** when a preparation finished late.
- **One item that is gone no longer blocks the whole preview**, and a path of more than 260 characters opens.
- **Documents, Desktop, Pictures, Videos, Music and Downloads are protected where they really are** when they were moved,
  also behind a junction.
- **Cancelling the uninstaller no longer removes the scheduled tasks.** They were removed before it asked to close the app.
- **The installed version leaves the scheduled tasks of a portable copy alone.**
- **Approving a braked task again releases it.**
- **"Free up space" on a cloud folder with thousands of files is fast.**
- **A damaged saved scan no longer asks for gigabytes of memory.**
- **The fast administrator rescan stays out of the container layers**, like the normal scan.
- **The diagnostic log keeps its old copies when it cannot rotate**, and NTFS drives with 2 MB clusters are read as
  administrator.
- **The window does not freeze reading the drives** when a network drive does not answer.
- **"Delete local data" in the portable version finishes at the next start**, and a broken character in the operations
  log no longer hides its history.
- **A power cut while the portable version updates itself is repaired at the next start.**
- **Another USB drive with the same letter no longer shows the map of the one before.**
- Interface details: the list of allowed tools after deleting the data, the "more" button of the file list, the cloud panel
  while it measures again, a title bar on the error screen, large groups of duplicates, "Deleted: 1" instead of
  "1 deleted" summaries.
- Accessibility: the focus ring shows on the side bar and the title bar in the light theme; dialogs keep Escape and Tab;
  the focus follows the work when a scan starts, a task is edited or an item is removed; Duplicates and the cloud map
  announce their progress by phase; a rejected setting says so next to its field; text fields have a visible border; the
  usage chart is one Tab stop; Help closes rather than cover the focus; History offers to retry; the buttons that delete
  look the same everywhere; link-like buttons are easier to press.

### Security

- **The installed version checks that an update is the version it announces.** A signed installer of an older version,
  offered as new by someone able to change the release files, is refused.
- **A standalone `pnpm.exe` is verified together with its `dist` folder**, and an approval given by hand stops counting if
  that folder changes. Such approvals are asked for again.
- **"Stop" during the verification of a tool keeps it from starting.**
- **The error report service no longer puts text from a report in the title of an issue.**
- **The checks on the release workflows catch more ways around them.**

## [0.8.1] - 2026-12-22

### Changed

- **Newer versions of pnpm, pip and uv are recognized as verified**: pnpm 10.34.10, 11.29.1 and 12.29.0, pip 26.3.1, and uv
  0.13.14 and 0.13.15.
- **Old versions of tools now leave the list of known ones**: those published over 12 months ago that are not among the last
  three of their branch. A version that leaves shows as an unknown version: cleaning by hand asks before using it, and
  scheduled cleanups skip it. None leaves yet.

### Fixed

- **npm 10.9.9, 11.19.1 and 11.20.0 are no longer shown as untrusted when they were installed from the npm registry.** Only the
  copies that come with Node were known.

## [0.8.0] - 2026-12-21

### Changed

- **What has changed on the drive is now in Summary**, right after a scan, instead of at the end of History: the folders
  that grew or shrank most since the scan before. Click one that is still there to see it on the map. The date of that scan now has its
  time, for whoever scans several times a day. History keeps the chart of used space and the cleanups.

### Fixed

- **The "View as table" button in Summary says "Hide the table" while the table is open**, instead of always saying the
  same.
- **The close button turns its X white over the red on hover in the dark theme too.** It went almost black there.

## [0.7.1] - 2026-12-21

### Changed

- **The interface reads like an app, not a web page.** Its text can no longer be selected by accident, and the pointer
  stays an arrow over titles, buttons and notices. What is useful to copy can still be selected, with the text cursor:
  paths and file names, commands and their SHA-256, what a tool prints while it runs, the code in the guide, error
  messages and warnings, the crash report, the download address of a portable update, and the version and Windows build
  in About. A path next to a checkbox is not, because clicking it ticks the box: copy it from the review or the map.

### Added

- **Copy path** in the details of the map copies the full path of the folder, to paste it in File Explorer or a console.

## [0.7.0] - 2026-12-20

### Added

- **Help inside the app.** The new `?` button at the top right, or F1, opens the whole guide in a side panel, offline, at
  the topic of the screen you are on, with a search. Before, the guide opened in GitHub.
- **A guided tour.** It goes through each main feature click by click, pointing at the button to press each time: choosing
  a drive, scanning, the map, cleaning, duplicates, scheduled cleanups, history and settings. It runs on an example drive:
  it does not read or touch yours. Take it from the welcome or from the help, whole or one feature at a time.
- **Brazilian Portuguese, French and Italian.** The interface, the guide, the rules, the Windows confirmations and the
  notices of scheduled cleanups. The first time, the app uses the language of Windows.

### Changed

- **The window opens at a size that fits the screen, centred, and remembers its size, its place and whether it was
  maximized.** If that display is gone, it goes back to the main one.
- **Small screens and Windows scaling at 150 and 200 %:** nothing is cut any more. The map goes above its details, and the
  bottom bars wrap.
- The language is chosen from a list in Settings.

### Fixed

- **The administrator cleanups say what you really lose.** Their text, also in the confirmation, said that Spacewise
  deleted nothing there, from when those cleanups were only a guide.
- **The notices of scheduled cleanups no longer mix languages**, and say it plainly when the drive is not connected.
- Sizes in the Windows confirmations in English use a decimal point.

## [0.6.0] - 2026-12-20

### Added

- **A welcome the first time the app opens:** what Spacewise does, what it never touches and a button for the first
  scan. It is shown once, and not to people who already used an earlier version.
- **The user guide is one click away:** About has an "Open the guide" button, and the sentence in Summary about the
  difference with the figures of Windows has a "Learn more" link to its explanation in the guide.

### Security

- **Scanning and cleaning as administrator are only offered from a folder other accounts cannot change.** If the folder
  of Spacewise (or its drive, like a USB stick in exFAT) lets other accounts of the PC write, the option is shown
  switched off and says why. The installed version is not affected.
- **The portable update also renews the administrator helper**, and drops an update someone else could have changed.
- **Saving a scheduled task that cleans asks for confirmation in a Windows window**, every time.
- **The folders of Projects and Steam are only changed with the folder picker.**
- **Releases: the key that signs updates is used on a clean machine**, apart from the one that builds the app, and every
  signature is checked against the key the app carries before a release is published.

### Fixed

- **A drive that is removed while it is scanned is no longer shown as a finished scan:** the scan ends with a message
  that says the drive stopped being available, and the previous result stays.
- **Settings survive a power cut while they are saved**, and a settings file the app could not read is kept as
  `settings.json.bak` instead of being lost.
- **History says when something failed because the drive was full or no longer connected.**
- **The window cannot be made smaller than 960 by 640**, the size below which the screens no longer fit.

### Changed

- **The settings file has a new format.** If you go back to an earlier version, it will not change the settings saved by
  this one: it shows them and says they come from a newer version.
- **A portable copy in a folder other accounts can write to** (common on a second drive, or on a USB stick in exFAT) no
  longer offers scanning and cleaning as administrator until it is moved to a folder only you can change.

## [0.5.3] - 2026-12-19

### Changed

- **The small bar of each drive in the side bar has one colour again:** it only shows how much is used and how much is
  free. The colours by category had no legend outside Summary, which still shows them.

### Fixed

- **The bar at the bottom of Duplicates is fixed to the edge of the window**, like the one in Cleanup. It used to float a
  little above it, with the list showing through underneath. The result of sending copies to the Recycle Bin now appears
  in that bar, not at the end of the list.

## [0.5.2] - 2026-12-18

### Fixed

- **Scanning no longer makes Windows use more and more memory** on PCs with Windows Sandbox or Windows containers. Each
  normal scan of the system drive left about 92,000 files open inside Windows, some 250 MB, until the PC was restarted.
  The cause is in Windows and happens with any program that lists those folders, so the normal scan now leaves the
  container layers out (`Containers\Layers` and `Containers\BaseImages`): they count as "System and unaccounted". Scanning
  as administrator still measures them. If you scanned with an earlier version, restart the PC to get that memory back.

## [0.5.1] - 2026-12-18

### Changed

- **Crash reports go to a new address**, `spacewise-reports.kernelshift.tech`. What they carry, and that they are only sent
  with your permission, stays the same. Version 0.5.0 can no longer send them: update to this one.
- **The Windows accent colour reaches the whole window:** the side bar, the title bar and the greys of the content, not
  only links and what is selected.

### Fixed

- **Mica can be seen.** It was almost hidden under the tint meant for acrylic; now it takes the colours of the wallpaper.
- **Two loose marks at the ends of the bar in Summary** are gone.

## [0.5.0] - 2026-12-18

### Added

- **Duplicates has its own section** in the side bar. Each group comes closed, with the file name, how many copies there
  are and how much it frees.
- **About:** the version, the code, the license, and two ways to help: report a problem or suggest an idea. They open
  GitHub with the form started.
- **Error reports, only if you allow it:** when Spacewise crashes it asks whether to send the error, and shows the exact
  text first. No paths, file names or who you are. You can change it in **Settings → Privacy**.
- **Window background:** solid, Mica or acrylic, in Settings. Only the side bar and the title bar let the desktop through.
- **Accent color:** the Spacewise green or the one you have in Windows.

### Changed

- **A fresher look:** content on rounded panels inside a green frame, softer borders and shadows, and short transitions that
  respect the Windows setting to reduce motion.
- **History charts redone:** green for what is already free, blue for the Recycle Bin, a scale that reads, and every value
  when you point at it. What grew shows in red and what shrank in green.
- **Cleaning keeps the essentials in view:** the title, the times, the progress and **Stop** stay at the top while the list
  scrolls.
- **Privacy has its own group in Settings**, with updates and error reports.

### Fixed

- **NuGet could not be cleaned:** its tool could not find its own folders. It now empties its caches.
- **"See more as administrator" after scanning as administrator** is no longer offered: there is nothing more to see.
- **Text off center in buttons**, in every screen.

## [0.4.2] - 2026-12-17

### Added

- **Terminal view while cleaning:** when a tool cleans (npm, uv, pnpm, pip, NuGet, cargo…), its command and what it
  answers show live between the progress bar and **Stop**. If the tool works without writing anything, the view says so,
  with the time it has been running and how much space it has freed so far. It does not show when things only go to the
  Recycle Bin.
- **History you can see:** a chart with a column per cleanup, and inside each one a bar per thing cleaned, largest first,
  with what stayed and why. The paths are one click further in.
- **Time picker** for scheduled tasks: type it, move it with the arrow keys or pick it from a panel.
- **uv warns that it can take minutes** when its cache is cleaned: it checks its files one by one.

### Changed

- **Going back to a drive is immediate:** the scans of the drives you looked at stay in memory and are still good for
  cleaning, instead of being read again.
- **Clicking the drive you are on** no longer takes you to its Summary, except from Settings.
- **Full width everywhere:** every screen reaches the edge of the window on large monitors, also while scanning, when
  empty and when something fails.
- **Waiting shows:** preparing the list locks it and shows a progress bar, allowing a tool says that it is being checked
  again. The spinning mark is now the bars of the Spacewise logo at work, and progress bars keep moving while a long step
  runs.
- **Settings on a single screen:** the links on the left take you to each group and mark the one you are reading. Each
  control is next to its text.
- **Scheduled cleanup:** the form has two steady columns with the same space everywhere, and nothing moves when you choose
  an option.

### Fixed

- **"Nothing was deleted" after stopping a tool** that had already freed space: the result now says how much.
- **The 15-minute limit** cut tools that were still working. It now counts only the time without any activity.
- **"Could not read what can be cleaned"** when switching between two drives while one of them was still opening.
- **A drive already scanned** showed up as if it had never been scanned after scanning another one.
- **The bar of the selected drive** lost its colors after cancelling a scan or switching drives.
- **Columns jumped** on large monitors when a row or "Protected" was opened. Each block now stays in its column.
- **The bar of "Emptying the Recycle Bin"** lines up with its text.
- **History called almost everything "Another cleanup"** when the drive had no scan open. It now always says what it was.
- **History counted what a tool was expected to free.** It now shows what was measured on the drive, also when you stopped
  the tool halfway.
- **The right side of History fell to the bottom** of the page after exporting the log, or cancelling it.
- **"Could not read this folder"** in Explore when another drive finished opening in the background.
- **The form of a scheduled task** lost the space between its parts on large monitors, and its columns started at different
  heights.
- **"Try again" on what failed** works while you look at another drive.
- **Changing screens** kept the scroll of the one you left. Each screen now starts at the top.

## [0.4.1] - 2026-12-17

### Added

- **Told before, not after:** the cleanup list checks the tools of each cleanup as soon as it opens and says, in each row,
  whether Spacewise runs it on its own (verified) or why it can't: it needs your permission (with the button right there),
  it can't be trusted, a configuration file blocks it, or it is not installed. What can't be done has no checkbox and is not
  counted in the total, so the figure you choose is the figure that gets cleaned.
- **A live list while cleaning:** each finished step shows up with a tick or a warning and what it freed, and the step in
  progress says how long it has been running.
- **The Recycle Bin limit:** before confirming, Spacewise warns when what goes to a drive's Recycle Bin is over its limit
  (Windows would delete the rest for good without asking) or would push out the oldest items in it, and offers to delete
  it for good knowingly instead.
- **USB sticks and removable drives** are scanned in any format (FAT32, exFAT), with the same scan and recommendations as
  fixed drives. Nothing on them is cleaned unless the drive has a Recycle Bin.
- **Explore:** the "small items" block can be opened, and what is small is measured against the open folder, not the
  whole drive.

### Changed

- **Exact figures:** each tool's result is measured on the drive while it runs, instead of an "up to" estimate.
- **Google Drive:** the map tells apart what the files add up to, what Windows says is used (usually the whole Google
  account) and what is downloaded on this PC, and explains the difference.
- **Switching drives** keeps the screen you were on.
- **Wider screens:** every screen uses the window's width, in two or three columns on large monitors.
- **Title bar:** double click maximizes or restores, and right click or Alt+Space opens the Windows system menu.
- **Wording:** sentences say what really happens ("could be freed", "free up space on this PC"), in both languages.

### Fixed

- **uv hanging the cleanup:** when another uv program (for example an MCP server run with `uvx`) holds its cache, uv waits
  forever. Spacewise now stops it after 10 seconds and says the cache was in use.
- **Stop did not stop:** it now ends the running tool at once.
- **"You cancelled" after a permanent delete:** the Windows warning let you press its button without ticking the box, and
  that was read as cancelling. The button now stays off until the box is ticked.
- **Things too big for the Recycle Bin** were reported as "in the Recycle Bin" while Windows had deleted them for good.
  The result now says so.
- **Emptying the Recycle Bin** shows that it is working and, when done, how much was freed.
- **The result screen** names its drive, so a result of C: is not mistaken for D:.
- **Lines to copy** paste and run in PowerShell (NuGet and pip lines failed before), and a quote in a folder name can no
  longer end the quoted path early. Steps to do by hand are plain text, without a Copy button.
- **Cleanup cards** count only what their action frees: Playwright browsers apart from the profiles of its MCP browser,
  Hugging Face model by model, and JetBrains Toolbox only its backups and downloads.
- **Loading states** move, so a screen that is loading no longer looks stuck.
- **A Recycle Bin filled outside the app** (for example from File Explorer) shows up when you open Cleanup or come back
  to the window, with its button to empty it.
- **uv that got its cache after waiting** is no longer stopped as if it were still waiting, also when it then works
  for a long time without printing anything.
- **"Deleted for good" only when it was:** when Windows made room in the Recycle Bin by deleting older items, what was
  just sent is in the bin and is now reported so.
- **A Recycle Bin limit set by policy** is taken into account for the warning before confirming.
- **Group figures** on the choose screen no longer count what a tool will not clean.
- **A tool Spacewise refused** for safety is no longer offered as a line to copy and run by hand.
- **The pip line for a pip installed with `--user`** finds it.
- **The system menu** opens where you clicked, also with monitors of different scale.
- **Small items in Explore** show that they are loading, and Escape no longer closes them under a dialog.
- **The pip line to paste** runs pip with `-I`, as the app does, so a `pip` folder in the current directory is never
  taken for it.

## [0.4.0] - 2026-12-14

### Added

- **The space you really gained:** after a cleanup, Spacewise measures the drive and says how much more is free, apart from
  what is in the Recycle Bin and still takes up space. History and the totals use the same figures.
- **The files of each cleanup:** before confirming you can open the list of files of a cleanup, by folder and with a search
  box. Those that free nothing say why.
- **The Recycle Bin, one drive at a time:** emptying it only touches the drive you chose. It tells you the size first, and if
  something else arrived meanwhile it deletes nothing and tells you.
- **Progress, stop and retry:** a cleanup shows how far it is, can be stopped, keeps going if you change screen, and offers to
  retry what failed.
- **Google Drive:** it has its own screen, with what it uses on this PC and a map of its folders that reads only names and
  sizes. It is only to look at.
- **Allowed tools:** Settings lists the programs you gave permission to, and you can remove it.

### Changed

- **Cleanup is simpler:** one list in groups (what comes back by itself, what to check first, the Recycle Bin and what needs
  administrator), one screen to confirm, and a button that says what is about to happen. Explore and Cleanup share the same
  selection.
- **Explore:** one click selects and a double click opens. The map moves from one level to the next instead of jumping, names
  are easier to read, and a panel tells you what is inside each folder.
- **Summary, History and Settings** are shorter and clearer. Scheduled cleanup is now in Cleanup, behind "Schedule…".
- **"Up to":** sizes that depend on what a tool decides are marked as a maximum.
- **Accessibility:** works with the Windows contrast themes, and the patterns are the same in the bar, the map and the
  legend.

### Fixed

- **Folders cleaned in part:** when a program was using some files, the folder counted as not cleaned at all, or as cleaned
  whole. Now the result, History, the scheduled cleanups and `spacewise-cli clean` count only what went.
- **Cleanups inside other cleanups** are counted and run only once.

## [0.3.2] - 2026-12-13

### Fixed

- **"Forever" could move to another cleanup:** in the review, marking a cleanup to be deleted for good and then leaving
  another one out could move the mark to a different cleanup. It now stays where you put it. It could only land on
  caches and temporary files, and the first confirmation already listed what was going to be deleted.
- **Figures in the review:** the total says what will be cleaned, not what will be freed, because most of it goes to the
  Recycle Bin. Each card gives its real number of files, and Summary and the review count cleanups the same way.
- **Commands to copy:** the ones for the Recycle Bin, Delivery Optimization and WSL disks no longer carry notes that
  kept them from running.

## [0.3.1] - 2026-12-13

### Fixed

- **Tools that were never cleaned:** a harmless `.yarnrc` in your user folder, which yarn creates by itself, kept
  Spacewise from running npm, pnpm, yarn, pip, uv and .NET, so their caches stayed on the disk. Each tool now only
  looks at the configuration files it reads, and the `.yarnrc` that yarn writes no longer stops it.
- **pnpm stores that stayed the same:** cleaning the pnpm store of another drive, or one left by an older pnpm, ran on
  the store of the system drive and freed nothing. Each store is now cleaned itself, by the pnpm version that reads its
  format; if you do not have that version, the review says which one is missing.
- **What was not cleaned, and why:** the results list first what could not be cleaned, with its size and the reason in
  plain words. A tool that will not be able to run is announced in the review, before you confirm, with the file that
  stops it.
- **Old sizes after cleaning:** Spacewise remembers what it cleaned since each scan. Scanning another drive and coming
  back, or opening a saved scan, no longer offers again what is already gone, and the bar by category discounts it.
  Folders sent to the Recycle Bin from Explore count too.
- **Tools that end with an error** are shown as failed instead of cleaned.
- **Opening a saved scan:** Summary and Explore show that it is loading while a large saved scan opens, also when you
  change view meanwhile.
- **Thinner Explore charts:** the rings were drawn small and enlarged, with their borders and texts. They are now drawn
  at their real size, and both views use thinner lines.
- **Explore with the keyboard:** the selected piece is outlined along its shape, without a black rectangle around it.

### Changed

- **The Google Drive drive is no longer listed as a disk:** it is a view of the cloud that cannot be scanned. When
  its cache takes 1 GB or more on this computer, the drive that holds it says so.
- **Project folders to review:** `node_modules`, `.venv` and build folders inside your projects are now marked "Review"
  instead of "Safe", because rebuilding them takes time. They go to the Recycle Bin, can no longer be deleted for good
  and are left out of scheduled cleanups. A scheduled cleanup that had them keeps working without them.

## [0.3.0] - 2026-12-12

### Added

- **The last scan of every drive, kept whole:** when a scan finishes, Spacewise saves all of it on this computer, one per
  drive. On start, each drive shows its last scan with its date, its bar by category and an **Explore** button that
  opens it at any depth, as it was then. Its recommendations are marked as estimates from that date, and nothing can be
  cleaned from it: to clean, scan again. Settings shows how much room the saved scans take and can delete them, and
  "Delete local data" removes them too. They never leave this computer.
- **History of each drive:** History shows how the used space of a drive changed over its last 30 scans, and which
  folders grew or shrank the most since the scan before.
- **Exclusions:** Settings takes up to 100 folders or patterns (`*`, `?`, `**` and variables such as `%USERPROFILE%`)
  that Spacewise must never touch. They are still measured and marked in Explore, but no cleanup, duplicate or expert
  action reaches them. They can never unprotect a protected folder.
- **Expert mode:** an optional mode, off by default and off again every time the app closes, that lets you send your own
  folders and files from Explore to the Recycle Bin, including those blocked by default such as Documents, Downloads
  or game installs. Windows, programs, credentials and other system folders stay blocked, nothing is deleted for good,
  and every order is confirmed in a Windows dialog that lists what will move.
- **Duplicate files:** Explore finds files with the same content (1 MiB and larger by default) and lets you send the
  extra copies to the Recycle Bin. One copy always stays, and copies in your personal folders need expert mode.
- **Cloud storage:** the Summary and Explore show, for OneDrive, Google Drive and other synced folders, how much is on
  this computer and how much is only online. **Free up space** turns synced OneDrive files into online-only files: they
  leave the disk but stay in the cloud, and nothing is deleted. The Google Drive for desktop drive is listed as cloud
  storage, and its local cache comes with the drive it is stored on and the steps Google gives to make it smaller.
- **USB drives and network drives:** NTFS USB drives with a Recycle Bin can be cleaned after a confirmation that names
  the drive. Mapped network drives can be scanned and explored, but never cleaned.
- **Portable version:** it can now create scheduled cleanups, when it sits on a fixed drive, and warns you if its folder
  was moved. It can also update itself: it downloads the new version, checks its signature and finishes the update the
  next time it starts, after asking you first.
- **Clean what needs administrator rights:** Windows' temporary files, installed update downloads, error reports, the
  previous Windows installation and other rules that were only shown can now be cleaned. Nothing runs until you confirm
  and accept the Windows prompt, a separate program does the work and closes when it ends, and none of it runs from a
  saved scan or over an excluded folder.
- **Scan with administrator permissions:** an optional, faster scan that reads the drive's file index and includes the folders
  your user cannot read. The next one on the same drive reads only what changed since.
- **Summary list, easier to follow:** while you scroll the list, a thin copy of the category bar stays at the top and
  highlights the category of the row under the pointer; pointing at a category dims the other rows, protected folders
  included. The list now follows the bar's order, by category and then by size, and the "Frees up", "Risk" and "Comes
  back" headers sort it; click again to reverse, a third time to go back.

### Fixed

- **Update notes:** the notes of a new version read as headings and lists, instead of raw text with "<U+000A>" marks.
- **One update prompt:** pressing Install no longer leaves the app's update window open behind the Windows
  confirmation, and that confirmation no longer has gaps in its text.
- **Bar categories:** the Summary bar counts each file in its own category, so personal files, app data and caches
  inside Users no longer all count as "Other". AppData counts as Apps, and tool folders such as .npm, .vscode or conda
  count as Development.
- **Scan again button:** it stays on one line and its icon is drawn at its proper size.
- **Review cleanup:** it no longer stays closed when pip is not found. A cleanup whose tool is missing is skipped with
  a notice at the top of the review ("pip was not found"), and the rest is reviewed and cleaned as usual; a scheduled
  cleanup skips it the same way. pip is now also found when Python was installed only for the py launcher, for the
  current user or with `pip install --user`, never through the Microsoft Store shortcuts. If the review cannot open,
  the reason shows next to the button.

## [0.2.0] - 2026-12-12

### Added

- **Last scan on start:** each drive remembers a summary of its last scan, so opening the app shows the bar as it was,
  with the date, what could be recovered and what you cleaned afterwards. Only categories, sizes and dates are kept,
  never file or folder names, and "Delete local data" removes them. Cleaning still needs a fresh scan.
- **Daily totals in History:** cleanups are grouped by day, and each day shows how much space it freed. Dry runs do
  not count.

## [0.1.1] - 2026-12-12

### Added

- **Filter by category:** clicking a category in the Summary bar or its legend shows only that category's cleanups;
  clicking it again, or "Show all", brings the full list back.
- **Select all:** the Summary list has a checkbox in its header that selects or clears every cleanup shown.
- **Shader cache warning:** when a cleanup includes a GPU shader cache (NVIDIA, DirectX or Steam), the review warns
  that each game may take several minutes to load the next time while it rebuilds the cache.
- **Back to the Summary after cleaning:** the cleanup result has a "Back to Summary" button.

### Changed

- **Status marks:** the Risk and "Comes back" columns use a coloured dot with text instead of fixed marks that looked like
  checkboxes. Safe is green, Review is amber and Dangerous is red; "Comes back" shows a green Yes or a red No.

### Fixed

- **Free space after a cleanup:** the drive's free space updates after a cleanup, after emptying the Recycle Bin and
  when the window regains focus, instead of only after restarting the app. Cleaned items leave the Summary list, and a
  note says the bar still shows the scan from before the cleanup.
- **Hover flicker:** pointing at the line between two rows of the cleanup list no longer makes the highlight jump
  between them.
- **CI:** the explorer speed test warms up before measuring, so a slow first sample on the build machines no longer
  fails it. The weekly known-tools job opens an issue with the proposed branch when the repository does not let
  Actions create pull requests, instead of failing.

### Security

- **serde_json 1.0.157:** updated from 1.0.154 to pick up the fixes for RUSTSEC-2026-0649, RUSTSEC-2026-0650 and
  RUSTSEC-2026-0659.

## [0.1.0] - 2026-12-03

First public release.

### Added

- **Scan:** scans fixed disks (C: first) with metadata only, never opening file contents, and shows where the space
  goes. A scan can be cancelled at any moment. Removable and USB drives are listed for information only.
- **Explore:** a segmented size bar per category and a navigable explorer of folders, usable with the keyboard, in
  Spanish and English, with light and dark themes that follow Windows.
- **Safe cleanup:** a rule list finds recoverable space (caches and leftovers). Each candidate shows its size, an
  explanation and a risk level. A mandatory preview comes before anything is removed, and deletions go to the Recycle
  Bin by default.
- **Permanent deletion, in a few cases only:** limited to a short list of safe, regenerable rules and always behind
  two confirmations, the last one in a native Windows dialog.
- **Rules and protected paths:** validated rules in a documented format. Rules that run an external tool only run
  verified tools with fixed arguments. Protected folders are measured and shown with a padlock, but never offer
  actions, and paths are re-checked right before deleting.
- **Scheduled cleanup:** Windows Task Scheduler runs a scan-and-notify or a cleanup at the chosen time, with no
  resident process, only as your user. A safety brake skips a rule that is about to move far more than usual.
- **Command line:** `spacewise-cli` with `scan`, `plan`, `clean` (with `--dry-run`) and `bench`, for scripts.
- **Portable zip:** unzip into your own folder; create an empty file named `portable` next to the program to keep
  its data beside it. It creates no scheduled tasks and does not update itself.
- **Privacy:** no telemetry. The only network request is the update check, which you can turn off.
- **Signed updates:** updates are signed, checked by the app, and never installed without your confirmation.
- **No administrator rights:** the app runs and installs per user, without a UAC prompt.
- **Downloads you can verify:** each release ships `SHA256SUMS`, a software bill of materials (SBOM) and a signature
  file for each package.
- **Loading screen and icon:** the window now opens on a loading screen with the logo instead of a blank frame, and the
  placeholder icon was replaced by the approved three-bar mark.
- **Live scan:** while scanning, the Summary fills the segmented bar category by category, with a status line and a
  table of the largest folders found so far.
- **Summary and cleanup review:** the Summary shows the disk header, the selection dock and an unscanned state as in the
  approved mockups. Reviewing a cleanup has a checkbox per cleanup, the full file list and a way back to the Summary.
- **Explorer:** titled tiles, a full detail panel, "Add to cleanup" and a native "Show in Explorer".
- **History in local time:** past runs are listed in your local time.
- **Theme selector:** Settings lets you pick System (default), Light or Dark.
- **Marker folders outside Settings:** when a rule is off because a folder was not found, Cleanup says so and offers a
  "Choose folder" button.

### Fixed

- Scan progress and cancellation: the progress bar and the elapsed time advance during the
  scan instead of staying fixed at 99 %, hard-linked and repeated files are no longer counted twice, and cancelling a
  scan answers right away.
- Clicking a drive in the rail from Settings now always opens that drive's Summary.
- The window is shown only after the loading screen is painted, so there is no blank or flat green window at launch.
- Removed the `{DriveD}` marker: the two rules that used it now rely on the per-drive marker.
- Cancelling or failing a new scan of a drive keeps its last finished result.
- The taskbar shows the app icon, and the app uses the same identity as its Start menu shortcut.
- The reason a tool could not be verified is shown in the app's language.

### Known limitations

- The installer has no Authenticode signature, so Windows SmartScreen may show a warning when you run it. The
  packages carry the updater signature, which the app checks itself.
- Windows 10 22H2 and Windows 11, 64-bit (x64) only.
- Only NTFS drives can be scanned; FAT32 and exFAT drives are listed as not supported.
- To stay under 1 GB of memory, one drive's analysis is kept at a time; analysing another drive discards it.

[0.9.0]: https://github.com/ZahiriNatZuke/spacewise/releases/tag/v0.9.0
[0.8.1]: https://github.com/ZahiriNatZuke/spacewise/releases/tag/v0.8.1
[0.8.0]: https://github.com/ZahiriNatZuke/spacewise/releases/tag/v0.8.0
[0.7.1]: https://github.com/ZahiriNatZuke/spacewise/releases/tag/v0.7.1
[0.7.0]: https://github.com/ZahiriNatZuke/spacewise/releases/tag/v0.7.0
[0.6.0]: https://github.com/ZahiriNatZuke/spacewise/releases/tag/v0.6.0
[0.5.3]: https://github.com/ZahiriNatZuke/spacewise/releases/tag/v0.5.3
[0.5.2]: https://github.com/ZahiriNatZuke/spacewise/releases/tag/v0.5.2
[0.5.1]: https://github.com/ZahiriNatZuke/spacewise/releases/tag/v0.5.1
[0.4.1]: https://github.com/ZahiriNatZuke/spacewise/releases/tag/v0.4.1
[0.4.0]: https://github.com/ZahiriNatZuke/spacewise/releases/tag/v0.4.0
[0.3.2]: https://github.com/ZahiriNatZuke/spacewise/releases/tag/v0.3.2
[0.3.1]: https://github.com/ZahiriNatZuke/spacewise/releases/tag/v0.3.1
[0.3.0]: https://github.com/ZahiriNatZuke/spacewise/releases/tag/v0.3.0
[0.2.0]: https://github.com/ZahiriNatZuke/spacewise/releases/tag/v0.2.0
[0.1.1]: https://github.com/ZahiriNatZuke/spacewise/releases/tag/v0.1.1
[0.1.0]: https://github.com/ZahiriNatZuke/spacewise/releases/tag/v0.1.0
