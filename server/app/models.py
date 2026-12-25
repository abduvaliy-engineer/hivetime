"""ORM models for organizations, users, login tokens, projects, tasks, time entries and screenshots."""

import enum
import uuid
from datetime import UTC, datetime, timedelta

from sqlalchemy import DateTime, Dialect, ForeignKey, TypeDecorator, UniqueConstraint, func
from sqlalchemy.orm import Mapped, mapped_column, relationship

from app.db import Base


class UtcDateTime(TypeDecorator[datetime]):
    """A moment in time, stored as naive UTC because SQLite keeps no timezone."""

    impl = DateTime
    cache_ok = True

    def process_bind_param(self, value: datetime | None, dialect: Dialect) -> datetime | None:
        """Turn an aware datetime into naive UTC for storage.

        Args:
            value: The aware datetime to store, if any.
            dialect: Database dialect in use.

        Returns:
            The same moment as naive UTC.
        """
        return value and value.astimezone(UTC).replace(tzinfo=None)

    def process_result_value(self, value: datetime | None, dialect: Dialect) -> datetime | None:
        """Mark a stored datetime as UTC again.

        Args:
            value: The naive UTC datetime read from the database, if any.
            dialect: Database dialect in use.

        Returns:
            The same moment as an aware UTC datetime.
        """
        return value and value.replace(tzinfo=UTC)


class Role(enum.StrEnum):
    """What a user may do inside their organization."""

    OWNER = "owner"
    MEMBER = "member"


class Organization(Base):
    """The team that owns projects and members."""

    __tablename__ = "organizations"

    id: Mapped[int] = mapped_column(primary_key=True)
    name: Mapped[str]


class User(Base):
    """A person who logs in with email and password and belongs to one organization."""

    __tablename__ = "users"

    id: Mapped[int] = mapped_column(primary_key=True)
    email: Mapped[str] = mapped_column(unique=True)
    password_hash: Mapped[str]
    role: Mapped[Role]
    organization_id: Mapped[int] = mapped_column(ForeignKey("organizations.id"))
    organization: Mapped[Organization] = relationship()
    # Set instead of deleting the row, so the person's past hours stay in reports (Q30).
    removed_at: Mapped[datetime | None] = mapped_column(UtcDateTime)

    @property
    def removed(self) -> bool:
        """Whether the person was removed from the organization.

        Returns:
            True once removed_at is set.
        """
        return self.removed_at is not None


class Token(Base):
    """A login token, stored only as a hash so a leaked database cannot log in."""

    __tablename__ = "tokens"

    token_hash: Mapped[str] = mapped_column(primary_key=True)
    user_id: Mapped[int] = mapped_column(ForeignKey("users.id"))
    user: Mapped[User] = relationship()
    created_at: Mapped[datetime] = mapped_column(server_default=func.now())


class Project(Base):
    """A body of work inside an organization. Has tasks."""

    __tablename__ = "projects"

    id: Mapped[int] = mapped_column(primary_key=True)
    organization_id: Mapped[int] = mapped_column(ForeignKey("organizations.id"))
    name: Mapped[str]
    # Archived instead of deleted so time entries keep their project and task.
    archived: Mapped[bool] = mapped_column(default=False)
    tasks: Mapped[list["Task"]] = relationship(order_by="Task.id", back_populates="project")


class Task(Base):
    """A unit of work inside a project. Time is always tracked on a task."""

    __tablename__ = "tasks"

    id: Mapped[int] = mapped_column(primary_key=True)
    project_id: Mapped[int] = mapped_column(ForeignKey("projects.id"))
    project: Mapped[Project] = relationship(back_populates="tasks")
    name: Mapped[str]
    archived: Mapped[bool] = mapped_column(default=False)
    description: Mapped[str | None]
    created_at: Mapped[datetime] = mapped_column(UtcDateTime, default=lambda: datetime.now(UTC))
    updated_at: Mapped[datetime] = mapped_column(
        UtcDateTime, default=lambda: datetime.now(UTC), onupdate=lambda: datetime.now(UTC)
    )


