# Handoff: backend for scale

For the builder agent. Read `AGENTS.md`, `docs/DECISIONS.md` (Q55 to Q86) and `GLOSSARY.md` first. Every PR: branch `feature/<name>` off `dev`, one `test:` commit with failing tests, then the `feat:` commit, PR into `dev`. Do not merge: Claude reviews and merges (Q95).

## Goal
Grow the current FastAPI server (no rewrite) to about 1,000 people across several organizations, invite-only, tailnet-only. solidtime (`humblebeeai/int-fullstack-timetracker`, AGPL, Laravel) was read for API ideas only: copy no code.

## Before PR 1
PR #14 (idle and activity) must be merged into `dev`. PRs 7a, 7b and 8 also wait for `feature/app-redesign`, which changes `routers/projects.py`, `services/projects.py` and the desktop app.

## PRs

### 1. Postgres, test switch, workers (Q58, Q59, Q61, Q81 to Q85)
- `docker-compose.yml`: add `db` (`postgres:17`, volume `pgdata`, no `ports`), and `backup` (daily `pg_dump` into volume `backups`, delete dumps older than 14 days). Server `DATABASE_URL=postgresql+psycopg://hivetime:${POSTGRES_PASSWORD}@db:5432/hivetime`, `depends_on` db healthy.
- `.env.example`: add `POSTGRES_PASSWORD` (empty value).
- `pyproject.toml`: add `psycopg[binary]`.
- `app/db.py`: pass `check_same_thread` only when the URL is SQLite. Keep the default pool.
- `Dockerfile` CMD: `uvicorn ... --workers 4` (Alembic still runs once before it).
- `tests/conftest.py`: when `TEST_DATABASE_URL` is set, the `engine` fixture uses it and drops and creates all tables per test. `test_migrations`, `test_members`, `test_health` stay SQLite-only (Q83).
- Keep `UtcDateTime` as is (Q82).
- Tests first: the engine fixture honours `TEST_DATABASE_URL`; `db.py` builds a Postgres engine without `check_same_thread`.
- Done when: the suite passes on SQLite and with `TEST_DATABASE_URL` against a local Postgres; `docker compose up` starts server, db and backup.

### 2. `move-to-postgres` command (Q60)
- `app/cli.py move-to-postgres --from sqlite:///... --to postgresql+psycopg://...`: run Alembic on the target, copy every table in foreign-key order, reset Postgres id sequences, print and compare row counts per table, exit non-zero on any mismatch. Never touch the SQLite file.
- Tests first: copy of a filled SQLite file gives equal counts; a non-empty target is refused.

### 3. List limits and indexes (Q57, Q62, Q63)
- `GET /api/time-entries` and `GET /api/time-entries/changes`: required `from` and `to` (dates, `to - from` at most 31 days, else 422), `limit` (default 100, max 500), `offset` (default 0). Still a plain JSON list, newest first. The service already takes a start/stop window.
- Migration: indexes `time_entries (user_id, started_at)` and `time_entries (started_at)`.
- Tests first: missing dates 422; 32 days 422; page 2 holds rows 101 to 200; limit 501 is 422.

### 3b. Entry timezone (Q87 to Q91)
- Times stay stored as UTC (Q87). Migration: `time_entries.timezone` (IANA name, not null, existing rows `Asia/Tashkent`) and `users.timezone` (nullable).
- `POST /api/time-entries` takes `timezone` (a valid IANA name, else 422). For older apps that send none, use the person's `users.timezone`, else `Asia/Tashkent`. Each upload sets `users.timezone` to the entry's zone.
- `TimeEntryOut` and `UserOut` return `timezone`.
- Example: Minjun in Seoul uploads 00:00 to 09:00 UTC with `Asia/Seoul`; the dashboard shows 09:00 to 18:00 (Seoul) by default, and 05:00 to 14:00 to a viewer in Tashkent who picks "My time" (Q89, a web page concern).
- Tests first: the zone is kept; an unknown zone is 422; an upload without a zone takes the person's; old rows read `Asia/Tashkent`.

### 4. Totals (Q67, Q79, Q90)
- `GET /api/time-entries/totals?from&to&tz&group=day|member|project|task`: hours and activity % per group, visibility as for the list (Owner: organization, Member: own). Reuse `_seconds_per_day` from `services/dashboard.py` for the midnight split. Without `tz` each entry splits at midnight in its own `timezone`; with `tz` (unknown name 422) everything splits in that one zone.
- Test: Minjun (`Asia/Seoul`) 22:00 to 02:00 Seoul time gives 2 h on each of his two days without `tz`, and 4 h on one day with `tz=Asia/Tashkent`.
- `sub_group` (same values as `group`) gives a second level, for example `group=member&sub_group=day` for the Dashboard's This week table (Q100).
- To settle in this PR's grill: extra filters (member, project), response field names.

### 5. Load test (Q64)
- `server/scripts/load.py` using `httpx` (already a dev dependency): 1,000 fake apps, each calls `/api/auth/me` and `/api/projects` every 60 s and uploads an entry now and then, for 5 minutes. Prints p50, p95, error count. Pass: p95 under 200 ms, no errors. Record the first numbers in the PR.

### 6. Running entries and last seen (Q66, Q74, Q75)
- `time_entries.stopped_at` becomes nullable (migration). `POST /api/time-entries` accepts no `stopped_at` (running); a second upload with the same `client_id` fills it in.
- `users.last_seen_at`, set by `GET /api/auth/me` (write at most once a minute).
- Edit or delete of a running entry: 409, Owner included.
- Totals and lists count a running entry up to now.
- To settle in this PR's grill: the "Team now" API shape, and what happens to a running entry when a second Start arrives.

### 7a. Project members and Everyone (Q69, Q72, Q73)
- `projects.everyone` (bool, existing rows true). Table `project_members (project_id, user_id, role)`.
- `GET /api/projects` for a Member: projects with `everyone` on, plus ones they are listed on. Owner: all.
- Uploads accepted on any task of the organization (Q73).
- Owner endpoints to list, add and remove project members and flip `everyone`.

### 7b. Project manager rights (Q76 to Q78)
- `ProjectRole` enum `manager` / `user`. A Project manager on project P: lists and totals for P, edits and deletes P's entries with a reason, manages P's tasks, adds and removes Project users on P. Only the Owner picks Project managers. The Owner has these rights everywhere.
- Tests first: a Project manager edits a Project user's entry on P; is refused (404) on project Q; cannot make another Project manager.

### 8. Desktop sends at Start (Q66)
- Start uploads the entry with no stop; Stop uploads it again with the stop. Offline: one upload with both later. Waits for 6 and `feature/app-redesign`.
- Every upload carries the laptop's IANA timezone (Q88): the `TZ` variable if set, else the name the `/etc/localtime` link points to (`/usr/share/zoneinfo/Asia/Seoul` gives `Asia/Seoul`). Save it with the entry in the local database at Start, so an entry keeps the zone it was tracked in.

## Live switch (Q80)
After PRs 1 and 2: Claude writes the exact commands, Abduvaliy runs them on dev-acad-kr-s1: stop the server, run `move-to-postgres`, start on Postgres. The SQLite file stays as a backup.

## Still open
Details marked "to settle in this PR's grill" above; they are grilled with Abduvaliy before the builder starts that PR.
