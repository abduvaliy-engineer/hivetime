"""Time entries: uploaded by sync, seen and changed by their user and by an Owner."""

import uuid
from collections.abc import Sequence
from datetime import UTC, datetime
from typing import Any

from sqlalchemy import Select, and_, or_, select
from sqlalchemy.exc import IntegrityError
from sqlalchemy.orm import Session, selectinload

from app.models import BLOCK, ActivityBlock, ChangeAction, Role, Task, TimeEntry, TimeEntryChange, User
from app.services.projects import find_task


class TimeEntryNotFound(Exception):
    """The user can see no time entry with that id."""


class StopNotAfterStart(Exception):
    """The time entry would stop at or before its start."""


class BadActivity(Exception):
    """An activity block is off the 10-minute grid, outside its entry, or given twice."""


def _activity_blocks(
    activity: list[tuple[datetime, int]], started_at: datetime, stopped_at: datetime
) -> list[ActivityBlock]:
    """Check the uploaded activity blocks of an entry and turn them into rows.

    Args:
        activity: Block start and active seconds, as the desktop app measured them.
        started_at: When the entry starts.
        stopped_at: When the entry stops.

    Returns:
        The rows to store with the entry.

    Raises:
        BadActivity: If a block does not start on :00, :10, ..., does not overlap the entry, or repeats.
    """
    starts = [block_start.astimezone(UTC) for block_start, _ in activity]
    if len(set(starts)) != len(starts):
        raise BadActivity("Each activity block may be sent once")
    for block_start in starts:
        if block_start.minute % 10 or block_start.second or block_start.microsecond:
            raise BadActivity("An activity block must start on a 10-minute mark")
        if not (block_start < stopped_at and block_start + BLOCK > started_at):
            raise BadActivity("An activity block must overlap its time entry")
    return [ActivityBlock(block_start=start, active_seconds=seconds) for start, (_, seconds) in zip(starts, activity)]


