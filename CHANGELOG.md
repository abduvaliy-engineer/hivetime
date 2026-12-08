# Changelog

All notable changes, newest first. Versions follow SemVer; see `docs/RELEASING.md`.

## [Unreleased] - becomes 0.1.0

### Added

- Desktop app (Rust, egui): log in, pick a project and task, track time with Start and Stop, offline-first upload of time entries.
- Server (FastAPI): Owner and Members, projects and tasks, time entries, Jinja2 dashboard.
- `hivetime.sh`: install, update, uninstall, status and version for the desktop app, built from source with cargo.
- `hivetime --version`.
- Screenshots: one per 10-minute block while the timer runs (grim, all monitors, JPEG 1280 px wide, "Screenshot taken" notification), uploaded offline-first after their time entry; Owner sees everyone's, a Member their own; deleting one with a reason cuts its block out of the time entry; kept 90 days.
