"""ORM models for organizations, users, login tokens, projects, tasks and time entries."""

import enum
import uuid
from datetime import UTC, datetime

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
