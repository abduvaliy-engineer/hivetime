# hivetime

Self-hosted time tracker in the spirit of Hubstaff: a Rust desktop app that tracks time on project tasks, and a Python server with a web dashboard.

- `desktop/`: Rust + egui tracker app
- `server/`: FastAPI API + Jinja2/htmx dashboard

See `docs/PLAN.md`.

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
