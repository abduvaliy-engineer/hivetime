# Changelog

All notable changes, newest first. Versions follow SemVer; see `docs/RELEASING.md`.

## [Unreleased] - becomes 0.1.0

### Added

- Mac disk image: `hivetime-X.Y.Z.dmg` for Intel and Apple Silicon Macs. Open it and drag hivetime to Applications (Q182).
- Windows setup program: `hivetime-setup-X.Y.Z.exe` installs the app for the current user with no scripts, build tools or administrator rights, and is attached to every release (Q181).
- Choose the server on the login card: a small "Change server" link opens a field for your own server (Q177).
- Profile page, opened from your avatar at the top right: set your name, which replaces the email on every page (Q191 to Q193), and change your password, which logs out your other devices (Q195), and see where you're logged in and log out a device (Q196). It shows your hours this week, this month and in all (Q197). The Owner opens anyone's from Members (Q198). The desktop app shows your name too (Q200).
- Time page: a daily view like Hubstaff's, with a bar of the day in project colours, next to the weekly one (Q201, Q202).
- Dashboard: arrows to look at past weeks (Q190).
- Live timers: the desktop app reports its running timer at Start and once a minute, so the Dashboard shows today's hours while you work and Team now shows who is tracking. Starting a timer on a second computer stops the first (Q185, Q186).
- Update notice: the desktop app checks for a newer `vX.Y.Z` release at start and every 6 hours, and shows a notification plus a line with the update command (Q172).
- The desktop app runs on Windows and macOS as well as Linux: idle time, activity %, screenshots and notifications on each (Q167, Q168). `hivetime.ps1` installs it on Windows; `hivetime.sh` also installs it on macOS as `~/Applications/hivetime.app` (Q170). CI checks all three systems (Q171).
- Desktop app (Rust, egui): log in, pick a project and task, track time with Start and Stop, offline-first upload of time entries.
- Server (FastAPI): Owner and Members, projects and tasks, time entries.
- Web Dashboard (React) at `/dashboard`, where `/` now goes: tiles, Recent activity (latest screenshots), Timesheet, This week honeycomb with Group by, Team now (ALL) and My tasks (ME), ME / ALL tabs for the Owner. Replaces the Jinja2 Hours, Projects and Screenshots pages; only the login page stays Jinja2.
- Projects page at `/dashboard/projects`, linked in the sidebar: the Owner creates, renames and archives projects and adds, renames, completes and reopens tasks; a Member adds and completes tasks.
- Members page at `/dashboard/members`, linked in the sidebar for the Owner only: list people with their role, add a Member with an email and initial password, and remove one after a confirmation.
- Time page at `/dashboard/time`, linked in the sidebar: a week of time entries with previous and next, the Owner's with a person filter, a Member's own. Start and stop can be edited and an entry deleted, each with a reason, and the week's changes are listed below.
- Server commands `set-password` (new password for someone who forgot theirs, ends their logins) and `restore-member` (undoes a removal, keeps their hours).
- The Docker server runs on Postgres 17 with 4 workers and a daily backup kept 14 days. A server with data must run `move-to-postgres` once, see the README.
- `hivetime.sh`: install, update, uninstall, status and version for the desktop app, built from source with cargo.
- `hivetime --version`.
- Screenshots: one per 10-minute block while the timer runs (an image per monitor, JPEG up to 1920 px wide, "Screenshot taken" notification; on the web a click opens it in the page with a tab per screen), uploaded offline-first after their time entry; Owner sees everyone's, a Member their own; deleting one with a reason cuts its block out of the time entry; kept 90 days.

### Fixed

- Time entries, activity and screenshots go only to the server they were tracked on. After a change of server the rest waits on the computer, and the app says which server it waits for (Q183).
- After a crash or power cut the app no longer counts the time it was down as work without asking: when that was 5 minutes or more, the next start asks to keep or drop it (Q178).
- The typed task name stays in the field when creating the task fails, and a name over 100 characters is explained.
- The idle question closes when its time entry ends (Start, Stop, Log out or Quit) and keeps the idle time. A late answer no longer cuts the next entry to 1 second or gives it activity from before its start (Q173).
- Time entries the server refused because of an activity block outside them now upload (Q173).
- Web Dashboard: a server error shows "The Dashboard could not load" instead of sending a logged-in person to the login page again and again.
- Screenshot uploads no longer answer 500 on a server run without Docker: files now go to `screenshots/` beside the SQLite file. Docker keeps `/data/screenshots`. A server outside Docker that did use `/data/screenshots` must set `SCREENSHOTS_DIR` to it.
- A refused request no longer repeats what was sent: a too short password came back in the 422 answer of the login and members routes.
- README: the local setup builds the web Dashboard, which answered 503 before, and lists the first steps after setup.
- Deleting a screenshot whose 10-minute block lies outside its time entry, because the entry was trimmed later, removes only the screenshot. It used to make the entry longer.
- Screenshot files get a random name that is never reused, so deleting one can no longer remove the file of a new upload. Files stored before keep their old name. Needs `alembic upgrade head`, which the Docker image runs at start.
- A screenshot upload that fails to save leaves no file behind.
