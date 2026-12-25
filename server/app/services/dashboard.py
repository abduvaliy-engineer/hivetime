"""Dashboard views of tracked time."""

from collections.abc import Sequence
from datetime import date, datetime, time, timedelta
from typing import Any
from zoneinfo import ZoneInfo

from sqlalchemy.orm import Session

from app.models import BLOCK, Screenshot, TimeEntry, User, active_seconds
from app.services import screenshots, time_entries


def label(user: User) -> str:
    """Name a person in reports, marking someone who was removed (Q30).

    Args:
        user: The person.

    Returns:
        Their email, with " (removed)" after it once removed.
    """
    return f"{user.email} (removed)" if user.removed else user.email


def viewer(user: User) -> dict[str, Any]:
    """Describe the logged-in user for the web app's sidebar and role checks.

    Args:
        user: The logged-in user.

    Returns:
        Their id, email, role and organization name.
    """
    return {"id": user.id, "email": user.email, "role": user.role.value, "organization": user.organization.name}


# Entries carry no timezone yet; until they do, every entry is read on Tashkent's clock (Q91).
ENTRY_ZONE = ZoneInfo("Asia/Tashkent")
ENTRY_CITY = "Tashkent"
TIMESHEET_ROWS = 5
RECENT_SHOTS = 6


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
        The viewer, the week's Monday, the hour pieces of both weeks, today's timesheet rows and the latest
        screenshots in scope and of the viewer.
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
    shots = screenshots.list_screenshots(session, user, start, stop)
    return {
        "me": viewer(user),
        "week": monday.isoformat(),
        "today": today.isoformat(),
        "city": ENTRY_CITY,
        "pieces": [
            {"user_id": k[0], "person": k[1], "project": k[2], "task": k[3], "week": k[4], "day": k[5], "hour": k[6],
             "tracked": round(v[0] or 0), "active": None if v[1] is None else round(v[1])}
            for k, v in sorted(pieces.items(), key=lambda kv: (kv[0][4], kv[0][5], kv[0][6], kv[0][1]))
        ],
        "timesheet": timesheet[-TIMESHEET_ROWS:],
        "shots": _recent(shots),
        "my_shots": _recent([shot for shot in shots if shot.user_id == user.id]),
    }


def _recent(shots: Sequence[Screenshot]) -> list[dict[str, Any]]:
    """Describe the latest screenshots for the Recent activity card (Q119).

    Args:
        shots: Screenshots, oldest first, with their entry, user, task and activity loaded.

    Returns:
        The latest six, newest first, each with its person, task, local date and time and block activity %.
    """
    recent = []
    for shot in list(shots)[::-1][:RECENT_SHOTS]:
        taken = shot.taken_at.astimezone(ENTRY_ZONE)
        recent.append({
            "id": shot.id, "user_id": shot.user_id, "person": label(shot.entry.user),
            "project": shot.entry.task.project.name, "task": shot.entry.task.name,
            "date": taken.date().isoformat(), "time": taken.strftime("%H:%M"), "percent": block_percent(shot),
        })
    return recent


def local_today() -> date:
    """Today's date on the entries' clock.

    Returns:
        The date in Tashkent right now.
    """
    return datetime.now(ENTRY_ZONE).date()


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
