"""Members page data and writes for the web app, behind an Owner's login cookie (Q179). The rules are the API's own."""

from typing import Any

from fastapi import APIRouter, Depends
from pydantic import BaseModel
from sqlalchemy.orm import Session

from app.db import get_session
from app.dependencies import dashboard_owner
from app.models import User
from app.routers import auth as auth_api
from app.services import auth, dashboard

# Under /dashboard/data like the Dashboard's own route (Q147), and out of the contract with the desktop app.
router = APIRouter(prefix="/dashboard/data/members", include_in_schema=False)


class MembersPage(BaseModel):
    """What the Members page shows: the viewer and the organization's people."""

    me: dict[str, Any]
    members: list[auth_api.UserOut]


@router.get("", response_model=MembersPage)
def members_page(owner: User = Depends(dashboard_owner), session: Session = Depends(get_session)) -> dict[str, Any]:
    """Give the Members page the viewer and everyone in their organization, removed people included. Owner only.

    Args:
        owner: The logged-in Owner, from the cookie.
        session: Database session.

    Returns:
        The page's data as JSON.
    """
    return {"me": dashboard.viewer(owner), "members": auth.list_members(session, owner)}


@router.post("", status_code=201, response_model=auth_api.UserOut)
def add_member(
    body: auth_api.NewUser, owner: User = Depends(dashboard_owner), session: Session = Depends(get_session)
) -> User:
    """Add a Member. Owner only.

    Args:
        body: Email and first password of the Member.
        owner: The logged-in Owner, from the cookie.
        session: Database session.

    Returns:
        The new Member, without the password.

    Raises:
        HTTPException: 409 if the email already belongs to a user, removed people included.
    """
    return auth_api.add_member(body, owner, session)


@router.delete("/{user_id}", status_code=204)
def remove_member(
    user_id: int, owner: User = Depends(dashboard_owner), session: Session = Depends(get_session)
) -> None:
    """Remove a person: their logins end at once, their hours stay (Q30). Owner only.

    Args:
        user_id: Id of the person.
        owner: The logged-in Owner, from the cookie.
        session: Database session.

    Raises:
        HTTPException: 404 if the organization has no such person, 409 if it is the Owner themselves.
    """
    auth_api.remove_member(user_id, owner, session)
