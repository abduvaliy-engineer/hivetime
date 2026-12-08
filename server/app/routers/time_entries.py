"""Time entries: sync uploads them, their user and an Owner list, edit and delete them."""

import uuid
from collections.abc import Sequence
from datetime import datetime
from typing import Any

from typing import Annotated

from fastapi import APIRouter, Depends, HTTPException, Query, Response
from pydantic import AwareDatetime, BaseModel, ConfigDict, Field, StringConstraints
from sqlalchemy.orm import Session

from app.db import get_session
from app.dependencies import current_user
from app.models import ChangeAction, TimeEntry, TimeEntryChange, User
from app.services import time_entries
from app.services.projects import TaskNotFound

router = APIRouter(prefix="/api/time-entries", tags=["time entries"])


class Block(BaseModel):
    """Seconds with keyboard or mouse input in one 10-minute block (starting at :00, :10, ...)."""

    block_start: AwareDatetime
    active_seconds: int = Field(ge=0, le=600)


class Upload(BaseModel):
    """A time entry recorded by the desktop app. `activity` is null when the app could not measure input."""

    client_id: uuid.UUID
    task_id: int
    started_at: AwareDatetime
    stopped_at: AwareDatetime
    activity: list[Block] | None = None


Reason = Annotated[str, StringConstraints(strip_whitespace=True, min_length=1, max_length=500)]


class Changes(BaseModel):
    """What to change on a time entry and why. A time left out or null stays as it is."""

    started_at: AwareDatetime | None = None
    stopped_at: AwareDatetime | None = None
    reason: Reason


class TimeEntryOut(BaseModel):
    """A time entry as the API shows it, times in UTC."""

    model_config = ConfigDict(from_attributes=True)

    id: int
    client_id: uuid.UUID
    user_id: int
    task_id: int
    started_at: datetime
    stopped_at: datetime
    activity_percent: int | None


class ChangeOut(BaseModel):
    """One edit or delete of a time entry, times in UTC. New times are null for a delete."""

    model_config = ConfigDict(from_attributes=True)

    id: int
    entry_id: int
    changed_by: int
    action: ChangeAction
    old_started_at: datetime
    old_stopped_at: datetime
    new_started_at: datetime | None
    new_stopped_at: datetime | None
    reason: str
    changed_at: datetime


NO_ENTRY: dict[int | str, dict[str, Any]] = {404: {"description": "You can see no such time entry."}}
BAD_TIMES = "A time entry must stop after it starts"


# The form feed ends the OpenAPI description so Args, Returns and Raises stay out of the API docs.
@router.get("", response_model=list[TimeEntryOut])
def list_entries(user: User = Depends(current_user), session: Session = Depends(get_session)) -> Sequence[TimeEntry]:
    """List time entries, newest first. An Owner sees everyone's in the organization, a Member their own.

    \f
    Args:
        user: The logged-in Owner or Member.
        session: Database session.

    Returns:
        The entries, newest first.
    """
    return time_entries.list_entries(session, user)


@router.get("/changes", response_model=list[ChangeOut])
def list_changes(
    user: User = Depends(current_user), session: Session = Depends(get_session)
) -> Sequence[TimeEntryChange]:
    """List edits and deletes of time entries with their reasons, newest first.

    An Owner sees the organization's, a Member those of their own entries.

    \f
    Args:
        user: The logged-in Owner or Member.
        session: Database session.

    Returns:
        The changes, newest first.
    """
    return time_entries.list_changes(session, user)


@router.post(
    "",
    status_code=201,
    response_model=TimeEntryOut,
    responses={
        200: {"description": "This client id was uploaded before. The stored entry is returned unchanged."},
        404: {"description": "The organization has no such task."},
    },
)
def upload_entry(
    body: Upload, response: Response, user: User = Depends(current_user), session: Session = Depends(get_session)
) -> TimeEntry:
    """Upload a time entry from sync. Sending the same `client_id` again never duplicates it.

    \f
    Args:
        body: The entry with the id the desktop app gave it.
        response: Used to answer 200 instead of 201 for a repeated upload.
        user: The logged-in user who tracked the time.
        session: Database session.

    Returns:
        The stored entry.

    Raises:
        HTTPException: 404 if the user's organization has no such task, 422 if the stop is not after the start.
    """
    try:
        activity = None if body.activity is None else [(b.block_start, b.active_seconds) for b in body.activity]
        entry, created = time_entries.upload_entry(
            session, user, body.client_id, body.task_id, body.started_at, body.stopped_at, activity
        )
    except TaskNotFound:
        raise HTTPException(404, "Task not found") from None
    except time_entries.StopNotAfterStart:
        raise HTTPException(422, BAD_TIMES) from None
    except time_entries.BadActivity as e:
        raise HTTPException(422, str(e)) from None
    if not created:
        response.status_code = 200
    return entry


@router.patch("/{entry_id}", response_model=TimeEntryOut, responses=NO_ENTRY)
def edit_entry(
    entry_id: int, body: Changes, user: User = Depends(current_user), session: Session = Depends(get_session)
) -> TimeEntry:
    """Change the start or stop of a time entry you can see. The `reason` is kept in the change history.

    \f
    Args:
        entry_id: Id of the time entry.
        body: The changes.
        user: The logged-in Owner or Member.
        session: Database session.

    Returns:
        The changed entry.

    Raises:
        HTTPException: 404 if the user can see no such entry, 422 if the stop would not be after the start.
    """
    try:
        times = body.model_dump(exclude_none=True, exclude={"reason"})
        return time_entries.edit_entry(session, user, entry_id, times, body.reason)
    except time_entries.TimeEntryNotFound:
        raise HTTPException(404, "Time entry not found") from None
    except time_entries.StopNotAfterStart:
        raise HTTPException(422, BAD_TIMES) from None


@router.delete("/{entry_id}", status_code=204, responses=NO_ENTRY)
def delete_entry(
    entry_id: int,
    reason: Annotated[Reason, Query()],
    user: User = Depends(current_user),
    session: Session = Depends(get_session),
) -> None:
    """Delete a time entry you can see. The `reason` is kept in the change history.

    \f
    Args:
        entry_id: Id of the time entry.
        reason: Why the time is deleted.
        user: The logged-in Owner or Member.
        session: Database session.

    Raises:
        HTTPException: 404 if the user can see no such entry.
    """
    try:
        time_entries.delete_entry(session, user, entry_id, reason)
    except time_entries.TimeEntryNotFound:
        raise HTTPException(404, "Time entry not found") from None
