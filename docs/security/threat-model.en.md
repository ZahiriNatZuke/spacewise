# Spacewise threat model

> Spanish version: [threat-model.md](threat-model.md). Both versions say the same thing; if they disagree, the
> Spanish one prevails.

- **Status**: draft written in Phase 0 (task T4), before the IPC bridge (T20). Reviewed at the security
  checkpoints T19 and T23 and at the final review T38. Updated with round 4 of the plan review (portable
  version, 2026-12-02).
- **Main requirement**: REQ-055. It also records the decision on `isolation` from REQ-057.
- **Sources**: `.sdd/changes/spacewise-mvp/spec.md` (REQ-001 to REQ-079), `plan.md` (T1 to T42) and
  `plan-review-2.md` (finding 2, child-process injection paths).
- **Method**: STRIDE per trust boundary. Every threat carries its mitigation, the requirement that demands it
  and the task that implements or tests it. Paths use `%USERPROFILE%`, `%LOCALAPPDATA%` or `<user>`, never real
  names.

STRIDE legend: **S** spoofing, **T** tampering, **R** repudiation, **I** information disclosure, **D** denial of
service, **E** elevation of privilege (or of capability: doing something the user did not ask for).

## 1. What Spacewise is, in one line

Disk analyzer and cleaner for Windows 10 22H2+ and 11 x64, without admin (`asInvoker`, REQ-036): a Tauri 2 app
(WebView2 + React) and a headless CLI (`spacewise-cli`) sharing the Rust engine (`scanner`, `rules`, `cleaner`).
It ships as a per-user NSIS installer and as a portable zip (REQ-079). Its network connections are the update
check against GitHub Releases (REQ-048) and, with permission, error reports (section 13).

## 2. Assets

