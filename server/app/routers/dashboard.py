"""Web pages: the login form, logout and the React Dashboard with its data."""

import os
from datetime import date
from pathlib import Path
from typing import Annotated

from fastapi import APIRouter, Cookie, Depends, Form, Request, Response
from fastapi.responses import FileResponse, PlainTextResponse, RedirectResponse
from fastapi.templating import Jinja2Templates
from sqlalchemy.orm import Session

from app.db import get_session
from app.dependencies import dashboard_user
from app.models import User
from app.routers import screenshots as screenshot_api
from app.services import auth, dashboard

# Pages are for people. The OpenAPI spec stays the contract with the desktop app.
router = APIRouter(include_in_schema=False)
templates = Jinja2Templates(directory=Path(__file__).parent.parent / "templates")


@router.get("/login")
def login_page(request: Request) -> Response:
    """Show the login form.

    Args:
        request: The incoming request.

    Returns:
        The login page.
    """
    return templates.TemplateResponse(request, "login.html")


@router.post("/login")
def login(
    request: Request,
    email: Annotated[str, Form()],
    password: Annotated[str, Form(max_length=128)],
    session: Session = Depends(get_session),
) -> Response:
    """Check an email and password and keep the login token in a cookie.

    Args:
        request: The incoming request.
        email: Email typed into the form.
        password: Password typed into the form.
        session: Database session.

    Returns:
        A redirect to the Dashboard, or the login page with an error and status 401.
    """
    try:
        token = auth.login(session, email.strip().lower(), password)
    except auth.InvalidCredentials:
        return templates.TemplateResponse(
            request, "login.html", {"error": "Invalid email or password"}, status_code=401
        )
    response = RedirectResponse("/dashboard", 303)
    # shortcut: the cookie is not Secure (plain HTTP on the tailnet); set Secure once the dashboard is served over HTTPS. CSRF: SameSite=Lax plus the Origin check in main.py.
    response.set_cookie("token", token, max_age=30 * 24 * 3600, httponly=True, samesite="lax")
    return response


@router.post("/logout")
def logout(token: Annotated[str | None, Cookie()] = None, session: Session = Depends(get_session)) -> Response:
    """Revoke the login token of this browser and forget its cookie.

    Args:
        token: Login token from the cookie, if any.
        session: Database session.

    Returns:
        A redirect to the login page.
    """
    if token:
        auth.logout(session, token)
    response = RedirectResponse("/login", 303)
    response.delete_cookie("token")
    return response


@router.get("/")
def root() -> Response:
    """Open the Dashboard, the web app's entry page (Q150).

    Returns:
        A redirect to the Dashboard, which sends a visitor without a login on to the login page.
    """
    return RedirectResponse("/dashboard", 303)


# The React app's build; the Docker image puts it at /web/dist.
WEB_DIST = Path(os.environ.get("WEB_DIST", Path(__file__).parents[3] / "web" / "dist"))


@router.get("/dashboard/data")
def dashboard_data(
    today: date | None = None, user: User = Depends(dashboard_user), session: Session = Depends(get_session)
) -> dict:
    """Give the React Dashboard this week's and last week's hours per clock hour and today's entries.

    Args:
        today: The day to treat as today; defaults to today in Tashkent.
        user: The logged-in user, from the cookie.
        session: Database session.

    Returns:
        The page's data as JSON.
    """
    return dashboard.overview(session, user, today or dashboard.local_today())


@router.get("/dashboard/screenshots/{shot_id}/image")
def screenshot_image(
    shot_id: int, user: User = Depends(dashboard_user), session: Session = Depends(get_session)
) -> Response:
    """Send the JPEG of a screenshot the user can see, for the Recent activity card.

    Args:
        shot_id: Id of the screenshot.
        user: The logged-in Owner (everyone's) or Member (their own), from the cookie.
        session: Database session.

    Returns:
        The image, or 404.
    """
    return screenshot_api.screenshot_image(shot_id, user, session)


@router.get("/dashboard")
@router.get("/dashboard/time")
@router.get("/dashboard/projects")
@router.get("/dashboard/members")
def dashboard_page(user: User = Depends(dashboard_user)) -> Response:
    """Serve the React web app, which picks its page from the address.

    Args:
        user: The logged-in user; a visitor without a login goes to the login page first.

    Returns:
        The web app's index.html, or 503 when the web app was not built.
    """
    index = WEB_DIST / "index.html"
    if not index.exists():
        return PlainTextResponse("The web app is not built: run npm run build in web/", status_code=503)
    return FileResponse(index)
