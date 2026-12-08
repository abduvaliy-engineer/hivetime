"""Dashboard views of tracked time."""

from collections.abc import Iterable, Sequence
from datetime import date, datetime, time, timedelta, tzinfo

from sqlalchemy.orm import Session

from app.models import BLOCK, Screenshot, TimeEntry, TimeEntryChange, User, active_seconds
from app.services import screenshots, time_entries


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


class Day:
    """Tracked and active seconds of one member on one day."""

    def __init__(self) -> None:
        """Start a day with nothing tracked."""
        self.tracked = 0.0
        # Only time from entries whose activity was measured; a percent of unmeasured time would be made up.
        self.measured = 0.0
        self.active = 0.0

    @property
    def percent(self) -> int | None:
        """Activity % of the measured time.

        Returns:
            0 to 100, or None when no measured time exists.
        """
        return round(100 * self.active / self.measured) if self.measured else None


def total(days: Iterable[Day]) -> Day:
    """Add days up, for the week's total.

    Args:
        days: The days.

    Returns:
        One day holding all of them.
    """
    week = Day()
    for day in days:
        week.tracked += day.tracked
        week.measured += day.measured
        week.active += day.active
    return week


def week_of_hours(
    session: Session, user: User, first_day: date, timezone: tzinfo
) -> tuple[Sequence[TimeEntry], dict[str, dict[date, Day]], Sequence[TimeEntryChange]]:
    """Collect seven days of time entries, add them up per member per day, and list that week's changes.

    Args:
        session: Database session.
        user: The logged-in user. An Owner gets everyone's entries in the organization, a Member their own.
        first_day: First of the seven days.
        timezone: Timezone of the viewer, which decides where a day starts.

    Returns:
        The entries that ran in those days (newest first), the tracked and active seconds by member label
        and day (an entry over midnight counts on both days), and the edits and deletes made in those days.
    """
    start = datetime.combine(first_day, time(), timezone)
    stop = datetime.combine(first_day + timedelta(days=7), time(), timezone)
    entries = time_entries.list_entries(session, user, start, stop)
    days: dict[str, dict[date, Day]] = {}
    for entry in entries:
        by_day = days.setdefault(label(entry.user), {})
        for day, tracked in _seconds_per_day(entry, start, stop, timezone).items():
            stats = by_day.setdefault(day, Day())
            stats.tracked += tracked
            if entry.activity_known:
                stats.measured += tracked
                day_start = datetime.combine(day, time(), timezone)
                stats.active += active_seconds(entry, day_start, day_start + timedelta(days=1))
    return entries, days, time_entries.list_changes(session, user, start, stop)


def block_percent(shot: Screenshot) -> int | None:
    """Activity % of the 10-minute block a screenshot was taken in.

    Args:
        shot: The screenshot, with its entry and the entry's activity loaded.

    Returns:
        0 to 100 of the seconds the entry tracked in that block, or None when the app could not measure input.
    """
    entry = shot.entry
    start = screenshots.block_start(shot.taken_at)
    tracked = (min(start + BLOCK, entry.stopped_at) - max(start, entry.started_at)).total_seconds()
    # A screenshot taken in the very second its entry stops on a block edge has no tracked time in its block.
    if not entry.activity_known or tracked <= 0:
        return None
    return round(100 * active_seconds(entry, start, start + BLOCK) / tracked)
