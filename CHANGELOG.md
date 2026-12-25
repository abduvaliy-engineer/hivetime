# Changelog

All notable changes, newest first. Versions follow SemVer; see `docs/RELEASING.md`.

## [Unreleased] - becomes 0.1.0

### Added

- Desktop app (Rust, egui): log in, pick a project and task, track time with Start and Stop, offline-first upload of time entries.
- Server (FastAPI): Owner and Members, projects and tasks, time entries.
- Web Dashboard (React) at `/dashboard`, where `/` now goes: tiles, Recent activity (latest screenshots), Timesheet, This week honeycomb with Group by, Team now (ALL) and My tasks (ME), ME / ALL tabs for the Owner. Replaces the Jinja2 Hours, Projects and Screenshots pages; only the login page stays Jinja2.
- Projects page at `/dashboard/projects`, linked in the sidebar: the Owner creates, renames and archives projects and adds, renames, completes and reopens tasks; a Member adds and completes tasks.
- Members page at `/dashboard/members`, linked in the sidebar for the Owner only: list people with their role, add a Member with an email and initial password, and remove one after a confirmation.
- Time page at `/dashboard/time`, linked in the sidebar: a week of time entries with previous and next, the Owner's with a person filter, a Member's own. Start and stop can be edited and an entry deleted, each with a reason, and the week's changes are listed below.
- `hivetime.sh`: install, update, uninstall, status and version for the desktop app, built from source with cargo.
- `hivetime --version`.
- Screenshots: one per 10-minute block while the timer runs (grim, all monitors, JPEG 1280 px wide, "Screenshot taken" notification), uploaded offline-first after their time entry; Owner sees everyone's, a Member their own; deleting one with a reason cuts its block out of the time entry; kept 90 days.

### Fixed

- Web Dashboard: a server error shows "The Dashboard could not load" instead of sending a logged-in person to the login page again and again.
- Screenshot uploads no longer answer 500 on a server run without Docker: files now go to `screenshots/` beside the SQLite file. Docker keeps `/data/screenshots`. A server outside Docker that did use `/data/screenshots` must set `SCREENSHOTS_DIR` to it.
- A refused request no longer repeats what was sent: a too short password came back in the 422 answer of the login and members routes.
- README: the local setup builds the web Dashboard, which answered 503 before, and lists the first steps after setup.
- Deleting a screenshot whose 10-minute block lies outside its time entry, because the entry was trimmed later, removes only the screenshot. It used to make the entry longer.
- Screenshot files get a random name that is never reused, so deleting one can no longer remove the file of a new upload. Files stored before keep their old name. Needs `alembic upgrade head`, which the Docker image runs at start.
- A screenshot upload that fails to save leaves no file behind.