def _visible(user: User) -> Select[tuple[TimeEntry]]:
    """Select the time entries a user may see and change.

    Args:
        user: The logged-in user.

    Returns:
        A select of everyone's entries in the organization for an Owner, of their own for a Member.
    """
    if user.role is Role.OWNER:
        visible = select(TimeEntry).join(User).where(User.organization_id == user.organization_id)
    else:
        visible = select(TimeEntry).where(TimeEntry.user_id == user.id)
    return visible.where(TimeEntry.deleted_at.is_(None))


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
    session: Session,
    user: User,
    client_id: uuid.UUID,
    task_id: int,
    started_at: datetime,
    stopped_at: datetime,
    activity: list[tuple[datetime, int]] | None = None,
) -> tuple[TimeEntry, bool]:
    """Store a time entry from sync, once per client id and user.

    Args:
        session: Database session.
        user: The user who tracked the time.
        client_id: Id the desktop app gave the entry.
        task_id: Id of the task the time was tracked on. An archived task is fine: it may have been archived while the app was offline.
        started_at: When the entry starts.
        stopped_at: When the entry stops.
        activity: Block start and active seconds per 10-minute block, or None when the app could not measure input.

    Returns:
        The stored entry, and whether this upload created it. An upload of a known client id returns the stored entry unchanged.

    Raises:
        TaskNotFound: If the task id is unknown or belongs to another organization.
        StopNotAfterStart: If the stop is at or before the start.
        BadActivity: If an activity block is off the grid, outside the entry, or repeated.
    """
    find_task(session, user.organization_id, task_id)
    _check_times(started_at, stopped_at)
    entry = TimeEntry(
        client_id=client_id,
        user_id=user.id,
        task_id=task_id,
        started_at=started_at,
        stopped_at=stopped_at,
        activity_known=activity is not None,
        activity=_activity_blocks(activity or [], started_at, stopped_at),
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
        start: If given, only entries that still ran at or after this moment.
        stop: If given, only entries that started before this moment.

    Returns:
        The entries, newest first, with their user, task and project loaded.
    """
    entries = _visible(user).options(
        selectinload(TimeEntry.user),
        selectinload(TimeEntry.task).selectinload(Task.project),
        selectinload(TimeEntry.activity),
    )
    if start:
        entries = entries.where(TimeEntry.stopped_at > start)
    if stop:
        entries = entries.where(TimeEntry.started_at < stop)
    return session.scalars(entries.order_by(TimeEntry.started_at.desc(), TimeEntry.id.desc())).all()


def _record(session: Session, user: User, entry: TimeEntry, action: ChangeAction, reason: str) -> TimeEntryChange:
    """Start a history row holding the entry's times before the change.

    Args:
        session: Database session.
        user: Who makes the change.
        entry: The time entry, not changed yet.
        action: Edit or delete.
        reason: Why, as the user typed it.

    Returns:
        The history row, added to the session.
    """
    change = TimeEntryChange(
        entry=entry,
        changer=user,
        action=action,
        old_started_at=entry.started_at,
        old_stopped_at=entry.stopped_at,
        reason=reason,
        changed_at=datetime.now(UTC),
    )
    session.add(change)
    return change


def list_changes(
    session: Session, user: User, start: datetime | None = None, stop: datetime | None = None
) -> Sequence[TimeEntryChange]:
    """List the edits and deletes of the time entries a user may see, deleted entries included.

    Args:
        session: Database session.
        user: The logged-in user. An Owner gets the organization's, a Member those of their own entries.
        start: With `stop`, only changes to time inside this window, before or after the change.
        stop: Moment the window ends.

    Returns:
        The changes, newest first, with the entry, its user, task and project and the changer loaded.
    """
    changes = (
        select(TimeEntryChange)
        .join(TimeEntryChange.entry)
        .join(TimeEntry.user)
        .options(
            selectinload(TimeEntryChange.changer),
            selectinload(TimeEntryChange.entry).selectinload(TimeEntry.user),
            selectinload(TimeEntryChange.entry).selectinload(TimeEntry.task).selectinload(Task.project),
        )
    )
    if user.role is Role.OWNER:
        changes = changes.where(User.organization_id == user.organization_id)
    else:
        changes = changes.where(TimeEntry.user_id == user.id)
    if start and stop:
        # The new times are null for a delete, which leaves the old ones to match.
        changes = changes.where(
            or_(
                and_(TimeEntryChange.old_stopped_at > start, TimeEntryChange.old_started_at < stop),
                and_(TimeEntryChange.new_stopped_at > start, TimeEntryChange.new_started_at < stop),
            )
        )
    return session.scalars(changes.order_by(TimeEntryChange.changed_at.desc(), TimeEntryChange.id.desc())).all()


def edit_entry(session: Session, user: User, entry_id: int, changes: dict[str, Any], reason: str) -> TimeEntry:
    """Change the start or stop of a time entry and keep the old times in the history.

    Args:
        session: Database session.
        user: The logged-in user.
        entry_id: Id of the time entry.
        changes: New values for `started_at` and `stopped_at`, either may be left out.
        reason: Why the time changes.

    Returns:
        The changed entry.

    Raises:
        TimeEntryNotFound: If the id is unknown or the user may not see the entry.
        StopNotAfterStart: If the stop would be at or before the start.
    """
    entry = _entry(session, user, entry_id)
    _check_times(changes.get("started_at", entry.started_at), changes.get("stopped_at", entry.stopped_at))
    change = _record(session, user, entry, ChangeAction.EDIT, reason)
    for column, value in changes.items():
        setattr(entry, column, value)
    change.new_started_at, change.new_stopped_at = entry.started_at, entry.stopped_at
    session.commit()
    return entry


def delete_entry(session: Session, user: User, entry_id: int, reason: str) -> None:
    """Delete a time entry and keep its times in the history.

    Args:
        session: Database session.
        user: The logged-in user.
        entry_id: Id of the time entry.
        reason: Why the time is deleted.

    Raises:
        TimeEntryNotFound: If the id is unknown or the user may not see the entry.
    """
    entry = _entry(session, user, entry_id)
    _record(session, user, entry, ChangeAction.DELETE, reason)
    entry.deleted_at = datetime.now(UTC)
    session.commit()
