# Changelog

All notable changes to Spacewise are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- **Clean what needs administrator rights:** Windows' temporary files, installed update downloads, error reports, the
  previous Windows installation and other rules that were only shown can now be cleaned. Nothing runs until you confirm
  and accept the Windows prompt, and a separate program does the work and closes when it ends.
- **Scan with administrator permissions:** an optional, faster scan that reads the drive's file index and includes the
  folders your user cannot read.

## [0.2.1] - 2026-12-12

### Added

- **Explore the last scan:** after restarting the app, or after scanning another drive, Explore shows the folders of the
  drive's last scan, marked with its date. It is only for looking: to clean up or open a folder, scan again. To make
  this possible, each drive now also keeps the names and sizes of its large folders on this computer. File names are
  still never kept, and "Delete local data" removes the folder names too.

### Fixed

- **Update notes:** the notes of a new version read as headings and lists, instead of raw text with "<U+000A>" marks.
- **One update prompt:** pressing Install no longer leaves the app's update window open behind the Windows
  confirmation, and that confirmation no longer has gaps in its text.
- **Summary of a drive whose details were discarded:** it shows its own last scan and explains in a note that its details
  were cleared when another drive was scanned, instead of a title that seemed to talk about the other drive.
- **Bar categories:** the Summary bar counts each file in its own category, so personal files, app data and caches
  inside Users no longer all count as "Other". AppData counts as Apps, and tool folders such as .npm, .vscode or conda
  count as Development.
- **Scan again button:** it stays on one line and its icon is drawn at its proper size.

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

[0.2.0]: https://github.com/ZahiriNatZuke/spacewise/releases/tag/v0.2.0
[0.1.1]: https://github.com/ZahiriNatZuke/spacewise/releases/tag/v0.1.1
[0.1.0]: https://github.com/ZahiriNatZuke/spacewise/releases/tag/v0.1.0
