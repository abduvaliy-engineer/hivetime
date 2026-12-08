"""Dashboard views of tracked time."""

from collections.abc import Iterable, Sequence
from datetime import date, datetime, time, timedelta, tzinfo
from typing import Any
from zoneinfo import ZoneInfo

from sqlalchemy.orm import Session

from app.models import TimeEntry, TimeEntryChange, User, active_seconds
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


# Entries carry no timezone yet; until they do, every entry is read on Tashkent's clock (Q91).
ENTRY_ZONE = ZoneInfo("Asia/Tashkent")
ENTRY_CITY = "Tashkent"
TIMESHEET_ROWS = 5


def _hour_pieces(entry: TimeEntry, start: datetime, stop: datetime) -> list[tuple[datetime, float, float | None]]:
    """Split one entry into the clock hours it touches, inside a window.

    Args:
        entry: The time entry.
        start: First moment of the window.
        stop: Moment the window ends.

    Returns:
        For each hour, its local start, the tracked seconds and the active seconds (None when not measured).
    """
    pieces = []
    moment, end = max(entry.started_at, start), min(entry.stopped_at, stop)
    while moment < end:
        local = moment.astimezone(ENTRY_ZONE)
        hour = local.replace(minute=0, second=0, microsecond=0)
        piece_end = min(end, hour + timedelta(hours=1))
        active = active_seconds(entry, hour, hour + timedelta(hours=1)) if entry.activity_known else None
        pieces.append((hour, (piece_end - moment).total_seconds(), active))
        moment = piece_end
    return pieces


def overview(session: Session, user: User, today: date) -> dict[str, Any]:
    """Collect what the Dashboard page shows: this week's and last week's hours per clock hour, and today's entries.

    Args:
        session: Database session.
        user: The logged-in user. An Owner gets the organization, a Member their own time.
        today: The viewer's today; its Monday starts the week.

    Returns:
        The viewer, the week's Monday, the hour pieces of both weeks and today's timesheet rows.
    """
    monday = today - timedelta(days=today.weekday())
    week_start = datetime.combine(monday, time(), ENTRY_ZONE)
    start, stop = week_start - timedelta(days=7), week_start + timedelta(days=7)
    pieces: dict[tuple[Any, ...], list[float | None]] = {}
    timesheet = []
    for entry in sorted(time_entries.list_entries(session, user, start, stop), key=lambda e: e.started_at):
        who = (entry.user_id, label(entry.user), entry.task.project.name, entry.task.name)
        for hour, tracked, active in _hour_pieces(entry, start, stop):
            key = (*who, -1 if hour < week_start else 0, hour.weekday(), hour.hour)
            piece = pieces.setdefault(key, [0.0, None])
            piece[0] = (piece[0] or 0) + tracked
            if active is not None:
                piece[1] = (piece[1] or 0) + active
        begin, end = entry.started_at.astimezone(ENTRY_ZONE), entry.stopped_at.astimezone(ENTRY_ZONE)
        if begin.date() == today:
            timesheet.append({
                "user_id": entry.user_id, "person": who[1], "project": who[2], "task": who[3],
                "start": begin.strftime("%H:%M"), "stop": end.strftime("%H:%M"),
                "seconds": round((entry.stopped_at - entry.started_at).total_seconds()),
            })
    return {
        "me": {"id": user.id, "email": user.email, "role": user.role.value, "organization": user.organization.name},
        "week": monday.isoformat(),
        "today": today.isoformat(),
        "city": ENTRY_CITY,
        "pieces": [
            {"user_id": k[0], "person": k[1], "project": k[2], "task": k[3], "week": k[4], "day": k[5], "hour": k[6],
             "tracked": round(v[0] or 0), "active": None if v[1] is None else round(v[1])}
            for k, v in sorted(pieces.items(), key=lambda kv: (kv[0][4], kv[0][5], kv[0][6], kv[0][1]))
        ],
        "timesheet": timesheet[-TIMESHEET_ROWS:],
    }


def local_today() -> date:
    """Today's date on the entries' clock.

    Returns:
        The date in Tashkent right now.
    """
    return datetime.now(ENTRY_ZONE).date()
