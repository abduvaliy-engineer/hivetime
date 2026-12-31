# hivetime

Self-hosted time tracker in the spirit of Hubstaff: a Rust desktop app that tracks time on project tasks, and a Python server with a web dashboard.

- `desktop/`: Rust + egui tracker app for Windows, macOS and Linux
- `server/`: FastAPI API, serves the web dashboard at `/dashboard`
- `web/`: React + Vite + shadcn/ui dashboard, built into the server image

See `docs/PLAN.md`.

## Install the desktop app

```sh
git clone https://github.com/abduvaliy-engineer/hivetime.git && cd hivetime
./hivetime.sh install          # newest release (or the dev branch before the first one)
./hivetime.sh install 0.1.0    # a given release
./hivetime.sh update           # newest release, if newer
./hivetime.sh status           # what is installed and where
./hivetime.sh version
./hivetime.sh uninstall        # keeps your login and time entries; --purge deletes them
```

It needs `git` and `cargo` ([rustup](https://rustup.rs)), builds from source and installs to `~/.local/bin` with a launcher entry (Linux) or `~/Applications/hivetime.app` (macOS). Releases are `vX.Y.Z` tags, see `docs/RELEASING.md` and `CHANGELOG.md`.

On Windows, download `hivetime-setup-X.Y.Z.exe` from the [latest release](https://github.com/abduvaliy-engineer/hivetime/releases/latest) and open it. It needs no administrator rights. It is not code-signed yet, so Windows may warn about an unknown publisher, and a computer with Smart App Control on blocks it.

On a Mac, download `hivetime-X.Y.Z.dmg` from the same page, open it and drag hivetime to Applications (macOS 11 or newer). It is not notarized by Apple yet, so the first time macOS refuses to open it: go to System Settings, Privacy & Security, and choose Open Anyway.

To build it from source on Windows instead, in PowerShell (needs `git`, [rustup](https://rustup.rs) and the Visual Studio Build Tools with "Desktop development with C++"):

```powershell
git clone https://github.com/abduvaliy-engineer/hivetime.git; cd hivetime
powershell -ExecutionPolicy Bypass -File .\hivetime.ps1 install   # also: update, status, version, uninstall [-Purge]
```

It installs to `%LOCALAPPDATA%\Programs\hivetime` with a Start menu shortcut, no administrator rights.

What each system needs at run time:

| | Idle and activity % | Screenshots | Notifications |
|---|---|---|---|
| Windows | built in | built in | built in |
| macOS | built in | Screen Recording permission (asked once) | built in |
| Linux | a compositor with `ext-idle-notify` v2 (Hyprland, Sway, KDE); none on X11 or GNOME | `grim` (wlroots compositors) | `notify-send` |

## Server

Local setup needs [uv](https://docs.astral.sh/uv/) and Node.js 22.12 or newer. Build the dashboard before the server starts: without `web/dist` it answers 503.

```sh
cd web
npm ci
npm run build                                   # the dashboard, into web/dist
cd ../server
uv run pytest                                   # tests
uv run alembic upgrade head                     # migrate the local SQLite file
uv run python -m app.cli create-owner --email you@example.com --organization Hive   # first Owner, asks the password
uv run uvicorn app.main:app --port 8300         # run: dashboard at http://127.0.0.1:8300/, API docs at /docs
docker compose up --build                       # in Docker, on Postgres 17 with a daily backup; set POSTGRES_PASSWORD in server/.env first
```

First steps once it runs:

1. Open http://127.0.0.1:8300/ and log in as the Owner.
2. Create a project and its tasks on the Projects page, and add people on the Members page. The same is possible through the API at http://127.0.0.1:8300/docs.
3. In the desktop app, click Change server on the login card, enter `http://127.0.0.1:8300` and log in.

Settings are in `server/.env.example`. Screenshots are kept in `screenshots/` beside the SQLite file unless `SCREENSHOTS_DIR` says otherwise. There is no sign-up: the Owner adds and removes Members on the Members page (or with `POST /api/members` and `DELETE /api/members/{id}`). Removing ends their login but keeps their hours.

In Docker: `docker compose exec server python -m app.cli create-owner --email ... --organization ...`.

### Moving a Docker server from SQLite to Postgres

Servers from before Postgres keep their data in `hivetime.db` in the `data` volume. Without the move, the new version starts empty. The desktop apps keep tracking and upload once the server is back. In `server/`, with `POSTGRES_PASSWORD` (letters and digits) in `.env`:

```sh
docker compose build && docker compose stop server
docker compose run --rm -e DATABASE_URL=sqlite:////data/hivetime.db server alembic upgrade head   # bring the old file up to date
docker compose run --rm server python -m app.cli move-to-postgres --from /data/hivetime.db
docker compose up -d
```

The copy is all or nothing, and the SQLite file stays as a backup. Screenshot files stay where they are. Daily dumps are in the `backups` volume, 14 days of them.

### Forgotten passwords and removed people

There is no self-service password reset. Whoever administers the server runs these in `server/`, or in Docker as above:

```sh
uv run python -m app.cli set-password --email bob@example.com     # asks the new password, ends all their logins
uv run python -m app.cli restore-member --email bob@example.com   # undoes a removal, their past hours are kept
```

A restored person logs in with the password they last had. If it may have leaked, run `set-password` before `restore-member`.
