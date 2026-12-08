"""Dashboard pages: login, projects and tasks for an Owner, hours per member per day, edit and delete of time entries."""

from datetime import date, datetime, time, timedelta
from pathlib import Path
from typing import Annotated
from zoneinfo import ZoneInfo

from fastapi import APIRouter, Cookie, Depends, Form, Request, Response
from fastapi.responses import RedirectResponse
from fastapi.templating import Jinja2Templates
from pydantic import NaiveDatetime
from sqlalchemy.orm import Session

from app.db import get_session
from app.dependencies import dashboard_owner, dashboard_user
from app.models import User
from app.routers import screenshots as screenshot_api
from app.routers.projects import Changes, NewName
from app.routers.time_entries import BAD_TIMES, Reason
from app.services import auth, dashboard, projects, screenshots, time_entries

# Pages are for people. The OpenAPI spec stays the contract with the desktop app.
router = APIRouter(include_in_schema=False)
templates = Jinja2Templates(directory=Path(__file__).parent.parent / "templates")
templates.env.filters["hours"] = lambda seconds: f"{int(seconds) // 3600}:{int(seconds) % 3600 // 60:02d}"
templates.env.filters["person"] = dashboard.label
templates.env.filters["total"] = dashboard.total
templates.env.filters["block_percent"] = dashboard.block_percent


def viewer_timezone(tz: Annotated[str, Cookie()] = "UTC") -> ZoneInfo:
    """Read the timezone of the viewer from the cookie their browser set.

    Args:
        tz: IANA timezone name, for example "Asia/Tashkent".

    Returns:
        That timezone, or UTC if the name is unknown.
    """
    try:
        return ZoneInfo(tz)
    except (KeyError, ValueError):
        return ZoneInfo("UTC")


def _error(request: Request, user: User, status_code: int, message: str) -> Response:
    """Show an error message on an otherwise empty dashboard page.

    Args:
        request: The incoming request.
        user: The logged-in user.
        status_code: HTTP status of the answer.
        message: What went wrong.

    Returns:
        The page.
    """
    # htmx would otherwise show the address of the form, where a reload answers 405.
    headers = {"HX-Push-Url": "false"}
    context = {"user": user, "error": message}
    return templates.TemplateResponse(request, "base.html", context, status_code=status_code, headers=headers)


