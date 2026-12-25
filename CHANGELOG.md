# Changelog

All notable changes, newest first. Versions follow SemVer; see `docs/RELEASING.md`.

## [Unreleased] - becomes 0.1.0

### Added

- Update notice: the desktop app checks for a newer `vX.Y.Z` release at start and every 6 hours, and shows a notification plus a line with the update command (Q172).
- The desktop app runs on Windows and macOS as well as Linux: idle time, activity %, screenshots and notifications on each (Q167, Q168). `hivetime.ps1` installs it on Windows; `hivetime.sh` also installs it on macOS as `~/Applications/hivetime.app` (Q170). CI checks all three systems (Q171).
- Desktop app (Rust, egui): log in, pick a project and task, track time with Start and Stop, offline-first upload of time entries.
- Server (FastAPI): Owner and Members, projects and tasks, time entries.
- Web Dashboard (React) at `/dashboard`, where `/` now goes: tiles, Recent activity (latest screenshots), Timesheet, This week honeycomb with Group by, Team now (ALL) and My tasks (ME), ME / ALL tabs for the Owner. Replaces the Jinja2 Hours, Projects and Screenshots pages; only the login page stays Jinja2.
- `hivetime.sh`: install, update, uninstall, status and version for the desktop app, built from source with cargo.
- `hivetime --version`.
- Screenshots: one per 10-minute block while the timer runs (grim, all monitors, JPEG 1280 px wide, "Screenshot taken" notification), uploaded offline-first after their time entry; Owner sees everyone's, a Member their own; deleting one with a reason cuts its block out of the time entry; kept 90 days.

### Fixed

- The idle question closes when its time entry ends (Start, Stop, Log out or Quit) and keeps the idle time. A late answer no longer cuts the next entry to 1 second or gives it activity from before its start (Q173).
- Time entries the server refused because of an activity block outside them now upload (Q173).
