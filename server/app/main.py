"""hivetime server application."""

from fastapi import FastAPI

from app.routers import auth, health, projects

app = FastAPI(title="hivetime")
app.include_router(health.router)
app.include_router(auth.router)
app.include_router(projects.router)
