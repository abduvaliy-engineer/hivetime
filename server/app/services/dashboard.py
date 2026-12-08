"""Dashboard views of tracked time."""

from collections.abc import Sequence
from datetime import date, datetime, time, timedelta, tzinfo

from sqlalchemy.orm import Session

from app.models import TimeEntry, TimeEntryChange, User
from app.services import time_entries


def label(user: User) -> str:
    """Name a person in reports, marking someone who was removed (Q30).

    Args:
        user: The person.

    Returns:
        Their email, with " (removed)" after it once removed.
    """
    return f"{user.email} (removed)" if user.removed else user.email


def _seconds_per_day(entry: TimeEntry, start: datetime, stop: datetime, timezone: tzinfo) -> dict[date, float]:
    """Split one entry into the tracked seconds of each day it touches, inside a window.

    Args:
        entry: The time entry.
        start: First moment of the window.
        stop: Moment the window ends.
        timezone: Timezone of the viewer, which decides where a day starts.

    Returns:
        Seconds per day, only for days inside the window.
    """
    by_day: dict[date, float] = {}
    moment, end = max(entry.started_at, start), min(entry.stopped_at, stop)
    while moment < end:
        local = moment.astimezone(timezone)
        next_midnight = datetime.combine(local.date() + timedelta(days=1), time(), timezone)
        piece_end = min(end, next_midnight)
        by_day[local.date()] = by_day.get(local.date(), 0) + (piece_end - moment).total_seconds()
        moment = piece_end
    return by_day


def week_of_hours(
    session: Session, user: User, first_day: date, timezone: tzinfo
) -> tuple[Sequence[TimeEntry], dict[str, dict[date, float]], Sequence[TimeEntryChange]]:
    """Collect seven days of time entries, add them up per member per day, and list that week's changes.

    Args:
        session: Database session.
        user: The logged-in user. An Owner gets everyone's entries in the organization, a Member their own.
        first_day: First of the seven days.
        timezone: Timezone of the viewer, which decides where a day starts.

    Returns:
        The entries that ran in those days (newest first), the tracked seconds by member label and day
        (an entry over midnight counts on both days), and the edits and deletes made in those days.
    """
    start = datetime.combine(first_day, time(), timezone)
    stop = datetime.combine(first_day + timedelta(days=7), time(), timezone)
    entries = time_entries.list_entries(session, user, start, stop)
    seconds: dict[str, dict[date, float]] = {}
    for entry in entries:
        by_day = seconds.setdefault(label(entry.user), {})
        for day, tracked in _seconds_per_day(entry, start, stop, timezone).items():
            by_day[day] = by_day.get(day, 0) + tracked
    return entries, seconds, time_entries.list_changes(session, user, start, stop)
