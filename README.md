# hivetime

Self-hosted time tracker in the spirit of Hubstaff: a Rust desktop app that tracks time on project tasks, and a Python server with a web dashboard.

- `desktop/`: Rust + egui tracker app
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

It needs `git` and `cargo` ([rustup](https://rustup.rs)), builds from source and installs to `~/.local/bin` with a launcher entry. Releases are `vX.Y.Z` tags, see `docs/RELEASING.md` and `CHANGELOG.md`.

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
docker compose up --build                       # same in Docker (builds the dashboard too), data in the `data` volume
```

First steps once it runs:

1. Open http://127.0.0.1:8300/ and log in as the Owner.
2. Projects and tasks have no web page yet, so add them at http://127.0.0.1:8300/docs: send `POST /api/auth/login`, paste the `token` it returns under **Authorize**, then send `POST /api/projects` and `POST /api/projects/{project_id}/tasks`. `POST /api/members` adds a Member.
3. Point the desktop app at this server: put `{"server_url": "http://127.0.0.1:8300"}` in `~/.config/hivetime/config.json`, start the app and log in.

Settings are in `server/.env.example`. Screenshots are kept in `screenshots/` beside the SQLite file unless `SCREENSHOTS_DIR` says otherwise. There is no sign-up: the Owner adds Members (`POST /api/members`) and removes them (`DELETE /api/members/{id}`), which ends their login but keeps their hours.

In Docker: `docker compose exec server python -m app.cli create-owner --email ... --organization ...`.
