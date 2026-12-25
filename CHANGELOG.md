# Changelog

All notable changes, newest first. Versions follow SemVer; see `docs/RELEASING.md`.

## [Unreleased] - becomes 0.1.0

### Added

- Desktop app (Rust, egui): log in, pick a project and task, track time with Start and Stop, offline-first upload of time entries.
- Server (FastAPI): Owner and Members, projects and tasks, time entries.
- Web Dashboard (React) at `/dashboard`, where `/` now goes: tiles, Recent activity (latest screenshots), Timesheet, This week honeycomb with Group by, Team now (ALL) and My tasks (ME), ME / ALL tabs for the Owner. Replaces the Jinja2 Hours, Projects and Screenshots pages; only the login page stays Jinja2.
- Projects page at `/dashboard/projects`, linked in the sidebar: the Owner creates, renames and archives projects and adds, renames, completes and reopens tasks; a Member adds and completes tasks.
- `hivetime.sh`: install, update, uninstall, status and version for the desktop app, built from source with cargo.
- `hivetime --version`.
- Screenshots: one per 10-minute block while the timer runs (grim, all monitors, JPEG 1280 px wide, "Screenshot taken" notification), uploaded offline-first after their time entry; Owner sees everyone's, a Member their own; deleting one with a reason cuts its block out of the time entry; kept 90 days.

### Fixed

- Web Dashboard: a server error shows "The Dashboard could not load" instead of sending a logged-in person to the login page again and again.
