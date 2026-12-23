"""hivetime server application."""

from pathlib import Path

from fastapi import FastAPI, Request
from fastapi.responses import JSONResponse, PlainTextResponse, Response
from fastapi.staticfiles import StaticFiles
from psycopg.errors import NumericValueOutOfRange
from sqlalchemy.exc import StatementError
from starlette.middleware.base import RequestResponseEndpoint

from app.routers import auth, dashboard, health, projects, screenshots, time_entries

app = FastAPI(title="hivetime")
app.include_router(health.router)
app.include_router(auth.router)
app.include_router(projects.router)
app.include_router(time_entries.router)
app.include_router(screenshots.router)
app.include_router(dashboard.router)
# The fonts and logo are served from here so the login page needs nothing from outside the tailnet.
app.mount("/static", StaticFiles(directory=Path(__file__).parent / "static"))
if (dashboard.WEB_DIST / "assets").is_dir():
    app.mount("/dashboard/assets", StaticFiles(directory=dashboard.WEB_DIST / "assets"))

OUT_OF_RANGE = "A date or id is out of range"
SAFE_METHODS = {"GET", "HEAD", "OPTIONS"}


@app.exception_handler(OverflowError)
def out_of_range(request: Request, exc: OverflowError) -> Response:
    """Answer 422 when a date or id is too big for Python or SQLite to handle.

    Args:
        request: The incoming request.
        exc: The overflow raised while converting the value.

    Returns:
        A 422 answer instead of a 500.
    """
    return JSONResponse({"detail": OUT_OF_RANGE}, status_code=422)


@app.exception_handler(StatementError)
def statement_error(request: Request, exc: StatementError) -> Response:
    """Answer 422 for an overflow SQLAlchemy wrapped while binding a value or Postgres refused, and re-raise anything else.

    Args:
        request: The incoming request.
        exc: The error SQLAlchemy raised.

    Returns:
        A 422 answer when the cause is an overflow.

    Raises:
        StatementError: If the cause is anything else, so it still shows as a server error.
    """
    if isinstance(exc.orig, (OverflowError, NumericValueOutOfRange)):
        return out_of_range(request, exc.orig)
    raise exc


@app.middleware("http")
async def same_origin_forms(request: Request, call_next: RequestResponseEndpoint) -> Response:
    """Refuse dashboard form posts that a page on another origin made the browser send.

    The API is left alone: it takes a bearer token, which a browser never adds on its own.

    Args:
        request: The incoming request.
        call_next: The rest of the app.

    Returns:
        403 for a cross-origin dashboard post, otherwise the app's answer.
    """
    origin = request.headers.get("origin")
    expected = f"{request.url.scheme}://{request.headers.get('host', '')}"
    # shortcut: a post without an Origin header (non-browser clients, very old browsers) is let through.
    if request.method not in SAFE_METHODS and not request.url.path.startswith("/api/") and origin and origin != expected:
        return PlainTextResponse("Cross-origin form posts are not allowed", status_code=403)
    return await call_next(request)
