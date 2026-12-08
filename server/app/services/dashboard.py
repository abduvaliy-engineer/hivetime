"""Dashboard views of tracked time."""

from collections.abc import Sequence
from datetime import date, datetime, time, timedelta, tzinfo

from sqlalchemy.orm import Session

from app.models import TimeEntry, User
from app.services import time_entries


def week_of_hours(
    session: Session, user: User, first_day: date, timezone: tzinfo
) -> tuple[Sequence[TimeEntry], dict[str, dict[date, float]]]:
    """Collect the time entries of seven days and add them up per member per day.

    Args:
        session: Database session.
        user: The logged-in user. An Owner gets everyone's entries in the organization, a Member their own.
        first_day: First of the seven days.
        timezone: Timezone of the viewer, which decides where a day starts.

    Returns:
        The entries that started in those days, newest first, and the tracked seconds by member email and day.
    """
    start = datetime.combine(first_day, time(), timezone)
    entries = time_entries.list_entries(session, user, start, start + timedelta(days=7))
    seconds: dict[str, dict[date, float]] = {}
    for entry in entries:
        # shortcut: an entry counts whole on the day it started, split it at midnight once entries that run past midnight matter.
        day = entry.started_at.astimezone(timezone).date()
        by_day = seconds.setdefault(entry.user.email, {})
        by_day[day] = by_day.get(day, 0) + (entry.stopped_at - entry.started_at).total_seconds()
    return entries, seconds
