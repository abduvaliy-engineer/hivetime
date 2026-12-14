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

On Windows, in PowerShell (needs `git`, [rustup](https://rustup.rs) and the Visual Studio Build Tools with "Desktop development with C++"):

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

```sh
cd server
uv run pytest                                   # tests
uv run alembic upgrade head                     # migrate the local SQLite file
uv run python -m app.cli create-owner --email you@example.com --organization Hive   # first Owner, asks the password
uv run uvicorn app.main:app --port 8300         # run: dashboard at http://127.0.0.1:8300/, API docs at /docs
docker compose up --build                       # same in Docker, data in the `data` volume
```

Settings are in `server/.env.example`. There is no sign-up: the Owner adds Members (`POST /api/members`) and removes them (`DELETE /api/members/{id}`), which ends their login but keeps their hours.

In Docker: `docker compose exec server python -m app.cli create-owner --email ... --organization ...`.
