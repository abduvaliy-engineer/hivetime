# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

@AGENTS.md

## Commands

Server (`server/`, Python 3.13, uv):

```sh
uv run pytest                                  # all tests (in-memory SQLite, no setup)
uv run pytest tests/test_auth.py::test_name    # one test
uv run alembic upgrade head                    # migrate the local SQLite file
uv run alembic revision --autogenerate -m "Add x"   # new migration after editing app/models.py
uv run python -m app.cli create-owner --email you@example.com --organization Hive
uv run uvicorn app.main:app --port 8300        # Dashboard at / (needs web/ built), OpenAPI docs at /docs
```

Desktop (`desktop/`, Rust 2024 edition):

```sh
cargo run --release
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
cargo test name_of_test                        # one test
```

## Architecture

Two programs in one repo, joined only by the HTTP API. The OpenAPI spec the server publishes at `/docs` is the contract. Dashboard-only routes use `include_in_schema=False` so they stay out of the contract.

**Server** (`server/app/`): FastAPI + SQLAlchemy + Alembic, SQLite. Each feature is a thin `routers/x.py` that calls `services/x.py`; models live in one `models.py`. `tests/test_migrations.py` checks Alembic against the models, so every model change needs a migration in `alembic/versions/`. Auth is argon2id email + password with non-expiring tokens; the token lookup joins `users`, so removing a user kills their token at once. Removal is soft: past hours stay and show as "(removed)" (see `GLOSSARY.md`). There is no sign-up; the first Owner comes from `app/cli.py`. The web app is React + Vite + shadcn/ui in `web/`, built to static files that FastAPI serves at `/dashboard` (Q49b, Q147); `/` redirects there. Only the login page is still Jinja2 (`templates/`, `routers/dashboard.py`). The old Hours, Projects and Screenshots pages were removed (Q150, Q165); new pages ship one tab at a time. The API takes only the bearer token for now (the cookie of Q53 is not built), so the web app reads everything through cookie routes under `/dashboard`: `/dashboard/data` and `/dashboard/screenshots/{id}/image`.

**Desktop** (`desktop/src/`): egui/eframe app (glow), the only part that must stay Rust, with an idle memory budget under 50 MB RssAnon.
- `main.rs`: the `App` state, all screens and the `eframe::App` loop. Network work runs off the UI thread and comes back as `Reply` messages.
- `store.rs`: local SQLite (`hivetime.db` in the `dirs` data dir, `~/.local/share/hivetime` on Linux). Works offline; a time entry is created with a UUID `client_id`.
- `api.rs`: ureq client. Sync uploads stopped entries by `client_id`, and the server keeps one per id, so a retry never duplicates.
- `activity.rs`: idle detection and activity %: Hyprland's `ext-idle-notify` signal on Linux, `GetLastInputInfo` (Windows) and `CGEventSourceSecondsSinceLastEventType` (macOS) polled each second through `Poller` (Q168). Counts only, never key contents.
- `screenshot.rs`: one capture per 10-minute block, all monitors: `grim` on Linux, `screencapture` on macOS, GDI on Windows; `notify.rs` shows the notice (`notify-send`, `osascript`, WinRT toast).
- Runs on Windows, macOS and Linux (Q167). Platform code sits behind `#[cfg(target_os = ...)]` in a `platform` module; CI (`.github/workflows/desktop.yml`) runs fmt, clippy and tests on all three.
- `theme.rs`: `egui::Visuals` from the tokens in `docs/DESIGN.md`. Colors and fonts must match the web dashboard.
- `config.rs`: server URL and token in `~/.config/hivetime/config.json`.

Time is Unix seconds in the app and activity is per 10-minute clock block (Unix seconds divisible by 600). Entries upload with their activity blocks in one request, and `activity: null` means not measured.

## Workflow notes

- `docs/DECISIONS.md` numbers every product decision (Q1...). Code and tests cite them (for example Q44 for the 5-minute idle limit); check there before changing behavior, and add a line when a decision is made.
- Server settings are in `server/.env.example`; Docker runs from `server/docker-compose.yml`, deployed on the tailnet only.
- The `.worktrees/` folder holds other branches' checkouts; do not edit inside them, except `.worktrees/planning` (branch `feature/plan-and-design`), where plans, designs and handoffs are written.
