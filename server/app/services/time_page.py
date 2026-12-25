"""The Time page: one week of time entries and their changes, on the entries' clock (Q180)."""

from datetime import date, datetime, time, timedelta
from typing import Any

from sqlalchemy.orm import Session

from app.models import Role, TimeEntry, TimeEntryChange, User
from app.services import auth, dashboard, time_entries
from app.services.dashboard import ENTRY_CITY, ENTRY_ZONE


def from_entry_clock(moment: datetime | None) -> datetime | None:
    """Read a time typed on the page as a moment on the entries' clock.

    Args:
        moment: Date and time without a timezone, if any.

    Returns:
        The same clock time with the entries' timezone.
    """
    return moment and moment.replace(tzinfo=ENTRY_ZONE)


def _on_entry_clock(moment: datetime | None) -> str | None:
    """Write a moment as the entries' clock shows it.

    Args:
        moment: The moment, if any.

    Returns:
        Local date and time to the second, without a timezone, such as "2026-12-08T14:00:30".
    """
    return moment and moment.astimezone(ENTRY_ZONE).replace(tzinfo=None).isoformat(timespec="seconds")


def _days(entry: TimeEntry, start: datetime, stop: datetime) -> list[dict[str, Any]]:
    """Split one entry at midnight on the entries' clock, inside a window (Q90).

    Args:
        entry: The time entry.
        start: First moment of the window.
        stop: Moment the window ends.

    Returns:
        Each day the entry touches in the window, with the seconds tracked on it.
    """
    days = []
    moment, end = max(entry.started_at, start), min(entry.stopped_at, stop)
    while moment < end:
        day = moment.astimezone(ENTRY_ZONE).date()
        day_end = min(end, datetime.combine(day + timedelta(days=1), time(), ENTRY_ZONE))
        days.append({"date": day.isoformat(), "seconds": round((day_end - moment).total_seconds())})
        moment = day_end
    return days


def _entry(entry: TimeEntry, start: datetime, stop: datetime) -> dict[str, Any]:
    """Describe a time entry for the page.

    Args:
        entry: The time entry, with its user, task, project and activity loaded.
        start: First moment of the week.
        stop: Moment the week ends.

    Returns:
        Whose it is, its task, its local times, its whole length and its days in the week.
    """
    return {
        "id": entry.id, "user_id": entry.user_id, "person": dashboard.label(entry.user),
        "project": entry.task.project.name, "task": entry.task.name,
        "start": _on_entry_clock(entry.started_at), "stop": _on_entry_clock(entry.stopped_at),
        "seconds": round((entry.stopped_at - entry.started_at).total_seconds()),
        "activity": entry.activity_percent, "days": _days(entry, start, stop),
    }


def _change(change: TimeEntryChange) -> dict[str, Any]:
    """Describe one edit or delete for the page's history.

    Args:
        change: The change, with its entry, the entry's user, task and project, and the changer loaded.

    Returns:
        Whose time it is, who changed it and when, the local times before and after, and the reason.
    """
    return {
        "id": change.id, "user_id": change.entry.user_id, "person": dashboard.label(change.entry.user),
        "changed_by": dashboard.label(change.changer), "project": change.entry.task.project.name,
        "task": change.entry.task.name, "action": change.action.value, "changed_at": _on_entry_clock(change.changed_at),
        "old_start": _on_entry_clock(change.old_started_at), "old_stop": _on_entry_clock(change.old_stopped_at),
        "new_start": _on_entry_clock(change.new_started_at), "new_stop": _on_entry_clock(change.new_stopped_at),
        "reason": change.reason,
    }


def week(session: Session, user: User, day: date) -> dict[str, Any]:
    """Collect what the Time page shows for one Monday to Sunday week.

    Args:
        session: Database session.
        user: The logged-in user. An Owner gets the organization, a Member their own time.
        day: Any day of the week.

    Returns:
        The viewer, the week's Monday, today, the people an Owner can filter by, the entries that touch the week,
        oldest first, and the changes to its time, newest first.
    """
    monday = day - timedelta(days=day.weekday())
    start = datetime.combine(monday, time(), ENTRY_ZONE)
    stop = start + timedelta(days=7)
    people = auth.list_members(session, user) if user.role is Role.OWNER else []
    return {
        "me": dashboard.viewer(user),
        "week": monday.isoformat(),
        "today": dashboard.local_today().isoformat(),
        "city": ENTRY_CITY,
        "people": [{"id": person.id, "name": dashboard.label(person)} for person in people],
        "entries": [_entry(e, start, stop) for e in reversed(time_entries.list_entries(session, user, start, stop))],
        "changes": [_change(c) for c in time_entries.list_changes(session, user, start, stop)],
    }
