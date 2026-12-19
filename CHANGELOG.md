# Changelog

What changed in each version of ShredForge, in plain words.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## [1.1.1] - 2026-12-19

### Changed

- Updated dependencies: security fixes (serde_json, url) and replacements for yanked crates.
- The release build now uses exactly the dependency versions in Cargo.lock (`cargo build --locked`).

## [1.1.0] - 2026-11-24

### Added

- **Schedule.** A new Schedule page lets Windows start a job by itself, every day, every week or every month, even when ShredForge is closed: shred the Recycle Bin, wipe the free space of a drive, or shred everything inside one folder (the folder itself stays). You confirm once, when you create the schedule; every run leaves a report, and a run that was missed starts as soon as possible. Whole drives can never be scheduled, and the usual safety rules apply to every run.
- **Small drop window.** "Small window" on the Files and folders page (or Ctrl+M) shrinks ShredForge to a small window that stays on top of your other windows. Drop files on it from anywhere; nothing is shredded until you open the list and confirm.
- **Paste paths.** Copy files in Explorer with "Copy as path" and press Ctrl+V on the Files and folders page to add them to the list.
- **Advice for SSDs and USB sticks in the confirmation.** ShredForge now tells you whether the drive supports TRIM and whether Windows has TRIM switched on (that is what really clears flash memory after a file is deleted), and warns when the chosen algorithm writes many passes, which only wears a flash drive.
- **Verification in the report.** When files are read back after shredding, the report now says how many files were checked and how many matched, instead of only the amount of data.
- **Command line:** `--shred-contents <folder> --yes` shreds everything inside a folder and keeps the folder. `--run-schedule` and `--remove-schedules` are used by the Schedule page and the uninstaller.
- This changelog, also included in the installer and the portable ZIP.

### Changed

- Folders get their dates reset to 1 January 1980 before they are renamed and removed, the same as files, so the leftover record says nothing about when the folder was used.
- The Reports page picks up reports written by scheduled jobs while the window is open.
- Uninstalling ShredForge removes its scheduled jobs from Windows.
- Ctrl+1 to Ctrl+8 switch pages (Schedule is the new fifth page).

### Fixed

- **Kurdish, Arabic, Persian and Hebrew file names** were drawn as separate letters in the wrong order. They now appear joined and right to left, as in Explorer, in the list, the confirmation, the progress view and the reports.
- **Files with a second name (hard links)** now get the warning the README always promised: the report says that the shared data was overwritten and that the other name now leads to an empty file.
- **Free space wipe on a compressed drive.** With an algorithm that writes zeros, Windows compressed the temporary files to almost nothing, so the free space was never really filled. The temporary folder is now kept uncompressed.
- The progress bar could jump backwards while shredding files that carry alternate data streams (for example files downloaded from the internet).

## [1.0.0] - 2026-11-16

First release.

- Shred files and folders: overwrite in place, including slack space and alternate data streams, then rename, reset dates, truncate and delete. Links are removed, never followed.
- Wipe free space, whole volumes and whole physical disks, with typed confirmation, verification, pause and cancel.
- Shred the contents of the Recycle Bin.
- 16 erasure algorithms plus your own pass list.
- "Shred with ShredForge" in the Explorer right-click menu.
- Erasure reports as text, HTML and JSON, with a history page.
- Command line with dry run, and a demo mode that cannot destroy anything.
- Safety rules in the engine: Windows, Program Files, user profile roots and the disk Windows runs from are always refused.
- Installer and portable ZIP; dark and light theme.

[1.1.0]: https://github.com/zheerkhalid/shredforge/releases/tag/v1.1.0
[1.0.0]: https://github.com/zheerkhalid/shredforge/releases/tag/v1.0.0
