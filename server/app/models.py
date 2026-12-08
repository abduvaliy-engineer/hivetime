"""ORM models for organizations, users, login tokens, projects and tasks."""

import enum
from datetime import datetime

from sqlalchemy import ForeignKey, func
from sqlalchemy.orm import Mapped, mapped_column, relationship

from app.db import Base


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
    tasks: Mapped[list["Task"]] = relationship(order_by="Task.id")


class Task(Base):
    """A unit of work inside a project. Time is always tracked on a task."""

    __tablename__ = "tasks"

    id: Mapped[int] = mapped_column(primary_key=True)
    project_id: Mapped[int] = mapped_column(ForeignKey("projects.id"))
    name: Mapped[str]
    archived: Mapped[bool] = mapped_column(default=False)
