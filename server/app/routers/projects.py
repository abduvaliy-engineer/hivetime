"""Projects and tasks: an Owner manages them, every user of the organization reads them."""

from collections.abc import Sequence
from datetime import datetime
from typing import Annotated, Any

from fastapi import APIRouter, Depends, HTTPException
from pydantic import BaseModel, ConfigDict, StringConstraints
from sqlalchemy.orm import Session

from app.db import get_session
from app.dependencies import current_user, require_owner
from app.models import Project, Role, Task, User
from app.services import projects

router = APIRouter(prefix="/api", tags=["projects"])

Name = Annotated[str, StringConstraints(strip_whitespace=True, min_length=1, max_length=100)]


class NewName(BaseModel):
    """Name of a project or task to create."""

    name: Name


class NewTask(NewName):
    """Name and optional description of a task to create."""

    description: Annotated[str, StringConstraints(strip_whitespace=True, max_length=1000)] | None = None


class Changes(BaseModel):
    """What to change on a project or task. A field left out or null stays as it is."""

    name: Name | None = None
    archived: bool | None = None


class TaskOut(BaseModel):
    """A task as the API shows it."""

    model_config = ConfigDict(from_attributes=True)

    id: int
    project_id: int
    name: str
    archived: bool
    description: str | None
    created_at: datetime
    updated_at: datetime


class ProjectOut(BaseModel):
    """A project as the API shows it, with its tasks."""

    model_config = ConfigDict(from_attributes=True)

    id: int
    name: str
    archived: bool
    tasks: list[TaskOut]


NO_PROJECT: dict[int | str, dict[str, Any]] = {404: {"description": "The organization has no such project."}}
NO_TASK: dict[int | str, dict[str, Any]] = {404: {"description": "The organization has no such task."}}


# The form feed ends the OpenAPI description so Args, Returns and Raises stay out of the API docs.
@router.get("/projects", response_model=list[ProjectOut])
def list_projects(user: User = Depends(current_user), session: Session = Depends(get_session)) -> Sequence[Project]:
    """List the projects of your organization with their tasks, archived ones included.

    \f
    Args:
        user: The logged-in Owner or Member.
        session: Database session.

    Returns:
        The projects, oldest first.
    """
    return projects.list_projects(session, user.organization_id)


@router.post("/projects", status_code=201, response_model=ProjectOut)
def create_project(
    body: NewName, owner: User = Depends(require_owner), session: Session = Depends(get_session)
) -> Project:
    """Create a project. Owner only.

    \f
    Args:
        body: Name of the project.
        owner: The logged-in Owner.
        session: Database session.

    Returns:
        The new project.
    """
    return projects.create_project(session, owner.organization_id, body.name)


@router.patch("/projects/{project_id}", response_model=ProjectOut, responses=NO_PROJECT)
def edit_project(
    project_id: int, body: Changes, owner: User = Depends(require_owner), session: Session = Depends(get_session)
) -> Project:
    """Rename a project, archive it or bring it back. Owner only.

    \f
    Args:
        project_id: Id of the project.
        body: The changes.
        owner: The logged-in Owner.
        session: Database session.

    Returns:
        The changed project.

    Raises:
        HTTPException: 404 if the Owner's organization has no such project.
    """
    try:
        return projects.edit_project(session, owner.organization_id, project_id, body.model_dump(exclude_none=True))
    except projects.ProjectNotFound:
        raise HTTPException(404, "Project not found") from None


@router.post("/projects/{project_id}/tasks", status_code=201, response_model=TaskOut, responses=NO_PROJECT)
def create_task(
    project_id: int, body: NewTask, user: User = Depends(current_user), session: Session = Depends(get_session)
) -> Task:
    """Add a task to a project. A Member may add tasks only to projects that are not archived (Q55).

    \f
    Args:
        project_id: Id of the project.
        body: Name and optional description of the task.
        user: The logged-in Owner or Member.
        session: Database session.

    Returns:
        The new task.

    Raises:
        HTTPException: 404 if the user's organization has no such project the user may add to.
    """
    try:
        open_only = user.role is not Role.OWNER
        return projects.create_task(session, user.organization_id, project_id, body.name, body.description, open_only)
    except projects.ProjectNotFound:
        raise HTTPException(404, "Project not found") from None


@router.patch("/tasks/{task_id}", response_model=TaskOut, responses=NO_TASK)
def edit_task(
    task_id: int, body: Changes, user: User = Depends(current_user), session: Session = Depends(get_session)
) -> Task:
    """Rename a task, archive it or bring it back. A Member may only complete it: `{"archived": true}` (Q57).

    \f
    Args:
        task_id: Id of the task.
        body: The changes.
        user: The logged-in Owner or Member.
        session: Database session.

    Returns:
        The changed task.

    Raises:
        HTTPException: 403 if a Member asks for more than completing, 404 if the organization has no such task.
    """
    changes = body.model_dump(exclude_none=True)
    if user.role is not Role.OWNER and changes != {"archived": True}:
        raise HTTPException(403, "Only an Owner can do this")
    try:
        return projects.edit_task(session, user.organization_id, task_id, changes)
    except projects.TaskNotFound:
        raise HTTPException(404, "Task not found") from None
