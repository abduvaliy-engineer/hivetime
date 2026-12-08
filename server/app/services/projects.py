"""Projects and tasks of an organization."""

from collections.abc import Sequence
from datetime import UTC, datetime
from typing import Any

from sqlalchemy import select
from sqlalchemy.orm import Session, selectinload

from app.models import Project, Task


class ProjectNotFound(Exception):
    """The organization has no project with that id."""


class TaskNotFound(Exception):
    """The organization has no task with that id."""


def _project(session: Session, organization_id: int, project_id: int) -> Project:
    """Find a project inside an organization.

    Args:
        session: Database session.
        organization_id: Organization the project must belong to.
        project_id: Id of the project.

    Returns:
        The project.

    Raises:
        ProjectNotFound: If the id is unknown or belongs to another organization.
    """
    project = session.get(Project, project_id)
    if project is None or project.organization_id != organization_id:
        raise ProjectNotFound(project_id)
    return project


def find_task(session: Session, organization_id: int, task_id: int) -> Task:
    """Find a task inside an organization.

    Args:
        session: Database session.
        organization_id: Organization the task's project must belong to.
        task_id: Id of the task.

    Returns:
        The task.

    Raises:
        TaskNotFound: If the id is unknown or belongs to another organization.
    """
    task = session.scalar(
        select(Task).join(Project).where(Task.id == task_id, Project.organization_id == organization_id)
    )
    if task is None:
        raise TaskNotFound(task_id)
    return task


def _edit(session: Session, row: Any, changes: dict[str, Any]) -> None:
    """Apply changes to a project or task and store them.

    Args:
        session: Database session.
        row: The project or task to change.
        changes: New values by column name, already validated.
    """
    for column, value in changes.items():
        setattr(row, column, value)
    session.commit()


def list_projects(session: Session, organization_id: int) -> Sequence[Project]:
    """List every project of an organization with its tasks, archived ones included.

    Args:
        session: Database session.
        organization_id: Organization whose projects to list.

    Returns:
        The projects, oldest first.
    """
    return session.scalars(
        select(Project)
        .where(Project.organization_id == organization_id)
        .order_by(Project.id)
        .options(selectinload(Project.tasks))
    ).all()


def create_project(session: Session, organization_id: int, name: str) -> Project:
    """Create a project in an organization.

    Args:
        session: Database session.
        organization_id: Organization that owns the project.
        name: Name of the project.

    Returns:
        The new project.
    """
    project = Project(organization_id=organization_id, name=name)
    session.add(project)
    session.commit()
    return project


def edit_project(session: Session, organization_id: int, project_id: int, changes: dict[str, Any]) -> Project:
    """Rename, archive or bring back a project.

    Args:
        session: Database session.
        organization_id: Organization the project must belong to.
        project_id: Id of the project.
        changes: New values for `name` and `archived`, either may be left out.

    Returns:
        The changed project.

    Raises:
        ProjectNotFound: If the id is unknown or belongs to another organization.
    """
    project = _project(session, organization_id, project_id)
    _edit(session, project, changes)
    return project


def create_task(
    session: Session,
    organization_id: int,
    project_id: int,
    name: str,
    description: str | None = None,
    open_only: bool = False,
) -> Task:
    """Add a task to a project.

    Args:
        session: Database session.
        organization_id: Organization the project must belong to.
        project_id: Id of the project.
        name: Name of the task.
        description: Optional longer text.
        open_only: Refuse an archived project, as for a Member.

    Returns:
        The new task.

    Raises:
        ProjectNotFound: If the id is unknown, belongs to another organization, or is archived while open_only.
    """
    project = _project(session, organization_id, project_id)
    if open_only and project.archived:
        raise ProjectNotFound(project_id)
    now = datetime.now(UTC)
    task = Task(project_id=project.id, name=name, description=description or None, created_at=now, updated_at=now)
    session.add(task)
    session.commit()
    return task


def edit_task(session: Session, organization_id: int, task_id: int, changes: dict[str, Any]) -> Task:
    """Rename, archive or bring back a task.

    Args:
        session: Database session.
        organization_id: Organization the task's project must belong to.
        task_id: Id of the task.
        changes: New values for `name` and `archived`, either may be left out.

    Returns:
        The changed task.

    Raises:
        TaskNotFound: If the id is unknown or belongs to another organization.
    """
    task = find_task(session, organization_id, task_id)
    _edit(session, task, changes)
    return task
