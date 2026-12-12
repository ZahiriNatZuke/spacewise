Spacewise - portable version (no scheduled tasks)
=================================================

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
  cannot be scanned.

WHAT THE PORTABLE VERSION DOES NOT DO
- It schedules no tasks: it never creates, changes or deletes Windows Task Scheduler tasks. The
  scheduling section is hidden and spacewise-cli.exe refuses "tasks" and "clean --task".
- It does not update itself. With the check turned on it tells you a newer version exists and
  offers to open the downloads page; it downloads and installs nothing.
- It writes nothing to the Windows registry and creates no shortcuts or startup entries.

HOW TO UPDATE BY HAND
1. Download the new zip from the releases page and check its SHA256 against the SHA256SUMS file.
2. Close Spacewise and unzip the new zip over the current folder (it replaces the .exe files).
   The "portable" file and the "data" folder are kept.

If the Spacewise installer is installed on this computer, the portable version does not touch it
and shares its cleanup lock with it: they never clean at the same time.
