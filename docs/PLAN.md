# hivetime: Plan

## Context
Personal, public project by Abduvaliy: a Hubstaff-like time tracker. A Rust (egui) desktop app tracks time on project tasks, works offline, and syncs to a FastAPI server that also serves the dashboard (Jinja2 + htmx). The server runs in Docker on `dev-acad-kr-s1` as user `academy`, reachable only over the humblebee tailnet. Opus plans and reviews; Fable (`claude-fable-5-2`, provider `claude-personal`) codes each task from the Hermes kanban board `hivetime`.

## Phases
1. Accounts, organization, projects and tasks, timer, offline sync, dashboard with hours.
2. Idle detection (Wayland idle protocol): keep or drop idle time.
3. Activity % per 10-minute block (counts from `/dev/input`, never key contents).
4. Screenshots every 10 minutes (`grim`), shown on the dashboard.

## Phase 1 PRs (each `feature/*` -> `dev`, test-first, reviewed by Opus, merged by Abduvaliy)
1. Server skeleton: FastAPI + SQLAlchemy + Alembic + SQLite, `/health`, `/docs`, compose file.
2. Auth: email + password, tokens, Owner and Member roles.
3. Projects and tasks API (Owner creates, Members read).
4. Time entries API: create from sync (idempotent by client id), list, edit, delete.
5. Dashboard: login, projects/tasks management, hours per member and day, edit/delete entries.
6. Desktop skeleton: egui window, login, store token.
7. Desktop timer: pick project and task, start/stop, local SQLite.
8. Desktop sync: upload offline entries when online, pull projects and tasks.
9. Deploy to `dev-acad-kr-s1` bound to `100.100.2.30:8300`.

## Success criteria
- A Member starts the timer on a task offline, reconnects, and the entry shows on the dashboard once (no duplicates).
- An Owner creates a project and task on the dashboard and it appears in the app.
- Desktop app idles under 50 MB private memory (RssAnon) on Hyprland. Spike baseline: egui/glow window = 29 MB RssAnon, 72 MB PSS, 125 MB RSS (mostly shared Mesa libs).
- Server is not reachable from outside the tailnet.
