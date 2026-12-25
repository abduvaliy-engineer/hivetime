"""Projects page data and writes for the web app, behind the login cookie (Q174). The rules are the API's own."""

from typing import Any

from fastapi import APIRouter, Depends
from pydantic import BaseModel
from sqlalchemy.orm import Session

from app.db import get_session
from app.dependencies import dashboard_owner, dashboard_user
from app.models import Project, Task, User
from app.routers import projects as project_api
from app.services import dashboard, projects

# Under /dashboard/data like the Dashboard's own route (Q147), and out of the contract with the desktop app.
router = APIRouter(prefix="/dashboard/data", include_in_schema=False)


class ProjectsPage(BaseModel):
    """What the Projects page shows: the viewer and the organization's projects."""

    me: dict[str, Any]
    projects: list[project_api.ProjectOut]


@router.get("/projects", response_model=ProjectsPage)
def projects_page(user: User = Depends(dashboard_user), session: Session = Depends(get_session)) -> dict[str, Any]:
    """Give the Projects page the viewer and every project of their organization, archived ones included.

    Args:
        user: The logged-in Owner or Member, from the cookie.
        session: Database session.

    Returns:
        The page's data as JSON.
    """
    return {"me": dashboard.viewer(user), "projects": projects.list_projects(session, user.organization_id)}


@router.post("/projects", status_code=201, response_model=project_api.ProjectOut)
def create_project(
    body: project_api.NewName, owner: User = Depends(dashboard_owner), session: Session = Depends(get_session)
) -> Project:
    """Create a project. Owner only.

    Args:
        body: Name of the project.
        owner: The logged-in Owner, from the cookie.
        session: Database session.

    Returns:
        The new project.
    """
    return project_api.create_project(body, owner, session)


@router.patch("/projects/{project_id}", response_model=project_api.ProjectOut)
def edit_project(
    project_id: int,
    body: project_api.Changes,
    owner: User = Depends(dashboard_owner),
    session: Session = Depends(get_session),
) -> Project:
    """Rename a project, archive it or bring it back. Owner only.

    Args:
        project_id: Id of the project.
        body: The changes.
        owner: The logged-in Owner, from the cookie.
        session: Database session.

    Returns:
        The changed project.

    Raises:
        HTTPException: 404 if the Owner's organization has no such project.
    """
    return project_api.edit_project(project_id, body, owner, session)


@router.post("/projects/{project_id}/tasks", status_code=201, response_model=project_api.TaskOut)
def create_task(
    project_id: int,
    body: project_api.NewTask,
    user: User = Depends(dashboard_user),
    session: Session = Depends(get_session),
) -> Task:
    """Add a task to a project. A Member may add tasks only to projects that are not archived (Q55).

    Args:
        project_id: Id of the project.
        body: Name and optional description of the task.
        user: The logged-in Owner or Member, from the cookie.
        session: Database session.

    Returns:
        The new task.

    Raises:
        HTTPException: 404 if the user's organization has no such project the user may add to.
    """
    return project_api.create_task(project_id, body, user, session)


@router.patch("/tasks/{task_id}", response_model=project_api.TaskOut)
def edit_task(
    task_id: int,
    body: project_api.Changes,
    user: User = Depends(dashboard_user),
    session: Session = Depends(get_session),
) -> Task:
    """Rename a task, complete it or reopen it. A Member may only complete it (Q57).

    Args:
        task_id: Id of the task.
        body: The changes.
        user: The logged-in Owner or Member, from the cookie.
        session: Database session.

    Returns:
        The changed task.

    Raises:
        HTTPException: 403 if a Member asks for more than completing, 404 if the organization has no such task.
    """
    return project_api.edit_task(task_id, body, user, session)
