"""Screenshots: uploaded by sync, seen by their user and an Owner, deleted with a reason (Q102 to Q106)."""

import os
import uuid
from collections.abc import Sequence
from datetime import UTC, datetime, timedelta
from pathlib import Path

from sqlalchemy import Select, delete, make_url, select, update
from sqlalchemy.exc import IntegrityError
from sqlalchemy.orm import Session, selectinload

from app.db import DATABASE_URL
from app.models import BLOCK, ActivityBlock, ChangeAction, Role, Screenshot, Task, TimeEntry, User
from app.services import time_entries

# Beside the SQLite file, where the server can already write; any other database gives the working directory.
_DEFAULT_DIR = Path(make_url(DATABASE_URL).database or "").parent / "screenshots"
SCREENSHOTS_DIR = Path(os.environ.get("SCREENSHOTS_DIR", _DEFAULT_DIR))
MAX_BYTES = 2 * 1024 * 1024
KEEP = timedelta(days=90)
PRUNE_EVERY = timedelta(hours=1)
_pruned_at = datetime.min.replace(tzinfo=UTC)


class ScreenshotNotFound(Exception):
    """The user can see no screenshot with that id, or no time entry with that client id."""


class NotInEntry(Exception):
    """The screenshot was taken outside the time entry it names."""


def path(shot: Screenshot) -> Path:
    """Where a screenshot's JPEG lives.

    Args:
        shot: The screenshot.

    Returns:
        The file path. A screenshot stored before file names were kept has its file named by id.
    """
    return SCREENSHOTS_DIR / (shot.file_name or f"{shot.id}.jpg")


def block_start(moment: datetime) -> datetime:
    """Find the 10-minute clock block a moment lies in.

    Args:
        moment: An aware datetime.

    Returns:
        The block's start in UTC, on :00, :10, ...
    """
    moment = moment.astimezone(UTC)
    return moment.replace(minute=moment.minute - moment.minute % 10, second=0, microsecond=0)


def prune(session: Session, now: datetime) -> None:
    """Delete screenshots older than 90 days with their files (Q105).

    Args:
        session: Database session.
        now: The current moment.
    """
    old = session.scalars(select(Screenshot).where(Screenshot.taken_at < now - KEEP)).all()
    files = [path(shot) for shot in old]
    for shot in old:
        session.delete(shot)
    session.commit()
    for file in files:
        file.unlink(missing_ok=True)


def upload(
    session: Session, user: User, client_id: uuid.UUID, entry_client_id: uuid.UUID, taken_at: datetime, jpeg: bytes
) -> tuple[Screenshot, bool]:
    """Store a screenshot from sync, once per client id and user.

    Args:
        session: Database session.
        user: The user who took it.
        client_id: Id the desktop app gave the screenshot.
        entry_client_id: Client id of the user's time entry it was taken in.
        taken_at: When it was taken.
        jpeg: The image, already checked to be a JPEG of at most MAX_BYTES.

    Returns:
        The stored screenshot, and whether this upload created it.

    Raises:
        ScreenshotNotFound: If the user has no such time entry.
        NotInEntry: If taken_at lies outside the entry.
    """
    global _pruned_at
    now = datetime.now(UTC)
    # shortcut: pruning rides on uploads at most hourly, so a server nobody uploads to keeps old files; use a cron job if that matters.
    if now - _pruned_at >= PRUNE_EVERY:
        _pruned_at = now
        prune(session, now)
    entry = session.scalar(
        select(TimeEntry).filter_by(user_id=user.id, client_id=entry_client_id, deleted_at=None)
    )
    if entry is None:
        raise ScreenshotNotFound(entry_client_id)
    if not entry.started_at <= taken_at <= entry.stopped_at:
        raise NotInEntry
    shot = Screenshot(
        client_id=client_id,
        user_id=user.id,
        entry_id=entry.id,
        taken_at=taken_at,
        file_name=f"{uuid.uuid4()}.jpg",
    )
    session.add(shot)
    try:
        session.flush()
    except IntegrityError:
        session.rollback()
        return session.scalars(select(Screenshot).filter_by(user_id=user.id, client_id=client_id)).one(), False
    SCREENSHOTS_DIR.mkdir(parents=True, exist_ok=True)
    file = path(shot)
    try:
        file.write_bytes(jpeg)
        session.commit()
    except Exception:
        # Without its row nothing would ever delete the file.
        file.unlink(missing_ok=True)
        raise
    return shot, True


def _visible(user: User) -> Select[tuple[Screenshot]]:
    """Select the screenshots a user may see and delete (Q104).

    Args:
        user: The logged-in user.

    Returns:
        A select of everyone's screenshots in the organization for an Owner, of their own for a Member.
    """
    shots = select(Screenshot).join(Screenshot.entry).where(TimeEntry.deleted_at.is_(None))
    if user.role is Role.OWNER:
        return shots.join(TimeEntry.user).where(User.organization_id == user.organization_id)
    return shots.where(Screenshot.user_id == user.id)