class TimeEntry(Base):
    """One continuous stretch of tracked time on a task, from start to stop."""

    __tablename__ = "time_entries"
    # The desktop app makes up client_id, so a repeated sync upload hits this constraint instead of duplicating the entry.
    __table_args__ = (UniqueConstraint("user_id", "client_id"),)

    id: Mapped[int] = mapped_column(primary_key=True)
    client_id: Mapped[uuid.UUID]
    user_id: Mapped[int] = mapped_column(ForeignKey("users.id"))
    user: Mapped[User] = relationship()
    task_id: Mapped[int] = mapped_column(ForeignKey("tasks.id"))
    task: Mapped[Task] = relationship()
    started_at: Mapped[datetime] = mapped_column(UtcDateTime)
    stopped_at: Mapped[datetime] = mapped_column(UtcDateTime)
    # Set instead of deleting the row, so a re-sent upload of the same client_id cannot bring the entry back.
    deleted_at: Mapped[datetime | None] = mapped_column(UtcDateTime)
    # False when the app had no idle source, so "no blocks" means unknown rather than 0%.
    activity_known: Mapped[bool] = mapped_column(default=False)
    activity: Mapped[list["ActivityBlock"]] = relationship(order_by="ActivityBlock.block_start")

    @property
    def activity_percent(self) -> int | None:
        """Share of the entry's seconds that had keyboard or mouse input.

        Returns:
            0 to 100, or None when the app could not measure activity.
        """
        if not self.activity_known:
            return None
        tracked = (self.stopped_at - self.started_at).total_seconds()
        return round(100 * active_seconds(self, self.started_at - BLOCK, self.stopped_at) / tracked)


BLOCK = timedelta(minutes=10)


def active_seconds(entry: TimeEntry, start: datetime, stop: datetime) -> float:
    """Add up an entry's active seconds in the blocks that start inside a window.

    Args:
        entry: The time entry.
        start: First moment of the window.
        stop: Moment the window ends.

    Returns:
        The active seconds. A block counts at most the seconds the entry tracked in it,
        so an entry shortened after upload never reports more input than time.
    """
    total = 0.0
    for block in entry.activity:
        if start <= block.block_start < stop:
            tracked = min(block.block_start + BLOCK, entry.stopped_at) - max(block.block_start, entry.started_at)
            total += min(block.active_seconds, max(tracked.total_seconds(), 0))
    return total


class ActivityBlock(Base):
    """Seconds with keyboard or mouse input in one 10-minute block of a time entry (Q41, Q42)."""

    __tablename__ = "activity_blocks"
    __table_args__ = (UniqueConstraint("entry_id", "block_start"),)

    id: Mapped[int] = mapped_column(primary_key=True)
    entry_id: Mapped[int] = mapped_column(ForeignKey("time_entries.id"))
    block_start: Mapped[datetime] = mapped_column(UtcDateTime)
    active_seconds: Mapped[int]


class ChangeAction(enum.StrEnum):
    """What a change did to a time entry."""

    EDIT = "edit"
    DELETE = "delete"


class TimeEntryChange(Base):
    """One edit or delete of a time entry, with who did it and why (Q24, Q28)."""

    __tablename__ = "time_entry_changes"

    id: Mapped[int] = mapped_column(primary_key=True)
    entry_id: Mapped[int] = mapped_column(ForeignKey("time_entries.id"), index=True)
    entry: Mapped[TimeEntry] = relationship()
    changed_by: Mapped[int] = mapped_column(ForeignKey("users.id"))
    changer: Mapped[User] = relationship()
    action: Mapped[ChangeAction]
    old_started_at: Mapped[datetime] = mapped_column(UtcDateTime)
    old_stopped_at: Mapped[datetime] = mapped_column(UtcDateTime)
    new_started_at: Mapped[datetime | None] = mapped_column(UtcDateTime)
    new_stopped_at: Mapped[datetime | None] = mapped_column(UtcDateTime)
    reason: Mapped[str]
    changed_at: Mapped[datetime] = mapped_column(UtcDateTime)


class Screenshot(Base):
    """One image of the screen per 10-minute block of a time entry (Q102). The file lives on disk."""

    __tablename__ = "screenshots"
    # The desktop app makes up client_id, so a repeated sync upload hits this constraint instead of duplicating it.
    __table_args__ = (UniqueConstraint("user_id", "client_id"),)

    id: Mapped[int] = mapped_column(primary_key=True)
    client_id: Mapped[uuid.UUID]
    user_id: Mapped[int] = mapped_column(ForeignKey("users.id"))
    entry_id: Mapped[int] = mapped_column(ForeignKey("time_entries.id"), index=True)
    entry: Mapped[TimeEntry] = relationship()
    taken_at: Mapped[datetime] = mapped_column(UtcDateTime, index=True)
    # Random, because SQLite reuses a deleted row's id. None for older screenshots, whose file is named by id.
    file_name: Mapped[str | None]