def _week(start: date | None) -> Response:
    """Send the browser back to the week it was looking at.

    Args:
        start: First day of that week, if the form named one.

    Returns:
        A redirect to the hours page.
    """
    return RedirectResponse(f"/?start={start}" if start else "/", 303)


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
        A redirect to the hours page, or the login page with an error and status 401.
    """
    try:
        token = auth.login(session, email.strip().lower(), password)
    except auth.InvalidCredentials:
        return templates.TemplateResponse(
            request, "login.html", {"error": "Invalid email or password"}, status_code=401
        )
    response = RedirectResponse("/", 303)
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
def hours_page(
    request: Request,
    start: date | None = None,
    timezone: ZoneInfo = Depends(viewer_timezone),
    user: User = Depends(dashboard_user),
    session: Session = Depends(get_session),
) -> Response:
    """Show the hours per member per day of one week, with its time entries.

    Args:
        request: The incoming request.
        start: First day of the week to show. Defaults to six days ago, so the week ends today.
        timezone: Timezone of the viewer.
        user: The logged-in Owner or Member.
        session: Database session.

    Returns:
        The hours page.
    """
    first_day = start or datetime.now(timezone).date() - timedelta(days=6)
    entries, days, changes = dashboard.week_of_hours(session, user, first_day, timezone)
    context = {
        "user": user,
        "timezone": timezone,
        "days": [first_day + timedelta(days=n) for n in range(7)],
        "previous": first_day - timedelta(days=7),
        "next": first_day + timedelta(days=7),
        "entries": entries,
        "members": days,
        "changes": changes,
    }
    return templates.TemplateResponse(request, "hours.html", context)


@router.post("/entries/{entry_id}")
def edit_entry(
    request: Request,
    entry_id: int,
    started_at: Annotated[NaiveDatetime, Form()],
    stopped_at: Annotated[NaiveDatetime, Form()],
    timezone: Annotated[str, Form()],
    reason: Annotated[Reason, Form()],
    start: date | None = None,
    user: User = Depends(dashboard_user),
    session: Session = Depends(get_session),
) -> Response:
    """Change the start and stop of a time entry the user can see, with a reason for the history.

    Args:
        request: The incoming request.
        entry_id: Id of the time entry.
        started_at: New start, as wall-clock time in `timezone`.
        stopped_at: New stop, as wall-clock time in `timezone`.
        timezone: Timezone the page showed the times in. The cookie may have changed since, which would shift them.
        reason: Why the time changes.
        start: First day of the week to go back to.
        user: The logged-in Owner or Member.
        session: Database session.

    Returns:
        A redirect to the hours page, or an error page with status 404 or 422.
    """
    shown_in = viewer_timezone(timezone)
    changes = {"started_at": started_at.replace(tzinfo=shown_in), "stopped_at": stopped_at.replace(tzinfo=shown_in)}
    try:
        time_entries.edit_entry(session, user, entry_id, changes, reason)
    except time_entries.TimeEntryNotFound:
        return _error(request, user, 404, "Time entry not found")
    except time_entries.StopNotAfterStart:
        return _error(request, user, 422, BAD_TIMES)
    return _week(start)


@router.post("/entries/{entry_id}/delete")
def delete_entry(
    request: Request,
    entry_id: int,
    reason: Annotated[Reason, Form()],
    start: date | None = None,
    user: User = Depends(dashboard_user),
    session: Session = Depends(get_session),
) -> Response:
    """Delete a time entry the user can see, with a reason for the history.

    Args:
        request: The incoming request.
        entry_id: Id of the time entry.
        reason: Why the time is deleted.
        start: First day of the week to go back to.
        user: The logged-in Owner or Member.
        session: Database session.

    Returns:
        A redirect to the hours page, or an error page with status 404.
    """
    try:
        time_entries.delete_entry(session, user, entry_id, reason)
    except time_entries.TimeEntryNotFound:
        return _error(request, user, 404, "Time entry not found")
    return _week(start)


@router.get("/screenshots")
def screenshots_page(
    request: Request,
    day: date | None = None,
    timezone: ZoneInfo = Depends(viewer_timezone),
    user: User = Depends(dashboard_user),
    session: Session = Depends(get_session),
) -> Response:
    """Show one day of screenshots with their time, person, task and activity %, each with a delete form.

    Args:
        request: The incoming request.
        day: The day to show. Defaults to today in the viewer's timezone.
        timezone: Timezone of the viewer.
        user: The logged-in Owner (everyone's) or Member (their own).
        session: Database session.

    Returns:
        The screenshots page.
    """
    shown = day or datetime.now(timezone).date()
    start = datetime.combine(shown, time(), timezone)
    context = {
        "user": user,
        "timezone": timezone,
        "day": shown,
        "previous": shown - timedelta(days=1),
        "next": shown + timedelta(days=1),
        "shots": screenshots.list_screenshots(session, user, start, start + timedelta(days=1)),
    }
    return templates.TemplateResponse(request, "screenshots.html", context)


@router.get("/screenshots/{shot_id}/image")
def screenshot_image(
    shot_id: int, user: User = Depends(dashboard_user), session: Session = Depends(get_session)
) -> Response:
    """Send the JPEG of a screenshot the user can see.

    Args:
        shot_id: Id of the screenshot.
        user: The logged-in Owner or Member.
        session: Database session.

    Returns:
        The image, or 404.
    """
    return screenshot_api.screenshot_image(shot_id, user, session)


@router.post("/screenshots/{shot_id}/delete")
def delete_screenshot(
    request: Request,
    shot_id: int,
    reason: Annotated[Reason, Form()],
    day: date | None = None,
    user: User = Depends(dashboard_user),
    session: Session = Depends(get_session),
) -> Response:
    """Delete a screenshot the user can see; its block's time stops counting (Q104).

    Args:
        request: The incoming request.
        shot_id: Id of the screenshot.
        reason: Why, kept in the change history.
        day: The day to go back to.
        user: The logged-in Owner or Member.
        session: Database session.

    Returns:
        A redirect to the screenshots page, or an error page with status 404.
    """
    try:
        screenshots.delete_screenshot(session, user, shot_id, reason)
    except screenshots.ScreenshotNotFound:
        return _error(request, user, 404, "Screenshot not found")
    return RedirectResponse(f"/screenshots?day={day}" if day else "/screenshots", 303)


@router.get("/projects")
def projects_page(
    request: Request, owner: User = Depends(dashboard_owner), session: Session = Depends(get_session)
) -> Response:
    """Show the projects and tasks of the organization with the forms to manage them. Owner only.

    Args:
        request: The incoming request.
        owner: The logged-in Owner.
        session: Database session.

    Returns:
        The projects page.
    """
    context = {"user": owner, "projects": projects.list_projects(session, owner.organization_id)}
    return templates.TemplateResponse(request, "projects.html", context)


@router.post("/projects")
def create_project(
    body: Annotated[NewName, Form()], owner: User = Depends(dashboard_owner), session: Session = Depends(get_session)
) -> Response:
    """Create a project. Owner only.

    Args:
        body: Name of the project.
        owner: The logged-in Owner.
        session: Database session.

    Returns:
        A redirect to the projects page.
    """
    projects.create_project(session, owner.organization_id, body.name)
    return RedirectResponse("/projects", 303)


@router.post("/projects/{project_id}")
def edit_project(
    request: Request,
    project_id: int,
    body: Annotated[Changes, Form()],
    owner: User = Depends(dashboard_owner),
    session: Session = Depends(get_session),
) -> Response:
    """Rename a project, archive it or bring it back. Owner only.

    Args:
        request: The incoming request.
        project_id: Id of the project.
        body: The changes.
        owner: The logged-in Owner.
        session: Database session.

    Returns:
        A redirect to the projects page, or an error page with status 404.
    """
    try:
        projects.edit_project(session, owner.organization_id, project_id, body.model_dump(exclude_none=True))
    except projects.ProjectNotFound:
        return _error(request, owner, 404, "Project not found")
    return RedirectResponse("/projects", 303)


@router.post("/projects/{project_id}/tasks")
def create_task(
    request: Request,
    project_id: int,
    body: Annotated[NewName, Form()],
    owner: User = Depends(dashboard_owner),
    session: Session = Depends(get_session),
) -> Response:
    """Add a task to a project. Owner only.

    Args:
        request: The incoming request.
        project_id: Id of the project.
        body: Name of the task.
        owner: The logged-in Owner.
        session: Database session.

    Returns:
        A redirect to the projects page, or an error page with status 404.
    """
    try:
        projects.create_task(session, owner.organization_id, project_id, body.name)
    except projects.ProjectNotFound:
        return _error(request, owner, 404, "Project not found")
    return RedirectResponse("/projects", 303)


@router.post("/tasks/{task_id}")
def edit_task(
    request: Request,
    task_id: int,
    body: Annotated[Changes, Form()],
    owner: User = Depends(dashboard_owner),
    session: Session = Depends(get_session),
) -> Response:
    """Rename a task, archive it or bring it back. Owner only.

    Args:
        request: The incoming request.
        task_id: Id of the task.
        body: The changes.
        owner: The logged-in Owner.
        session: Database session.

    Returns:
        A redirect to the projects page, or an error page with status 404.
    """
    try:
        projects.edit_task(session, owner.organization_id, task_id, body.model_dump(exclude_none=True))
    except projects.TaskNotFound:
        return _error(request, owner, 404, "Task not found")
    return RedirectResponse("/projects", 303)
