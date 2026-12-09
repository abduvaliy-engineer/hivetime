# hivetime: Plan

## Context
Personal, public project by Abduvaliy: a Hubstaff-like time tracker. A Rust (egui) desktop app tracks time on project tasks, works offline, and syncs to a FastAPI server that also serves the web dashboard (React in `web/`, at `/dashboard`). The server runs in Docker on `dev-acad-kr-s1` as user `academy`, reachable only over the humblebee tailnet. Opus plans and reviews; Fable (`claude-fable-5-2`, provider `claude-personal`) codes each task from the Hermes kanban board `hivetime`.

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

## Backend for scale (Q55 to Q91)
Goal: up to about 1,000 people across several organizations, invite-only, tailnet-only. Plan only; every PR is test-first into `dev` and gets its own grill on the details inside it before any code.

| # | PR | Decisions | Waits for | Done when |
|---|---|---|---|---|
| 1 | Postgres 17 in compose, `TEST_DATABASE_URL` switch, 4 uvicorn workers | Q58, Q59, Q61 | PR #14 merged | Full suite green on SQLite and on Postgres; compose starts both containers |
| 2 | `move-to-postgres` CLI command | Q60 | 1 | Copy of a filled SQLite file matches row counts per table |
| 3 | Date range (max 31 days) and `limit`/`offset` on entry and change lists, two indexes | Q57, Q62, Q63 | 1 | A list without dates gets 422; page 2 holds rows 101 to 200 |
| 3b | Timezone on each entry and on the person (server side) | Q88, Q91 | 3 | An upload with `Asia/Seoul` keeps it; old entries read `Asia/Tashkent` |
| 4 | `GET /api/time-entries/totals` | Q67, Q79, Q90 | 3b | Sums per day/member/project/task match the Hours page |
| 5 | `server/scripts/load.py`, first measurement | Q64 | 1 | 1,000 fake apps for 5 min: p95 under 200 ms, no errors |
| 6 | Running entries, last seen, lock until Stop | Q66, Q74, Q75 | 3 | Start shows in "Team now"; editing a running entry is refused |
| 7a | Project members and the Everyone switch | Q69, Q72, Q73 | `feature/app-redesign` merged | A Member off a private project no longer gets it from `/api/projects`; their offline upload on it still lands |
| 7b | Project manager rights | Q76, Q77, Q78 | 7a | A Project manager edits a Project user's time on their project and is refused on another |
| 8 | Desktop sends the entry at Start, with its timezone | Q66, Q88 | 6, `feature/app-redesign` merged | Offline Start then Stop shows once on the dashboard |

Live switch to Postgres after PRs 1 and 2 (Q80): stop the server, run the copy, start on Postgres.

## Success criteria
- A Member starts the timer on a task offline, reconnects, and the entry shows on the dashboard once (no duplicates).
- An Owner creates a project and task on the dashboard and it appears in the app.
- Desktop app idles under 50 MB private memory (RssAnon) on Hyprland. Spike baseline: egui/glow window = 29 MB RssAnon, 72 MB PSS, 125 MB RSS (mostly shared Mesa libs).
- Server is not reachable from outside the tailnet.
