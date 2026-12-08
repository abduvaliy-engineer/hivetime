"""Time entries: uploaded by sync, seen and changed by their user and by an Owner."""

import uuid
from collections.abc import Sequence
from datetime import datetime
from typing import Any

from sqlalchemy import Select, select
from sqlalchemy.exc import IntegrityError
from sqlalchemy.orm import Session

from app.models import Role, TimeEntry, User
from app.services.projects import find_task


class TimeEntryNotFound(Exception):
    """The user can see no time entry with that id."""


class StopNotAfterStart(Exception):
    """The time entry would stop at or before its start."""


def _visible(user: User) -> Select[tuple[TimeEntry]]:
    """Select the time entries a user may see and change.

    Args:
        user: The logged-in user.

    Returns:
        A select of everyone's entries in the organization for an Owner, of their own for a Member.
    """
    if user.role is Role.OWNER:
        return select(TimeEntry).join(User).where(User.organization_id == user.organization_id)
    return select(TimeEntry).where(TimeEntry.user_id == user.id)


def _entry(session: Session, user: User, entry_id: int) -> TimeEntry:
    """Find a time entry the user may see.

    Args:
        session: Database session.
        user: The logged-in user.
        entry_id: Id of the time entry.

    Returns:
        The time entry.

    Raises:
        TimeEntryNotFound: If the id is unknown or the user may not see the entry.
    """
    entry = session.scalar(_visible(user).where(TimeEntry.id == entry_id))
    if entry is None:
        raise TimeEntryNotFound(entry_id)
    return entry


def _check_times(started_at: datetime, stopped_at: datetime) -> None:
    """Refuse a time entry that does not run forward.

    Args:
        started_at: When the entry starts.
        stopped_at: When the entry stops.

    Raises:
        StopNotAfterStart: If the stop is at or before the start.
    """
    if stopped_at <= started_at:
        raise StopNotAfterStart


def upload_entry(
    session: Session, user: User, client_id: uuid.UUID, task_id: int, started_at: datetime, stopped_at: datetime
) -> tuple[TimeEntry, bool]:
    """Store a time entry from sync, once per client id and user.

    Args:
        session: Database session.
        user: The user who tracked the time.
        client_id: Id the desktop app gave the entry.
        task_id: Id of the task the time was tracked on. An archived task is fine: it may have been archived while the app was offline.
        started_at: When the entry starts.
        stopped_at: When the entry stops.

    Returns:
        The stored entry, and whether this upload created it. An upload of a known client id returns the stored entry unchanged.

    Raises:
        TaskNotFound: If the task id is unknown or belongs to another organization.
        StopNotAfterStart: If the stop is at or before the start.
    """
    find_task(session, user.organization_id, task_id)
    _check_times(started_at, stopped_at)
    entry = TimeEntry(
        client_id=client_id, user_id=user.id, task_id=task_id, started_at=started_at, stopped_at=stopped_at
    )
    session.add(entry)
    try:
        session.commit()
    except IntegrityError:
        # Insert first and look up on conflict, so two uploads racing each other still end as one entry.
        session.rollback()
        return session.scalars(select(TimeEntry).filter_by(user_id=user.id, client_id=client_id)).one(), False
    return entry, True


def list_entries(
    session: Session, user: User, start: datetime | None = None, stop: datetime | None = None
) -> Sequence[TimeEntry]:
    """List the time entries a user may see.

    Args:
        session: Database session.
        user: The logged-in user.
        start: If given, only entries that started at or after this moment.
        stop: If given, only entries that started before this moment.

    Returns:
        The entries, newest first.
    """
    entries = _visible(user)
    if start:
        entries = entries.where(TimeEntry.started_at >= start)
    if stop:
        entries = entries.where(TimeEntry.started_at < stop)
    return session.scalars(entries.order_by(TimeEntry.started_at.desc(), TimeEntry.id.desc())).all()


def edit_entry(session: Session, user: User, entry_id: int, changes: dict[str, Any]) -> TimeEntry:
    """Change the start or stop of a time entry.

    Args:
        session: Database session.
        user: The logged-in user.
        entry_id: Id of the time entry.
        changes: New values for `started_at` and `stopped_at`, either may be left out.

    Returns:
        The changed entry.

    Raises:
        TimeEntryNotFound: If the id is unknown or the user may not see the entry.
        StopNotAfterStart: If the stop would be at or before the start.
    """
    entry = _entry(session, user, entry_id)
    _check_times(changes.get("started_at", entry.started_at), changes.get("stopped_at", entry.stopped_at))
    for column, value in changes.items():
        setattr(entry, column, value)
    session.commit()
    return entry


def delete_entry(session: Session, user: User, entry_id: int) -> None:
    """Delete a time entry.

    Args:
        session: Database session.
        user: The logged-in user.
        entry_id: Id of the time entry.

    Raises:
        TimeEntryNotFound: If the id is unknown or the user may not see the entry.
    """
    # shortcut: hard delete, so an upload of the same client id after it creates the entry again; keep a tombstone if the desktop app ever re-sends entries it already synced.
    session.delete(_entry(session, user, entry_id))
    session.commit()
