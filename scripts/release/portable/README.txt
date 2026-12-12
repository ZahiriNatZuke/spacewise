Spacewise - portable version
============================

This folder holds Spacewise.exe (the application), spacewise-cli.exe (the command line), spacewise-helper.exe (the helper that asks for administrator rights only when needed), LICENSE
and this text. They are the same programs the installer ships.

HOW TO USE IT
1. Unzip it into a folder of its own that is empty (for example, a new one in Documents). It can
   be in any folder or drive: Spacewise does not refuse to start because of the permissions of the
   program folder. A folder of your own is still the prudent choice.
2. Open Spacewise.exe.

WHERE IT KEEPS ITS DATA
- By default, in %LOCALAPPDATA%\Spacewise\ (like the installed version).
- To keep everything next to the program, create an empty file named "portable" (no extension)
  next to Spacewise.exe before opening it. The settings, the operations log, the log and the
  WebView2 data then go to the "data" folder beside it, and Spacewise gives it permissions for
  your user and the system only. To remove everything, close the program and delete that folder.
- On an NTFS drive "data" is protected. On FAT32 or exFAT (many USB sticks) it cannot be
  protected and stays unprotected, but Spacewise starts anyway and never saves anything outside
  its folder behind your back.
- Only NTFS drives are scanned: FAT32 and exFAT drives are listed as "Unsupported format" and
  cannot be scanned. Network drives are scanned but never cleaned.

SCHEDULED TASKS
- Only with the "portable" file, with the folder on a fixed drive (not a USB stick or a network
  drive) and in a folder only your user can write to. The tasks then use the spacewise-cli.exe of
  this folder. Otherwise the scheduling section is hidden. spacewise-cli.exe always refuses
  "tasks", and refuses "clean --task" off a fixed drive.
- If you move the folder, the tasks no longer find spacewise-cli.exe and do nothing; Spacewise
  tells you the next time you open it. Create them again in Settings.

UPDATES
- With the check turned on it tells you a newer version exists. If the release carries the signed
  portable zip, you can have it downloaded: Spacewise checks its signature with the Spacewise key,
  keeps it in the "update" folder and swaps Spacewise.exe and spacewise-cli.exe the next time you
  open it. If the swap fails, the previous programs stay.

WHAT THE PORTABLE VERSION DOES NOT DO
- It writes nothing to the Windows registry and creates no shortcuts or startup entries.

HOW TO UPDATE BY HAND
1. Download the new zip from the releases page and check its SHA256 against the SHA256SUMS file.
2. Close Spacewise and unzip the new zip over the current folder (it replaces the .exe files).
   The "portable" file and the "data" folder are kept.

If the Spacewise installer is installed on this computer, the portable version does not touch it
and shares its cleanup lock with it: they never clean at the same time.
