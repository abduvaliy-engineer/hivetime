"""hivetime server application."""

from fastapi import FastAPI

from app.routers import health

app = FastAPI(title="hivetime")
app.include_router(health.router)