def find(session: Session, user: User, shot_id: int) -> Screenshot:
    """Find a screenshot the user may see.

    Args:
        session: Database session.
        user: The logged-in user.
        shot_id: Id of the screenshot.

    Returns:
        The screenshot.

    Raises:
        ScreenshotNotFound: If the id is unknown or the user may not see it.
    """
    shot = session.scalar(_visible(user).where(Screenshot.id == shot_id))
    if shot is None:
        raise ScreenshotNotFound(shot_id)
    return shot


def list_screenshots(session: Session, user: User, start: datetime, stop: datetime) -> Sequence[Screenshot]:
    """List the screenshots a user may see, taken in a window.

    Args:
        session: Database session.
        user: The logged-in user.
        start: First moment of the window.
        stop: Moment the window ends.

    Returns:
        The screenshots, oldest first, with their entry, its user, task, project and activity loaded.
    """
    entry = selectinload(Screenshot.entry)
    shots = _visible(user).options(
        entry.selectinload(TimeEntry.user),
        entry.selectinload(TimeEntry.task).selectinload(Task.project),
        entry.selectinload(TimeEntry.activity),
    )
    shots = shots.where(Screenshot.taken_at >= start, Screenshot.taken_at < stop)
    return session.scalars(shots.order_by(Screenshot.taken_at, Screenshot.id)).all()


def _split_off(session: Session, user: User, entry: TimeEntry, start: datetime, reason: str) -> None:
    """Move the part of an entry from `start` on into a new entry, with its activity and screenshots.

    Args:
        session: Database session.
        user: Who makes the change.
        entry: The time entry, not changed yet.
        start: Where the new entry starts.
        reason: Why, kept in the new entry's history row.
    """
    rest = TimeEntry(
        client_id=uuid.uuid4(),
        user_id=entry.user_id,
        task_id=entry.task_id,
        started_at=entry.started_at,
        stopped_at=entry.stopped_at,
        activity_known=entry.activity_known,
    )
    session.add(rest)
    # The history shows the split as two edits of the same old times, one per part.
    change = time_entries._record(session, user, rest, ChangeAction.EDIT, reason)
    rest.started_at = start
    change.new_started_at, change.new_stopped_at = rest.started_at, rest.stopped_at
    session.flush()
    later = ActivityBlock.entry_id == entry.id, ActivityBlock.block_start >= start
    session.execute(update(ActivityBlock).where(*later).values(entry_id=rest.id))
    shots = Screenshot.entry_id == entry.id, Screenshot.taken_at >= start
    session.execute(update(Screenshot).where(*shots).values(entry_id=rest.id))


def delete_screenshot(session: Session, user: User, shot_id: int, reason: str) -> None:
    """Delete a screenshot and stop counting its block: the entry is trimmed, split or deleted (Q104).

    When the entry was trimmed so that the block lies outside it, only the screenshot goes (Q176).

    Args:
        session: Database session.
        user: The logged-in user.
        shot_id: Id of the screenshot.
        reason: Why, kept in the change history when the entry changes.

    Raises:
        ScreenshotNotFound: If the id is unknown or the user may not see it.
    """
    shot = find(session, user, shot_id)
    entry = shot.entry
    block = block_start(shot.taken_at)
    cut_from, cut_to = max(block, entry.started_at), min(block + BLOCK, entry.stopped_at)
    if cut_from >= cut_to:
        file = path(shot)
        session.delete(shot)
        session.commit()
        file.unlink(missing_ok=True)
        return
    gone = session.scalars(
        select(Screenshot).where(
            Screenshot.entry_id == entry.id, Screenshot.taken_at >= block, Screenshot.taken_at < block + BLOCK
        )
    ).all()
    files = [path(each) for each in gone]
    for each in gone:
        session.delete(each)
    session.execute(delete(ActivityBlock).where(ActivityBlock.entry_id == entry.id, ActivityBlock.block_start == block))
    if entry.started_at < cut_from and cut_to < entry.stopped_at:
        _split_off(session, user, entry, cut_to, reason)
    # edit_entry and delete_entry commit everything above together with their history row.
    if entry.started_at < cut_from:
        time_entries.edit_entry(session, user, entry.id, {"stopped_at": cut_from}, reason)
    elif cut_to < entry.stopped_at:
        time_entries.edit_entry(session, user, entry.id, {"started_at": cut_to}, reason)
    else:
        time_entries.delete_entry(session, user, entry.id, reason)
    for file in files:
        file.unlink(missing_ok=True)
