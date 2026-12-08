"""hivetime server application."""

from pathlib import Path

from fastapi import FastAPI
from fastapi.staticfiles import StaticFiles

from app.routers import auth, dashboard, health, projects, time_entries

app = FastAPI(title="hivetime")
app.include_router(health.router)
app.include_router(auth.router)
app.include_router(projects.router)
app.include_router(time_entries.router)
app.include_router(dashboard.router)
# htmx is served from here so the dashboard needs nothing from outside the tailnet.
app.mount("/static", StaticFiles(directory=Path(__file__).parent / "static"))
