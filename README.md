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
uv run uvicorn app.main:app --port 8300         # run, API docs at http://127.0.0.1:8300/docs
docker compose up --build                       # same in Docker, data in the `data` volume
```

Settings are in `server/.env.example`.