| Id | Asset | Why it matters |
|----|-------|----------------|
| AC1 | User files on their disks | The most damageable asset: a wrong deletion is irreversible or, in the Recycle Bin, easy to lose. |
| AC2 | Paths and file names (scanned tree, preview) | They are personal data (REQ-048, REQ-049). |
| AC3 | Operations log (`operations\`), task results (`scheduled\`), settings, log | Prove what was deleted and when; they contain paths (REQ-034, REQ-060). |
| AC4 | Updater private key | Whoever holds it can sign an update the app will accept (REQ-046, REQ-058). |
| AC5 | Installed or portable binaries (`Spacewise.exe`, `spacewise-cli.exe`) and their folder | If replaced, foreign code runs as the user, also from the scheduled task (REQ-059, REQ-070). |
| AC6 | Scheduled tasks in the `\Spacewise\` folder and their definition file | A tampered task would clean with nobody watching (REQ-067, REQ-068). |
| AC7 | Embedded table of known hashes and compiled list of publishers | Decides which external tool counts as "verified" (REQ-073, REQ-075). |
| AC8 | Rule seed and protected-path list, embedded in the binary | Decide what may be deleted and what never (REQ-019, REQ-030). |
| AC9 | CI and repo secrets (future production signing, `GITHUB_TOKEN`) | Allow publishing a malicious release (REQ-045, REQ-063). |
| AC10 | WebView2 data folder (`EBWebView`) | Embedded browser state; in portable mode it lives in `data\` (REQ-079). |

## 3. Attackers

| Id | Attacker | What they can do | What they cannot do |
|----|----------|------------------|---------------------|
| AT1 | File or folder with a malicious name | Reach the disk through a download, a zip, a cloned repo or a USB stick, and make the app display or process that name (HTML, templates, bidi characters, extremely long paths, reserved names, ADS). | Run code by itself. |
| AT2 | Another local process without admin | Another standard account on the machine, or a low-integrity or AppContainer process in the same session. Can write to shared folders (`C:\` root if its ACL allows it, `C:\ProgramData`, `C:\Users\Public`, folders on a USB stick) and create named objects. | Write to the user's `%USERPROFILE%` or `%LOCALAPPDATA%`, or to their `HKCU`. |
| AT3 | Compromised release or dependency | A malicious crate, npm package or GitHub Action; a stolen GitHub account or CI secret; a freshly published, poisoned tool package. | Sign with the updater key unless they stole it. |
| AT4 | Network | Intercept, redirect or block the update check (public Wi-Fi, poisoned DNS, proxy). | Break TLS with valid certificates from a trusted CA (out of scope). |
| AT5 | External tool tampered with or spoofed on the `PATH` | A fake `npm.cmd`, `uv.exe` or `node.exe` in a `PATH` folder or in the working directory, a modified npm/pip package, a corepack shim, an nvm4w junction pointing elsewhere, environment variables or configuration files that change what the tool runs. | Change files inside a folder the user cannot write to. |

**Out of scope** (stated so as not to overpromise):

- An **administrator** or `SYSTEM`: can change any binary, the registry and ACLs.
- **Code already running as the user** (malware in their medium-integrity session): can write to
  `%LOCALAPPDATA%`, the per-user install folder, `HKCU`, the user's tasks and `spacewise-cli.exe` itself; no check
  in the app stops it. Spacewise is not an antivirus.
- Physical access, kernel, firmware and unpatched flaws in Windows or WebView2.

## 4. Honest scope of tool verification (REQ-073 to REQ-076)

External tool verification (Authenticode signature with the expected publisher, full-package hash table, three
states and confirmation in manual mode) **protects against tools tampered with or spoofed on the `PATH`** (AT5):
a fake `.exe` placed earlier on the `PATH`, a modified `npm-cli.js` or `lib\*.js`, a package with extra files, a
shim pointing elsewhere, a freshly published poisoned version.

**It does not protect against an attacker who already runs code as the user**: that attacker can change the
tool's user configuration, the task file, Spacewise's settings or the `spacewise-cli.exe` of the per-user install
itself. Nor does it verify everything the tool loads: the Python standard library and the .NET SDK DLLs are not
verified (see residual risks). Verification reduces the risk of launching something other than expected; it does
not remove it.

## 5. Trust boundaries

| Id | Boundary | Untrusted side → trusted side |
|----|----------|-------------------------------|
| F1 | WebView ↔ IPC ↔ engine | UI JS code (which displays AT1 names and may come from an AT3 dependency) → Rust IPC commands → engine. |
| F2 | Updater | Network and GitHub Releases (AT3, AT4) → Rust update module → installer. |
| F3 | Installer and uninstaller | Downloaded NSIS package, download folder, CLI `ExecWait` → per-user install folder. |
| F4 | File system | Disk tree, reparse points, cloud files, volumes (AT1, AT2) → scanner and cleaner. |
| F5 | Child process (external tools) | `PATH`, environment, working directory, tool configuration and files (AT5) → command executor. |
| F6 | Task Scheduler and unattended CLI | Task definition file, Windows Task Scheduler, named mutexes (AT2) → `spacewise-cli`. |
| F7 | Supply chain and CI | Crates, npm packages, Actions, tool registries (AT3) → build, hash table and release. |
| F8 | Local data and portable mode | Data folder (`%LOCALAPPDATA%\Spacewise\` or `data\` next to the `.exe`), `portable` file and settings (AT2) → app and CLI. |

F1 to F4 are the ones REQ-055 names; F5 to F8 split out parts that hang off those four in the specification, so
every threat has a clear home.

## 6. STRIDE threats per boundary

### F1 — WebView ↔ IPC ↔ engine

| Id | STRIDE | Attacker | Threat | Mitigation | REQ | Task |
|----|--------|----------|--------|------------|-----|------|
| F1-1 | E | AT1 | A name like `<img src=x onerror=…>` runs JS in the UI (XSS) and, from there, calls IPC commands. | Text always escaped (list, explorer, tooltip, SVG, `title`, `aria-label`); `dangerouslySetInnerHTML` and `innerHTML` banned by lint; CSP without `unsafe-eval` or `unsafe-inline` in `script-src`. | REQ-056 | T28, T20, T34 |
| F1-2 | S | AT1 | Bidi (U+202E, LRI…) or control characters make `gpj.exe` look like `exe.jpg` and the user confirms something it is not. | Control and bidi characters are shown neutralized; the preview shows the absolute path. | REQ-056, REQ-026 | T28, T31, T34 |
| F1-3 | E | AT3 | A compromised npm dependency runs JS in the UI and tries to read or write files or start processes. | Minimal capabilities: only the app's own commands and only for the main window; no `fs`, `shell`, `http` or `opener` plugins. | REQ-057 | T20, T23 |
| F1-4 | T | AT1, AT3 | Malicious JS sends a path, pattern or command over IPC to delete whatever it wants. | Cleanup orders only carry `plan_id` and candidate ids; the backend rejects ids outside the stored plan; no IPC type has path fields (`run_cleanup`, `export_oplog`, `confirm_unknown_tool`). | REQ-026, REQ-034, REQ-076 | T17, T20 |
| F1-5 | E | AT1, AT3 | Malicious JS requests permanent deletion for a rule that does not allow it. | The engine decides permanent deletion from the rule in the embedded seed, never from an IPC flag; only 13 `seguro` + `regenerates` rules allow it. | REQ-050 | T13, T14, T15 |
| F1-6 | E | AT1, AT3 | Malicious JS skips the double confirmation of permanent deletion or approves an "unknown version" tool without the user seeing it. | Partial: the reach is limited to the 13 rules of F1-5 and to tools of the stored plan with their hash. The second confirmation of permanent deletion and the tool approval are shown by Rust in a native Windows dialog (`TaskDialogIndirect`, "Cancel" as default) that the JS cannot press; without it nothing is deleted or stored (user decision of 2026-12-02). | REQ-050, REQ-076 | T20, T31 |
| F1-7 | D | AT1, AT3 | Huge arguments (1 MB string, 10⁶ ids) or a panic in a command bring the app down. | Size, enum and id validation in Rust with a typed error; panics caught at the IPC boundary. Panic protection depends on `panic = "unwind"` in the release profile, and `async` commands must not use `block_on` (risk of the panic «Cannot start a runtime from within a runtime»; T23 A1 in progress, A5 fixes the comment in `guard.rs`). | REQ-057, REQ-061 | T20 |
| F1-8 | I | AT1, AT3 | Malicious JS sends paths (personal data) to a server. | CSP `connect-src ipc: http://ipc.localhost` with no remote domains; no remote content; navigation and `window.open` blocked; no `http` plugin; WebView2's own connections cut with `additionalBrowserArgs`. | REQ-048, REQ-056 | T20, T38 |
| F1-9 | E | AT2 | Another process launches a second instance with arguments (`C:\`, `--clean`, `spacewise://…`) so the first one acts. | Second-instance arguments only bring the window to the front. | REQ-064 | T21 |
| F1-10 | E | AT3 | Devtools open in release allow running arbitrary JS in the UI. | Devtools disabled in the release build. | REQ-056 | T20 |
| F1-11 | R | AT1, AT3 | A cleanup started from the UI leaves no trace of what was requested. | JSON Lines operations log with rule, path, action and result, also in dry-run and for the tool verification state. | REQ-034, REQ-076 | T17, T40 |
| F1-12 | E, T | AT1, AT3 | `delete_local_data` does not go through a native dialog: a compromised JS can delete the operations log, the approvals and the settings without the user seeing it. `delete_local_data` also removes the user's scheduled tasks (except in the portable build). | Accepted residual risk (§8, item 13): the damage is limited to the user's own local data. The operation is serialized with the cleanup mutex (T23 A2, in progress). | REQ-034, REQ-049, REQ-078 | T21 |
| F1-13 | E | AT4, AT3 | The release notes in `latest.json` are untrusted text and could be rendered as HTML (XSS). | The UI always renders them as text, like F1-1 (T28). | REQ-056, REQ-052 | T28 |
| F1-14 | E | AT1, AT3 | Malicious JS uses `open_settings` to open something else through the shell (an `.exe`, a URL, a foreign protocol) or to launch Settings pages at will. | Closed list: the command only takes the id of a candidate of the loaded scan and the backend reads `settings_uri` from **its rule** in the embedded seed; the frontend never sends the string. `settings_uri` is validated when the rules load (`ms-settings:` followed only by `[a-z0-9-]`; if it does not match, the rule does not load) and validated again right before `ShellExecuteW`, with no `opener` plugin. An unknown candidate, no scan or no URI gives a typed error and nothing is opened. The seed has only two pages (`ms-settings:storagesense`, `ms-settings:appsfeatures`), which run nothing by themselves. | REQ-022, REQ-057 | T20, T42 |
| F1-15 | E | AT1, AT3 | Malicious JS uses `open_releases_page` to open a URL of its choice in the browser (phishing, download). | The command has no arguments and opens the compiled constant `RELEASES_PAGE` with `ShellExecuteW`; never a URL from the frontend or from `latest.json`. It only works in the portable build (the installed one answers `Rejected`). | REQ-057, REQ-079 | T42 |
| F1-16 | D | AT1, AT3 | Malicious JS calls `app_ready` or `splash_painted` to show the window early or repeatedly. | The command takes no argument or data; it shows the `main` window only the first time (later calls do nothing) and the capability limits it to that window. Both commands share the same one-time flag. A 3 s deadline shows it anyway if the splash script never reports. | REQ-057 | T39 |
| F1-17 | E | AT1, AT3 | Malicious JS uses `open_in_explorer` to show in Explorer a path outside the scan (a user folder, a network or device path) or to launch something through the shell. | The UI sends only the scan id and the node id, never a path: the backend resolves the path from the tree of the last scan and validates it again as an absolute drive path (`X:\...`, no UNC or device prefix, no control characters or characters Windows forbids). It uses `SHOpenFolderAndSelectItems` (no `opener` plugin, no `cmd.exe`, no new process or command line), which only opens an Explorer window with the item selected: it runs, deletes and reads nothing. An old scan, no scan or an unknown node gives a typed error and nothing opens. | REQ-057 | T20 |
| F1-18 | E | AT1, AT3 | Malicious JS uses `open_cloud_storage` to open a URL of its choice in the browser. | The command only takes the drive letter. The backend checks that it is a known cloud virtual drive and opens that provider's page, a compiled constant from a closed list. It never accepts a URL from the frontend. | REQ-028 (0.4) | T6 |
| F1-19 | E | AT1, AT3 | Malicious JS uses `open_recycle_bin` to open another folder or start a program. | The command has no arguments: it opens the Windows Recycle Bin by its fixed system name and neither deletes nor restores anything. | REQ-025 (0.4) | T5 |
| F1-20 | T | AT1, AT3 | Malicious JS, or a renumbered list of recommendations, makes a cleanup act on folders other than the confirmed ones. | The engine drops every plan when the exclusions change and requires the live scan. The UI ties each plan to the revision of the list it was made from and does not retry with another one. An administrator rule is accepted only with all its folders. `get_plan_files` takes a plan and an item, never a path. | REQ-003, REQ-008, REQ-011 (0.4) | T22 |
| F1-21 | D, T | AT1, AT3 | Malicious JS uses `empty_recycle_bin` to empty the bin of another drive or without permission. | It only takes a letter, which must be a listed local volume. It always asks the native dialog, with drive and size; then it checks the serial number and that there is no more than what was shown. | REQ-012 (0.4) | T2 |
| F1-22 | T, I | AT1, AT3 | Malicious JS uses `start_cloud_scan` to clean or download cloud files, or `revoke_approved_tool` to grant permissions. | The cloud map yields no candidates and no cleanup accepts it as origin; it only reads names and sizes. `revoke_approved_tool` only removes permissions. | REQ-013, REQ-029 (0.4) | T6, T3 |

### F2 — Updater

| Id | STRIDE | Attacker | Threat | Mitigation | REQ | Task |
|----|--------|----------|--------|------------|-----|------|
| F2-1 | S, T | AT4 | A network attacker serves a fake `latest.json` or package. | HTTPS only to the fixed endpoint. Download redirects are not filtered by domain (accepted risk, T23 A3): the integrity guarantee is the minisign signature, not the domain list. Package signature checked against the public key in the configuration before installing; package with an altered signature → rejected. | REQ-046, REQ-058 | T24 |
| F2-2 | T | AT4, AT3 | Downgrade to an old version with known flaws. | Never installs an equal or older version. | REQ-058 | T24 |
| F2-3 | E | AT3 | Theft of the updater private key to sign a malicious update. | The key is not in the repo: encrypted secret of the `release` environment of GitHub, which only `v*` tags can use, and DPAPI locally; Gitleaks in CI. In `release.yml` the key is only in the `env` of the signing step (`tauri signer sign` over the already built installer and portable zip), never in that of `pnpm tauri build`, which runs third-party code (vite, its plugins, the `build.rs` files); `scripts/check-signing-key.mjs` checks this in `check:scripts`. Residual risk if CI and key are stolen together (§8). | REQ-046, REQ-058, REQ-063 | T24, T2 |
| F2-4 | E | AT4 | An update is installed without the user asking. | Always asks before downloading and installing. | REQ-052 | T24, T32 |
| F2-5 | I | AT4 | The check leaks machine or user identifiers. | No identifiers or telemetry; disabled = zero requests. | REQ-048, REQ-052 | T24, T39 |
| F2-6 | D | AT4 | The network fails or returns garbage and the app blocks or hangs parsing. | Network failure without a blocking error and a 20 s time limit on the check. The updater plugin (2.14.1) cannot limit the size of `latest.json` and parses it whole; `evaluate_manifest` (with a 256 KiB cap) is only the tested model, not the real path. The impact of a huge manifest is memory only, bounded by the timeout; the manifest comes from a fixed GitHub endpoint. | REQ-052, REQ-062 | T24 |
| F2-7 | S | AT4, AT3 | In portable mode, a tampered `latest.json` makes the button open a phishing URL. | The URL opened is a compiled constant, never the one from `latest.json`; it is opened from Rust with `ShellExecuteW`, without the `opener` plugin. When the release brings a signed portable package, the portable version downloads it only after the native confirmation, checks its signature and that it names that version, and only swaps three executables with fixed names. | REQ-079, REQ-057 | T42 |
| F2-8 | E | AT1, AT3 | The UI calls URL opening with a path or a `file://` to launch a program. | No `opener` plugin; `ShellExecuteW` only receives the constant; no IPC command carries a URL. | REQ-057, REQ-079 | T20, T42 |

### F3 — Installer and uninstaller

| Id | STRIDE | Attacker | Threat | Mitigation | REQ | Task |
|----|--------|----------|--------|------------|-----|------|
| F3-1 | T, E | AT2 | Another user replaces the installed binary or plants a DLL in the install folder. | Per-user install in a folder without write access for other users (checked with `icacls`). | REQ-059 | T35, T39 |
| F3-2 | E | AT1, AT2 | A DLL planted in the current directory or next to the `.exe` (e.g. in the download folder) is loaded by the binary, also through static imports resolved before the app's code runs. | `SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)` and `SetDllDirectoryW("")` at startup, also in the CLI; both `.exe` files linked with `/DEPENDENTLOADFLAG:0x800` (static imports only from System32) and `/DELAYLOAD` for DLLs that are not KnownDLLs; checked with `dumpbin /headers` (`DependentLoadFlag 800`) and with a canary `version.dll` next to the `.exe` that is not loaded. As of T23 those flags are not yet in place; the verification with `dumpbin` in T35 closes them. The NSIS installer's own DLL search remains a residual risk (§8). | REQ-059, REQ-070 | T1, T20, T35 |
| F3-3 | S | AT3, AT4 | A fake installer poses as Spacewise. | Authenticode signature with timestamp; `SHA256SUMS` and SBOM in the release; the release says if it lacks a production signature; the test certificate never signs anything published. | REQ-044, REQ-045, REQ-063 | T35, T36 |
| F3-4 | E | AT2 | The installer hook kills unrelated processes while waiting for the CLI. | `wait-idle` only terminates processes whose image is exactly the path of the installed `spacewise-cli.exe`, never by name nor itself; exit code 4 aborts. | REQ-072 | T18, T35 |
| F3-5 | T | AT2 | An update overwrites a running CLI and leaves a half-installed copy. | Wait of up to 60 s on the `cli-running` mutex and bounded termination before copying. | REQ-072 | T18, T35 |
| F3-6 | D | AT2 | The uninstaller deletes unrelated tasks or leaves Spacewise's behind. | `tasks remove-all` only touches the `\Spacewise\` folder and only the current user's tasks (filter by `UserId`); an error in one task does not stop the others (T23 B4, in progress); in update mode it does not delete tasks. | REQ-072 | T22, T35 |
| F3-7 | E | AT2 | The installer asks for elevation or installs for all users. | Per-user NSIS, `asInvoker`, no UAC; rejects Windows older than 19045 or 32-bit. | REQ-036, REQ-053 | T35 |
| F3-8 | T | AT1, AT2 | The app leaves persistent hooks (autostart, service) someone could hijack. | No `Run` entry, service or resident process. | REQ-072 | T22, T35 |

### F4 — File system

| Id | STRIDE | Attacker | Threat | Mitigation | REQ | Task |
|----|--------|----------|--------|------------|-----|------|
| F4-1 | T, E | AT2 | Between preview and deletion a candidate folder is swapped for a junction to another folder with files (TOCTOU). | Revalidation right before each item with a `FILE_FLAG_OPEN_REPARSE_POINT` handle, final path, `(VolumeSerial, FileId)` equal to the preview's and same volume; permanent deletion on that same handle. | REQ-031 | T14, T15 |
| F4-2 | T | AT1, AT2 | A junction or symlink inside a candidate folder takes deletion outside (the BleachBit case). | Cleanup never enters a reparse point: it deletes the link, never its target. | REQ-032 | T14 |
| F4-3 | E | AT1 | A rule or a name leads to deleting a system or profile path. | Compiled, non-editable protected-path list; normalized comparison (`\\?\`, 8.3, NTFS upper-casing, trailing dots and spaces); paths with an ADS `:` rejected. | REQ-030, REQ-031 | T10, T14 |
| F4-4 | T | AT1 | Deleting inside OneDrive or Google Drive deletes the cloud copy. | Cloud files are never opened or deleted; sync roots are protected. | REQ-010, REQ-033 | T7, T10, T14 |
| F4-5 | T | AT2 | A USB stick or a folder-mounted volume changes what gets deleted. | Deletion on "fixed" class volumes and, for file rules without admin, on removable NTFS drives with an active Recycle Bin: only to the Recycle Bin, after a native confirmation that names the drive, with letter and volume serial checked again (F4-14). Network drives never (F4-15). Always on the same volume as the rule root. | REQ-001, REQ-031, REQ-098, REQ-099 | T5, T14 |
| F4-6 | T | AT1 | Windows permanently deletes what exceeds the Recycle Bin quota. | Cancelled with `IFileOperationProgressSink` and left as `NotRecycled`; never a silent permanent deletion. | REQ-028 | T15 |
| F4-7 | D | AT1, AT2 | Pathological trees (1,000 levels, paths over 32,767 characters, reparse-point loops, millions of entries) exhaust memory or hang the scan. | Maximum depth, truncated paths flagged, no recursion into reparse points, bounded memory. | REQ-061, REQ-041 | T6, T8, T9 |
| F4-8 | I | AT1 | Folders without permission make the scan fail or lie. | Marked "no access" and the scan continues. | REQ-005 | T6 |
| F4-9 | T | AT1 | Bookmark paths in settings point outside what is expected. | Resolution and validation of rule and bookmark roots. | REQ-020, REQ-062 | T12, T21 |
| F4-10 | R | AT1, AT2 | A skipped or deleted item is not logged. | Every item (skipped, recycled, deleted, `NotRecycled`) has its log line. | REQ-031, REQ-034 | T14, T17 |
| F4-11 | T | AT1 | A candidate folder is deleted together with its protected descendants (`.git`, `.env*`, `secrets`, profiles) or cloud descendants, or the root of a rule (e.g. `%TEMP%`) is deleted whole. | Mitigated (T19 H1-H3): protected and cloud descendants are never deleted with their folder, and the root of a rule is only emptied, never removed. | REQ-028, REQ-030, REQ-033 | T13, T14, T15 |

### F5 — Child process (external tools)

This boundary collects the injection paths of finding 2 in `plan-review-2.md`. Each path has its own row.

| Id | STRIDE | Attacker | Injection path or threat | Mitigation | REQ | Task |
|----|--------|----------|--------------------------|------------|-----|------|
| F5-1 | S | AT5 | Fake `.exe` earlier on the `PATH`, in a relative or empty `PATH` entry, or in the current directory. | Own lookup only in absolute `PATH` directories; never the current directory or the app's; Authenticode with the expected publisher or a hash from the table. | REQ-024, REQ-073 | T16, T40 |
| F5-2 | E | AT5 | `.cmd`/`.bat` launched through `cmd.exe` with badly escaped arguments (BatBadBut, CVE-2024-24576). | A `.cmd`, `.bat` or `.ps1` is never launched; JS tools are launched with `node.exe` and the absolute path of the entry JS. | REQ-024, REQ-074 | T16 |
| F5-3 | T | AT5 | `npm-cli.js`, a `lib\*.js` or a file added to or removed from the JS package or `site-packages\pip\`. | Full package checked against the per-version list of paths and SHA-256; a reparse point inside the package → "untrusted". | REQ-074, REQ-075 | T40, T41 |
| F5-4 | T | AT5 | Changing a JS package file between verification and `node` reading it (TOCTOU). | Handles opened with `FILE_SHARE_READ` only, kept open until the child exits. This is a mitigation, not a residual risk. | REQ-074 | T40 |
| F5-5 | S | AT5 | A `PATH` junction (e.g. nvm4w's) pointing to another `node.exe`, or the target changed after verification. | Final path via `GetFinalPathNameByHandleW` on a handle without write sharing; the real target is verified and launched. | REQ-073 | T40 |
| F5-6 | S | AT5 | Corepack shim for `pnpm`/`yarn` that downloads or runs another version. | Corepack is never launched; the real package is looked up in the corepack cache and verified the same way; if absent, "unknown version". | REQ-074, REQ-077 | T16, T40 |
| F5-7 | E | AT5 | `NODE_OPTIONS=--require x.js` in the inherited environment. | Environment built from scratch with an allow-list; `NODE_OPTIONS` never gets in; one test per variable. | REQ-077 | T16, T19 |
| F5-8 | E | AT5 | `NODE_PATH` makes `node` load modules from another folder. | Excluded from the child's environment. | REQ-077 | T16, T19 |
| F5-9 | E | AT5 | Inherited `npm_config_*` (`userconfig`, `globalconfig`, `cache`, `prefix`…) change what `npm` does. | No inherited `npm_config_*`; only the compiled fixed values. | REQ-077 | T16, T19 |
| F5-10 | E | AT5 | `DOTNET_STARTUP_HOOKS`, `DOTNET_ROOT` or another `DOTNET_*` load code into `dotnet`. | No `DOTNET_*` gets in. | REQ-077 | T16, T19 |
| F5-11 | E | AT5 | `global.json` in the working directory or an ancestor selects another SDK. | Own empty working directory `%LOCALAPPDATA%\Spacewise\run\<uuid>\`; if an ancestor has `global.json`, the rule is skipped with a reason. | REQ-077 | T16 |
| F5-12 | E | AT5 | `PYTHONPATH`, `PYTHONSTARTUP` or another `PYTHON*` load code into `python`. | No `PYTHON*`; `python.exe -I -S -B`. | REQ-077 | T16, T19 |
| F5-13 | E | AT5 | The working directory enters `sys.path` with `-m pip` and a fake `pip.py` is loaded. | `-I` and a fixed compiled `-c` with `runpy.run_module("pip")`; own empty working directory. | REQ-077 | T16 |
| F5-14 | E | AT5 | `.pth` or `sitecustomize.py` in `site-packages`, or `.pyc` from `__pycache__`. | `-S`, `-B` and `-X pycache_prefix=<empty folder>`; `site-packages` added with `sys.path.append` (at the end, without shadowing the standard library); the path goes in `SPACEWISE_PIP_SITE`, never in the `-c` text. | REQ-077 | T16 |
| F5-15 | E | AT5 | `.yarnrc`/`.yarnrc.yml` with `yarn-path` launches another JS. | Neutral working directory; `YARN_IGNORE_PATH=1`; for `yarn`, a `.yarnrc`/`.yarnrc.yml` in an ancestor blocks the launch and the review names the file. Exception: the `.yarnrc` in `%USERPROFILE%` when it fits in 64 KiB and only has empty lines, comments and `lastUpdateCheck <number>`, which `yarn` writes by itself. It is a closed list because `yarn` reads the file again as YAML when its own grammar fails. | REQ-077 | T16 |
| F5-16 | E | AT5 | `packageManager` in a `package.json` with corepack, or pnpm's `manage-package-manager-versions`, switches version. | Corepack is never launched; `npm_config_manage_package_manager_versions=false`; `package.json` with `packageManager` (for `npm`, `pnpm` and `yarn`) or `pnpm-workspace.yaml`, `.pnpmfile.cjs` or `.pnpmfile.mjs` (for `pnpm`, which runs the last two) in an ancestor blocks the launch. | REQ-074, REQ-077 | T16, T40 |
| F5-17 | E | AT5 | Project `.npmrc` in an ancestor of the working directory. | For `npm`, `pnpm` and `yarn`, ancestor check up to the drive root: if one is found, the tool is not launched. Each tool only checks the files it reads. Explicit exception: `%USERPROFILE%\.npmrc` (residual risk §8). | REQ-077 | T16 |
| F5-18 | E | AT2, AT5 | Python or .NET installed in a user-writable folder load `Lib`/`encodings` or `sdk` DLLs without verification. | Launched only if neither the final folder nor `Lib`/`sdk` are writable by the current user (`AccessCheck` with inheritance); otherwise "unknown version". | REQ-074, REQ-077 | T16, T40 |
| F5-19 | I, E | AT5 | The child inherits app handles (files, registry, pipes) or opens a console. | No inherited handles (`PROC_THREAD_ATTRIBUTE_HANDLE_LIST`, null `stdin`), `CREATE_NO_WINDOW`, no shell. | REQ-024 | T16 |
| F5-20 | D | AT5 | The tool hangs and blocks the cleanup. | Timeout with kill. | REQ-024 | T16 |
| F5-21 | T | AT3 | A freshly published poisoned version enters the hash table. | Pinned list in `versions.json`; the weekly proposal only adds versions published at least 7 days before, and in a PR made by hand a person checks that; integrity against the `sha512` of npm or the `sha256` of PyPI, GitHub and Node (the latter also with a GPG signature); deterministic table; PR without auto-merge, listing what enters and leaves; CI and the release regenerate the table and compare it. A version leaves only when over 12 months old and outside the last 3 of its branch, and an `npm` leaves both its variants or none. | REQ-075, REQ-063 | T41, T35 |
| F5-22 | S | AT5 | Certificate revocation cannot be checked offline. | Stays "unknown version" with a reason; skipped when unattended. | REQ-073, REQ-076 | T40 |
| F5-23 | E | AT5 | An "untrusted" or "unknown version" tool runs with nobody watching. | "Untrusted" never runs; "unknown version" asks for confirmation in manual mode, only for that hash, and is skipped unattended. | REQ-076, REQ-068 | T40, T18, T31 |
| F5-24 | R | AT5 | No record of which binary was launched. | State, reason and SHA-256 in the operations log; the preview shows the absolute path and the exact command line. | REQ-024, REQ-076 | T16, T40, T31 |
| F5-25 | T | AT5 | Windows strips trailing dots and spaces from each name (and treats `CON`, `NUL`, `COM1`... as devices) when the path has no `\\?\` prefix: the signature of `...\v22.\node.exe` is verified and `CreateProcessW` launches `...\v22\node.exe`; or `x.` is checked by handle and the shell sends `x` to the Recycle Bin. | Shared `win_names::is_altered_by_windows`: a final path with a component ending in `.` or a space, or with a reserved name, is `Untrusted` in tool verification and `UnsupportedPath` for the Recycle Bin, touching nothing. | REQ-073, REQ-028 | T40, T15 |
| F5-27 | T | AT5 | A pnpm store (`X:\.pnpm-store\vN`) prepared by another account so that pnpm deletes outside it, with a junction or with a name pnpm does not recognise. | The path only goes in `--store-dir` when it is exactly `v3`, `v10` or `v11` where pnpm keeps its stores, and only to the pnpm that reads that format. The store and its `files`, `index` and `links` are opened without following links, their final path is compared and they are held, with a file inside, until pnpm ends. Residual risk in §8. | REQ-012 (0.3.1) | T10 |

### F6 — Task Scheduler and unattended CLI

| Id | STRIDE | Attacker | Threat | Mitigation | REQ | Task |
|----|--------|----------|--------|------------|-----|------|
| F6-1 | E | AT2 | A scheduled task with high privileges or a stored password. | Task owned by the user, `LeastPrivilege`, `TASK_LOGON_INTERACTIVE_TOKEN`, no password, `\Spacewise\` folder. | REQ-067 | T22 |
| F6-2 | E | AT1 | Injection into a `schtasks` command line with user text. | COM API `ITaskService` (or typed generated XML); no path calls `schtasks.exe`; the action only carries the task id. | REQ-067 | T22 |
| F6-3 | T | AT1 | The CLI deletes paths passed on the command line. | `clean` only runs a plan or a task definition; a path as an argument → usage error. | REQ-066 | T18 |
| F6-4 | E | AT1 | An unattended task deletes too much (`revisar` rule, permanent deletion, abnormal growth). | By default it only scans and notifies; in "clean" mode, only chosen `seguro` rules, always to the Recycle Bin, relative per-rule brake and, since 0.3.0, only what was approved in the preview, with the approval brake (F6-11). | REQ-068, REQ-105 | T18 |
| F6-5 | T | AT2 | The task action points to another `spacewise-cli.exe`. | The CLI path comes from `InstallLocation` in `HKCU`, never from `current_exe`; the app revalidates it on start and after updating. A test launches a copy of the CLI from outside the install folder and checks that it is not registered (in progress, T23 B2). | REQ-070, REQ-079 | T22 |
| F6-10 | E, T | AT2 | `\Spacewise\` is shared by the whole machine: another user can create the folder first with hostile permissions, and an administrator can rewrite or delete others' tasks. | One subfolder per SID with its own permissions and a `UserId` filter in `list`, `correct_cli_paths` and `remove_all` (in progress, T23 B3). | REQ-067, REQ-070, REQ-072 | T22 |
| F6-6 | D | AT2 | Manual and scheduled cleanup at the same time corrupt `history.json` or the log. | `Local\Spacewise-<SID>-cleanup` mutex; rotation only while holding the mutex; an abandoned mutex is taken and logged. | REQ-078 | T17, T18 |
| F6-7 | D | AT2 | Another process creates the mutex name first and blocks cleanups. | Partial: the name includes the SID and lives in the session's `Local\` namespace, so another account in another session cannot reach it; the run is skipped with a warning, without deleting anything. Denial of service only. | REQ-078 | T17 |
| F6-8 | T | AT1 | A huge or malformed task or settings file. | Size limits before parsing and validation; on failure, defaults with a reason. | REQ-062 | T11, T21 |
| F6-9 | R | AT1 | An unattended run leaves no record. | Result in `scheduled\`, toast with a summary, operations log. | REQ-069, REQ-034 | T18 |

### F7 — Supply chain and CI

| Id | STRIDE | Attacker | Threat | Mitigation | REQ | Task |
|----|--------|----------|--------|------------|-----|------|
| F7-1 | T | AT3 | A malicious npm package runs scripts on install. | Hardened pnpm: `ignoreScripts`, `minimumReleaseAge`, `allowBuilds`, `verifyStoreIntegrity`, exact versions; Socket ≥ 0.7 per direct dependency. | REQ-047 | T1, T2 |
| F7-2 | T | AT3 | A crate or package with a known security advisory. | `cargo-deny`/`cargo-audit` and `pnpm audit` in CI; crates.io as the only source. | REQ-063 | T2 |
| F7-3 | T | AT3 | A GitHub Action changed under its tag. | Actions pinned by SHA; CI script that enforces it. | REQ-063 | T2 |
| F7-4 | E | AT3 | An over-privileged `GITHUB_TOKEN` publishes or merges code. | `contents: read` by default; write only in the release job and the table job; the table PR is never merged automatically and runs CI triggered by hand. | REQ-063, REQ-075 | T2, T41 |
| F7-5 | I | AT3 | Secrets or personal data in the public repo. | Gitleaks/GitGuardian; CI check against `C:\Users\<name>`; personal inventory in ignored `docs/private/`; paths from the environment, never literals. | REQ-051, REQ-058 | T1, T2 |
| F7-6 | R | AT3 | A release cannot be checked against its code. | Reproducible CI builds, `SHA256SUMS`, CycloneDX SBOM, hash table regenerated and compared. | REQ-063, REQ-075 | T35 |
| F7-7 | E | AT3 | The test certificate signs a published artifact. | The test certificate never enters CI; without a production signature, the notes say so. | REQ-044 | T35 |
| F7-8 | E | AT3 | `unsafe` or `unwrap` on paths reachable with external input open memory corruption or crashes. | `unsafe` only in `ffi` modules with `SAFETY`; `forbid(unsafe_code)` elsewhere; clippy with `unwrap_used`/`expect_used`. | REQ-061 | T1, T2, T20 |

### F8 — Local data and portable mode

| Id | STRIDE | Attacker | Threat | Mitigation | REQ | Task |
|----|--------|----------|--------|------------|-----|------|
| F8-1 | I | AT2 | Another user reads the operations log or the last scan (personal paths). | Data only in `%LOCALAPPDATA%\Spacewise\` (or portable `data\`) with the profile ACL, no ACEs for others; no secrets or telemetry. | REQ-060, REQ-049 | T21, T42 |
| F8-2 | D | AT1 | The log or the operations log grow without limit. | Rotation at 10 MB per file, at most 5. | REQ-060 | T17, T21 |
| F8-3 | T | AT2 | The portable `data\` is a junction or reparse point to another folder. | `portable` must be a regular file; `data\` checked with `FILE_FLAG_OPEN_REPARSE_POINT`; if it is a reparse point or not writable → clear error and exit, never a silent fallback to `%LOCALAPPDATA%`. | REQ-079 | T42 |
| F8-4 | T | AT2 | "Delete local data" follows a junction inside the data folder and deletes something else. | Deletion without following reparse points (test with a junction inside `data\`). | REQ-079, REQ-049 | T42 |
| F8-5 | T, I | AT2 | The portable zip is extracted into a folder other users can write to (drive root, shared folder, USB stick): `data\` would inherit its permissions and others could read or change settings and logs; or, worse, rename `Spacewise.exe` or `spacewise-cli.exe` (`FILE_DELETE_CHILD`), swap `data\` for their own folder after the start check, or plant a file in it during creation. | Decision of the user on 2026-12-03: the portable version starts from any folder and volume; on a personal PC, if an attacker or a virus is already inside, it does not matter where the `.exe` sits, so that risk is accepted and the DACL of the program folder does not block the start. `data\` is born with its protected DACL (`CreateDirectoryW` with the descriptor, no window between creating and protecting), and on every start the app sets its own protected DACL (no inheritance; full control only for the current user and SYSTEM). `data\` with an owner other than the user, SYSTEM or Administrators (with an elevated token Windows makes Administrators the default owner, so `data\` is created with `O:<user>` and those three are accepted), or a write ACE for another SID: only a warning in the log (best effort) and protection is attempted; no real write access (tested with a temporary file), a reparse point or a file → `DataDirUnavailable` with a reason, never a fallback to `%LOCALAPPDATA%`. On a volume without `FILE_PERSISTENT_ACLS` (FAT32/exFAT) it starts with `data\` unprotected. What is not accepted is elevating from there: `spacewise-helper.exe` is only started with administrator rights when it and its folder can be written only by the user, SYSTEM and Administrators (the same rule as the scheduled tasks); in a folder open to other accounts or on a volume without permissions, scanning and cleaning as administrator are not offered and the app says why. Another account of the PC therefore cannot swap the helper and wait for the user to accept the UAC prompt. A folder the user can write counts as closed: whoever already runs as the user gains nothing by swapping the helper until the user accepts the elevation, and only an install for the whole PC would prevent that. The portable update also renews the helper and, in a closed folder, drops an `update\` that other accounts can write. | REQ-079, REQ-060 | T42 |
| F8-6 | E | AT2 | In portable mode, a DLL planted next to the `.exe` (e.g. in Downloads) is loaded before `SetDefaultDllDirectories`. | The same linking measures as F3-2 (`/DEPENDENTLOADFLAG:0x800`, `/DELAYLOAD` and canary `version.dll`; as of T23 they are not yet in place, `dumpbin` in T35 closes them); in addition, in portable mode the `.exe` folder is not added to the DLL search. | REQ-059, REQ-079 | T35, T42 |
| F8-7 | E | AT2 | The portable version touches scheduled tasks or the Windows registry. | No tasks: the UI hides them, IPC commands return `UnsupportedInPortable`, the CLI rejects them; no writes to `HKCU`/`HKLM`; detection only reads the `HKCU` uninstall key. | REQ-079 | T42 |
| F8-8 | D | AT1 | Without WebView2 the app fails silently. | Detection before creating the window and a native message. | REQ-079 | T42 |
| F8-9 | T | AT2 | The portable and installed versions clean at the same time. | They share the cleanup mutex and the single instance. | REQ-079, REQ-078 | T42, T17 |
| F8-10 | T | AT2 | Tool working directories inside portable `data\` escape the ancestor checks. | `run\<uuid>\` stays in `%LOCALAPPDATA%\Spacewise\run\` in both modes. | REQ-079, REQ-077 | T42, T16 |

## 7. Coverage per attacker

Every attacker has at least one threat with a mitigation, REQ and task:

| Attacker | Threats (examples) |
|----------|--------------------|
| AT1 Malicious name | F1-1, F1-2, F1-4, F4-2, F4-3, F4-7, F6-3, F6-8 |
| AT2 Local process without admin | F1-9, F3-1, F3-2, F4-1, F4-5, F6-5, F6-6, F8-1, F8-3, F8-4 |
| AT3 Compromised release or dependency | F1-3, F2-3, F3-3, F5-21, F7-1 to F7-8 |
| AT4 Network | F2-1, F2-2, F2-4, F2-5, F2-6, F2-7 |
| AT5 Tampered or spoofed external tool | F5-1 to F5-26 |

And every boundary F1 to F8 has threats in §6 with their mitigation, REQ and task.

## 8. Residual risks

What remains even if everything above holds. Accepted for the MVP and reviewed in T38.

1. **Each tool's user configuration** (REQ-077): `%USERPROFILE%\.npmrc`, `pip.ini`, `NuGet.Config` and `uv.toml`
   are honoured. They can move the cache the tool cleans. The most serious case is `NuGet.Config` with
   `globalPackagesFolder` pointing to another folder: `dotnet nuget locals all --clear` would empty that folder.
   Only someone already writing to the user's profile (out of scope) or the user by mistake can change them.
   A `uv.toml`, `pyproject.toml` or `NuGet.Config` in a folder above the working directory is not checked either: it has the same
   effect and the same limit, because that folder hangs from the profile.
2. **Inheritable `%USERPROFILE%\.npmrc` and `.yarnrc`** (REQ-055, REQ-077): they are the two exceptions to the
   ancestor check. The `.npmrc` can change `npm`'s `cache`, `prefix` or registry, `yarn`'s cache folder
   (`cache-folder`) and, with `global-pnpmfile`, make `pnpm` run a file. The `.yarnrc` is only accepted without any
   option. `yarn` 1 also reads `.yarn\config` and `.config\yarn\config` from the profile, and `etc\yarnrc` and
   `etc\npmrc` next to `node.exe`, which are not checked. Only the same account can write those of the profile; a
   `node.exe` folder the user can write leaves the tool as "unknown version".
3. **Python standard library and .NET SDK DLLs not verified** (REQ-055, REQ-077): `Lib`, `encodings` and
   `sdk<version>` are loaded without a hash. Limited by launching `python.exe` and `dotnet.exe` only if those
   folders are not writable by the user; per-user Python and .NET installs end up as "unknown version".
4. **`node.exe` and the tool folder versus an administrator** (REQ-055): an admin can replace a signed
   `node.exe` with another signed by a certificate they trust, or change the folder. Out of scope.
5. **Code running as the user** (§3 and §4): can change the per-user install's `spacewise-cli.exe` (and with it
   the scheduled task), the settings, the task definitions and the tools' configuration.
6. **Updater key and GitHub account stolen together** (REQ-046, REQ-058): a signed malicious release would pass;
   what is left is the user's confirmation and, if it exists, the production Authenticode signature (REQ-045,
   pending the payment decision).
7. **Build code of Rust dependencies** (`build.rs`, procedural macros): runs at compile time with the build's
   permissions. `cargo-deny`, Socket and exact versions limit it; they do not remove it.
8. **No production signature until REQ-045 is decided**: SmartScreen will warn, and a spoofed installer can only
   be told apart by the `SHA256SUMS` published in the same release.
9. **Mutex denial of service** (F6-7): a process in the same session can hold the name and make cleanups be
   skipped. It deletes nothing.
10. **NSIS installer DLL search** (F3-2): the REQ-059 linking measures cover `Spacewise.exe` and
    `spacewise-cli.exe`, not the installer generated by NSIS. If it runs from a folder where someone planted a DLL
    (for example Downloads), the outcome depends on how NSIS restricts its DLL search. The DLL can be planted by
    a process running as the user or by an AT2 with write access to that folder.
11. **Deletion without a recheck between handle and Recycle Bin** (F4-1, H10 of the T19 checkpoint): between the handle
    check and the shell move by path, something created at that instant can go to the Recycle Bin. It is recoverable
    and only the same user can trigger it.
12. **Files planted in a verified package** (F5-4, H7 of the T19 checkpoint): the same user can create new files
    inside a package already verified. A second pass when the command ends detects them; the result is marked
    «untrusted after the fact» and the operation is not reverted.
13. **Local data deletion without a native dialog** (F1-12, T23 A2): `delete_local_data` does not go through a native
    dialog, so a compromised JS can delete the operations log, the approvals and the settings. The damage is limited
    to the user's own local data. The risk is accepted; the operation is serialized with the cleanup mutex.
    By decision of 2026-12-02 the command also removes the **current user's** Task Scheduler tasks
    (`\Spacewise\<SID>\`, same logic as `tasks remove-all`; never another account's) and the UI confirmation dialog
    warns about it (T33). Tasks are removed **before** the data is emptied, with the mutex held and the hub idle, so
    none can start mid-deletion; if removing them fails the data deletion goes on and the failure comes back in
    `tasks_failed`. A compromised JS calling the command also loses the user's own scheduled tasks.
14. **A pnpm store changed while it is pruned** (F5-27): another account that can write to the root of the drive can
    add or move subfolders of the store while pnpm walks it and, with exact timing, put a junction in their place: pnpm
    would delete the user's files in its target. It only happens in a cleanup started by hand: the rule never runs
    unattended. It is the same race as running `pnpm store prune` by hand; it cannot be closed from outside pnpm.

## 9. Threats without complete mitigation (raised to the main session before T20)

1. **Confirmations that live only in the UI** (F1-6): the double confirmation of permanent deletion (REQ-050) and
   the approval of an "unknown version" tool (`confirm_unknown_tool`, REQ-076) are given by the UI. Compromised
   JS (an AT3 npm dependency or an XSS that slips past REQ-056) can call `run_cleanup` with `permanent_ids` or
   `confirm_unknown_tool` without the user clicking. The damage is bounded (13 regenerable rules; a tool from the
   stored plan with its hash), but there is no confirmation the JS cannot forge. **Proposal**: have Rust show a
   native dialog (like the one for `export_oplog`, REQ-034) for those two actions, with the list and size for
   permanent deletion and with path, hash and reason for the tool. `isolation` does not solve it (see §10).
   **Status**: closed on 2026-12-02; the user chose the native dialog, now in REQ-050, REQ-076, T20 and T31. No
   threat remains without complete mitigation.

Closed in round 4 of the plan review (2026-12-02): the portable folder writable by other users (F8-5, own DACL
for `data\` in REQ-079 and T42) and statically imported DLLs next to the `.exe` (F3-2 and F8-6,
`/DEPENDENTLOADFLAG` and `/DELAYLOAD` in REQ-059, T35 and T42). The NSIS installer's DLL search becomes a residual
risk (§8, item 10).

## 10. Decision on Tauri's `isolation` pattern (REQ-057)

**Decision: `isolation` is not used in the MVP.** The configuration uses the `brownfield` pattern (the default).

**Reason**:

- `isolation` inserts a sandboxed iframe that intercepts IPC messages and can validate or reject them in JS
  before they reach Rust. Its value lies in apps whose IPC accepts dangerous data (paths, URLs, free text) and
  that rely on the UI to filter it.
- In Spacewise that validation already lives in Rust, which is stronger: no IPC command carries paths, patterns,
  commands, URLs or rule flags (F1-4, F1-5, F2-8); arguments are validated by size, enum and id (REQ-057);
  capabilities expose no `fs`, `shell`, `http` or `opener`; the CSP bans `unsafe-eval`, `unsafe-inline` and
  remote content (REQ-056).
- It does not close the real gap (§9.1): the iframe cannot tell whether the user clicked, so malicious JS in the
  main window could still send `run_cleanup` or `confirm_unknown_tool` through it. What closes it is a native
  confirmation from Rust.
- It adds a second JS codebase to maintain and per-message encryption, without lowering any risk that is not
  already covered.

**The decision is revisited** if any of these conditions changes: an IPC command starts accepting paths, URLs or
free text; the UI loads remote or third-party content; a Tauri plugin with system access is added; or T23/T38
find a command whose Rust validation cannot be complete. Task T20 applies this decision in `tauri.conf.json`.

## 11. Requirement-to-task map

| Requirement | Tasks |
|-------------|-------|
| REQ-001, REQ-005, REQ-010 | T5, T6, T7 |
| REQ-019, REQ-020, REQ-035, REQ-062 | T11, T12, T21 |
| REQ-024, REQ-077 | T16, T19 |
| REQ-026, REQ-027, REQ-034, REQ-078 | T17, T18, T20, T31 |
| REQ-028, REQ-030 to REQ-033, REQ-050 | T10, T13, T14, T15 |
| REQ-036, REQ-044, REQ-045, REQ-053 | T35 |
| REQ-046, REQ-052, REQ-058 | T24, T32 |
| REQ-047, REQ-051, REQ-063 | T1, T2, T41, T35 |
| REQ-048, REQ-056, REQ-057 | T20, T28, T34 |
| REQ-049, REQ-060, REQ-064 | T21, T32, T42 |
| REQ-059 | T1, T20, T35 |
| REQ-061 | T6, T20 |
| REQ-065 | T36 |
| REQ-066 to REQ-072 | T18, T22, T33, T35 |
| REQ-073 to REQ-076 | T40, T41, T31 |
| REQ-079 | T42 |
| REQ-055 (this document) | T4; reviewed in T19, T23 and T38 |

## 12. Changes in 0.3.0 (`.sdd/changes/spacewise-0.3/`)

This section extends boundaries F4, F5, F6 and F8 and adds F9. Everything above still holds unless stated here.

### F4 — File system (extended)

| Threat | STRIDE | Mitigation |
|---|---|---|
| F4-10 Expert mode is used to delete system data or credentials | Tampering | Compiled System tier, always locked (REQ-089); the order sends node ids, never paths; the backend checks the tier and every descendant and revalidates per REQ-031 for each item (REQ-091) |
| F4-11 A folder is swapped for a junction between the scan and an expert-mode or duplicates order | Tampering | `FileId` + volume identity + `FILE_FLAG_OPEN_REPARSE_POINT` as in REQ-031; always to the Recycle Bin |
| F4-12 A compromised WebView turns on expert mode and orders deletions | Elevation | Turning it on needs a native TaskDialog from the backend, and so does every order (REQ-090, REQ-091); the mode turns off on exit; 50 items per order at most |
| F4-13 Dehydrating loses cloud data | Tampering | Only the `PINNED`/`UNPINNED` attributes, never delete or open; only `IN_SYNC` files in registered roots (REQ-088) |
| F4-14 Cleaning a USB drive that was swapped for another one with the same letter | Tampering | The preview's volume serial is checked during revalidation (REQ-098) |
| F4-15 Accidental permanent deletion on network drives (no Recycle Bin) | Tampering | Network drives are never actionable (REQ-099) |

### F8 — Local data (extended)

| Threat | STRIDE | Mitigation |
|---|---|---|
| F8-6 The saved scan exposes the user's file names | Information disclosure | File under `%LOCALAPPDATA%\Spacewise\scans\`, no file contents, never leaves the machine; deletable from Settings and with "Delete local data"; privacy policy updated (REQ-085) |
| F8-7 A tampered `.sws` crashes or misleads the engine | Tampering / DoS | Strict validation on load (version, sizes, SHA-256, ranges, cycles); a saved scan is read-only and cannot start a cleanup (REQ-084, REQ-085) |
| F8-8 The portable update installs a foreign zip | Tampering | Signature checked with the embedded updater public key before anything changes; atomic `.exe` swap at startup (REQ-101) |

### F5 — Child process (extended)

| Threat | STRIDE | Mitigation |
|---|---|---|
| F5-26 Finding `pip` outside `PATH` launches a program (`py.exe`, `pip.exe`, a Microsoft Store alias) or a `python.exe` that the registry or a per-user folder points to | Spoofing / Elevation | Only files are looked at; nothing is run to search. Order: `pip.exe`/`pip3.exe` in an absolute `PATH` directory (the `python.exe` of its install is used, `<inst>\Scripts\pip.exe` → `<inst>\python.exe`); when the `py` launcher is installed (`%WINDIR%\py.exe` or `%LOCALAPPDATA%\Programs\Python\Launcher\py.exe`), the interpreters it would pick from PEP 514 (`HKCU`, then `HKLM`, newest first), without launching `py.exe`; `python.exe`/`python3.exe` on `PATH`, skipping the aliases in `%LOCALAPPDATA%\Microsoft\WindowsApps` and any empty executable; `%LOCALAPPDATA%\Programs\Python\Python3*`; and PEP 514 when not looked at before. For each interpreter, its `Lib\site-packages` and then the user `site-packages` of its version (`%APPDATA%\Python\Python3XY`). Absolute paths only, never the current or the app's directory. What launches is still `python.exe -I -S -B -X pycache_prefix=… -c <fixed>` with the verified `pip` package (F5-3, F5-12 to F5-14): signature, folder permissions (F5-18; a per-user install stays "unknown version") and the package file by file. A tool that is not found skips only its rule, with a reason, in the preview, the cleanup and the scheduled task (REQ-024, REQ-074, REQ-077) |

### F6 — Task Scheduler and unattended CLI (extended)

| Threat | STRIDE | Mitigation |
|---|---|---|
| F6-11 A scheduled cleanup acts outside what the user saw: the CLI resolved `{Projects}` to the detected folder instead of the one chosen in Settings (PC test of 2026-12-12: 60 MB approved, the task was going to move 21.3 GB), or the scope diverges again for another reason | Tampering | The CLI reads the markers from the same `settings.json` and with the same function as the app (`MarkerSettings`), next to the exclusions. When a "clean" task is saved, the backend stores as its approved set the items (rule + path + size) of this session's preview, by plan id and never with paths from the WebView; at run time it acts only on those items and the rest is skipped, logged and reported. Approval brake: if what it would move exceeds the approved total by more than max(10 %, 256 MiB), nothing moves. A "clean" task of an earlier version, with no approved set, cleans nothing until it is saved again (REQ-105) |

### F9 — Elevated helper (new)

| Threat | STRIDE | Mitigation |
|---|---|---|
| F9-1 Another process of this or another user connects to the pipe and sends admin orders | Elevation | The app creates the pipe: random name per launch, a single instance, no remote clients and an ACL only for the user's SID. The app checks that whoever connects is the process it has just started; the helper checks that the other end is its parent process and that its image is the app of its own folder (REQ-092). If UAC is accepted with another account, the ACL keeps the helper out and nothing is done |
| F9-2 A compromised app asks the helper to delete an arbitrary path | Elevation | Closed, typed protocol: only ids of `requires_admin` rules and volumes; never paths or arguments; the action of each rule and its exception to the protected list are compiled in (`crates/rules/src/elevated.rs`); system folders are not read from the environment; protected list and REQ-031 checked again inside the helper (REQ-092, REQ-093) |
| F9-3 `spacewise-helper.exe` is replaced on disk | Tampering | Per-user install under `%LOCALAPPDATA%`: the attacker would already own the user's account; UAC shows the binary path. Without paid signing UAC says "unknown publisher" (residual risk accepted by the user on 2026-12-12) |
| F9-4 The helper stays alive with admin rights | Elevation | Exits when done or after 60 s idle; the app kills it if it doesn't answer in 30 s; no elevated service or task |
| F9-5 Tampered USN records corrupt the tree | Tampering | Read only by the helper on the local volume; if `UsnJournalID` differs or there are gaps, full scan (REQ-094) |
| F9-6 Another process of the user gets hold of the pipe of a session opened to scan and sends cleanups | Elevation | The scope (drives and rules) is fixed in the command line of the helper, which is what UAC accepts; anything else is refused and ends the session, and each rule runs only once (REQ-092) |
| F9-7 A folder anybody can write to (`C:\Windows\Temp`) is left empty by a cleanup and turned into a link | Elevation | An empty `spacewise-keep-*` file that only an administrator can delete always stays: a folder with contents takes no reparse point (REQ-093) |
| F9-8 DISM or another tool runs what it extracts to a temporary folder others can write to | Elevation | `TEMP` is a randomly named folder created per launch with an ACL only for SYSTEM and Administrators; the rest of the environment is built, not inherited (REQ-093) |
| F9-9 A virtual disk in the profile is swapped for a link while it is compacted | Tampering | The folders above it are held open so they cannot be renamed, and the file is checked again before it is changed (REQ-093) |
| F9-10 The helper reads the raw disk: contents of files the user may not open, or a damaged MFT that makes it fail | Information disclosure / DoS | The volume and the disk (`\\.\X:`, `\\.\PhysicalDriveN`) are opened for reading only, with the disk number Windows gives and never outside the extent of the volume. Only the clusters of the MFT, its bitmap and its attribute lists are read; only names, sizes, dates, attributes and ids reach the app. Every offset of a record is checked (tests with records damaged byte by byte); if it cannot be understood, normal scan (REQ-094) |

| Requirement | Task |
|---|---|
| REQ-082 to REQ-085 | T1, T2, T3 |
| REQ-088 | T10 |
| REQ-089 to REQ-091 | T5, T6 |
| REQ-092 to REQ-094 | T-PC2, T-PC3 |
| REQ-098, REQ-099 | T11 |
| REQ-101 | T12 |
| REQ-105 | T-FIX-SCHED |

## 13. Changes in 0.5.0 (`.sdd/changes/spacewise-0-5/`)

Adds F10. The requirements cited are those of the 0.5.0 specification.

### F10 — App ↔ report service ↔ GitHub (new)

The app sends an error report to a service of its own on Cloudflare Workers, which creates or updates an issue of the public
repository. The GitHub token lives only in the service.

| Threat | STRIDE | Mitigation |
|---|---|---|
| F10-1 The report leaks paths, names or who the user is | Information disclosure | Closed list of fields. The message only carries fixed text of the program or a known Rust template with numbers; anything else is "message omitted". The place is relative to the project or the name of the dependency. The interface only sends a kind, never text (REQ-012) |
| F10-2 A report leaves without permission | Information disclosure | Asked the first time; the permission is read again right before connecting; "Never" deletes what is pending; going back to "Ask" turns retries into pending reports. Saving another setting cannot bring back a withdrawn permission (REQ-013) |
| F10-3 Theft of the GitHub token | Spoofing | It is not in the app, the repository or the CI: only as a secret of the service. Least permission: issues of this repository. The service writes no logs and returns no detail (REQ-014) |
| F10-4 Someone other than the app floods the repository with issues or publishes their own text | Tampering / Denial of service | An open app cannot authenticate itself, so the damage is bounded: 10 requests per minute and origin (per /64 in IPv6), 10 new issues per hour and 50 per day, counted even when GitHub fails; only known messages are published, inside a code block that cannot be closed and mentions nobody. `ENABLED` switches it off (REQ-014) |
| F10-5 The interface opens an address chosen by an attacker | Elevation of privilege | `open_link` takes an identifier from a closed list; Rust builds the address (REQ-011) |
| F10-6 The window material lets the desktop through and gets in the way of reading | Denial of service | Only the frame is translucent; the content is opaque. With high contrast or without transparency the solid one stays (REQ-017) |

**Accepted residual risk.** Whoever knows the address of the service can spend the daily quota with fake reports and make
real ones get lost. It does not touch anyone's files or data. Cloudflare sees the IP address of the sender, like any server.
