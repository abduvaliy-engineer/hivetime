"""Time page data and writes for the web app, behind the login cookie (Q180). The rules are the API's own."""

from datetime import date
from typing import Any

from fastapi import APIRouter, Depends
from pydantic import BaseModel, NaiveDatetime
from sqlalchemy.orm import Session

from app.db import get_session
from app.dependencies import dashboard_user
from app.models import User
from app.routers import time_entries as entry_api
from app.services import dashboard, time_page

# Under /dashboard/data like the Dashboard's own route (Q147), and out of the contract with the desktop app.
router = APIRouter(prefix="/dashboard/data/time", include_in_schema=False)


class ClockChanges(BaseModel):
    """New times of an entry as typed on the entries' clock, and why. A time left out or null stays as it is."""

    start: NaiveDatetime | None = None
    stop: NaiveDatetime | None = None
    reason: entry_api.Reason


class Removal(BaseModel):
    """Why a time entry is deleted. In the body, so the reason stays out of the server's access log."""

    reason: entry_api.Reason


@router.get("")
def time_week(
    week: date | None = None, user: User = Depends(dashboard_user), session: Session = Depends(get_session)
) -> dict[str, Any]:
    """Give the Time page one week of entries and changes: everyone's for an Owner, their own for a Member.

    Args:
        week: Any day of the week; defaults to today on the entries' clock.
        user: The logged-in Owner or Member, from the cookie.
        session: Database session.

    Returns:
        The page's data as JSON.
    """
    return time_page.week(session, user, week or dashboard.local_today())


@router.patch("/{entry_id}", response_model=entry_api.TimeEntryOut)
def edit_entry(
    entry_id: int,
    body: ClockChanges,
    user: User = Depends(dashboard_user),
    session: Session = Depends(get_session),
) -> Any:
    """Change the start or stop of a time entry the user can see, with a reason (Q24, Q28).

    Args:
        entry_id: Id of the time entry.
        body: The new times and the reason.
        user: The logged-in Owner or Member, from the cookie.
        session: Database session.

    Returns:
        The changed entry, as the API shows it.

    Raises:
        HTTPException: 404 if the user can see no such entry, 422 if the stop would not be after the start.
    """
    changes = entry_api.Changes(
        started_at=time_page.from_entry_clock(body.start),
        stopped_at=time_page.from_entry_clock(body.stop),
        reason=body.reason,
    )
    return entry_api.edit_entry(entry_id, changes, user, session)


@router.delete("/{entry_id}", status_code=204)
def delete_entry(
    entry_id: int, body: Removal, user: User = Depends(dashboard_user), session: Session = Depends(get_session)
) -> None:
    """Delete a time entry the user can see, with a reason (Q24, Q28).

    Args:
        entry_id: Id of the time entry.
        body: The reason.
        user: The logged-in Owner or Member, from the cookie.
        session: Database session.

    Raises:
        HTTPException: 404 if the user can see no such entry.
    """
    entry_api.delete_entry(entry_id, body.reason, user, session)
