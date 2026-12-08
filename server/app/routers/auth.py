"""Login and organization members. There is no sign-up: the first Owner comes from `python -m app.cli create-owner` (Q29)."""

from collections.abc import Sequence
from typing import Annotated, Any

from fastapi import APIRouter, Depends, HTTPException, Path
from pydantic import BaseModel, ConfigDict, Field, StringConstraints
from sqlalchemy.orm import Session

from app.db import get_session
from app.dependencies import current_user, require_owner
from app.models import Role, User
from app.services import auth

router = APIRouter(prefix="/api")

# shortcut: shape check only (nobody verifies the address), switch to pydantic EmailStr when the server sends email.
Email = Annotated[
    str,
    StringConstraints(strip_whitespace=True, to_lower=True, max_length=254, pattern=r"^[^@\s]+@[^@\s]+\.[^@\s]+$"),
]


class Login(BaseModel):
    """Email and password of an existing user."""

    email: Email
    password: str = Field(max_length=128)


class NewUser(Login):
    """Email and first password of a user to create."""

    password: str = Field(min_length=8, max_length=128)


class OrganizationOut(BaseModel):
    """An organization as the API shows it."""

    model_config = ConfigDict(from_attributes=True)

    id: int
    name: str


class UserOut(BaseModel):
    """A user as the API shows them, never with the password."""

    model_config = ConfigDict(from_attributes=True)

    id: int
    email: str
    role: Role
    organization: OrganizationOut
    removed: bool


class TokenOut(BaseModel):
    """A login token to send as `Authorization: Bearer <token>`."""

    token: str


EMAIL_TAKEN: dict[int | str, dict[str, Any]] = {409: {"description": "The email already belongs to a user."}}


# The form feed ends the OpenAPI description so Args, Returns and Raises stay out of the API docs.
@router.post(
    "/auth/login",
    response_model=TokenOut,
    responses={401: {"description": "Wrong email or password."}},
    tags=["auth"],
)
def login(body: Login, session: Session = Depends(get_session)) -> dict[str, str]:
    """Exchange an email and password for a token. Each login issues its own token.

    \f
    Args:
        body: Email and password.
        session: Database session.

    Returns:
        The token, shown only this once.

    Raises:
        HTTPException: 401 if the email is unknown or the password is wrong.
    """
    try:
        return {"token": auth.login(session, body.email, body.password)}
    except auth.InvalidCredentials:
        raise HTTPException(401, "Invalid email or password") from None


@router.get("/auth/me", response_model=UserOut, tags=["auth"])
def me(user: User = Depends(current_user)) -> User:
    """Show the logged-in user, their role and their organization.

    \f
    Args:
        user: The logged-in user.

    Returns:
        The same user.
    """
    return user


@router.post("/members", status_code=201, response_model=UserOut, responses=EMAIL_TAKEN, tags=["members"])
def add_member(body: NewUser, owner: User = Depends(require_owner), session: Session = Depends(get_session)) -> User:
    """Add a Member to the organization of the logged-in Owner.

    \f
    Args:
        body: Email and first password of the Member.
        owner: The logged-in Owner.
        session: Database session.

    Returns:
        The new Member.

    Raises:
        HTTPException: 409 if the email already belongs to a user.
    """
    try:
        return auth.add_member(session, owner, body.email, body.password)
    except auth.EmailTaken:
        raise HTTPException(409, "Email already registered") from None


@router.get("/members", response_model=list[UserOut], tags=["members"])
def list_members(owner: User = Depends(require_owner), session: Session = Depends(get_session)) -> Sequence[User]:
    """List everyone in the organization, removed people included and marked.

    \f
    Args:
        owner: The logged-in Owner.
        session: Database session.

    Returns:
        The users, oldest account first.
    """
    return auth.list_members(session, owner)


@router.delete(
    "/members/{user_id}",
    status_code=204,
    responses={404: {"description": "No such person in your organization."}, 409: {"description": "You cannot remove yourself."}},
    tags=["members"],
)
def remove_member(
    user_id: int = Path(), owner: User = Depends(require_owner), session: Session = Depends(get_session)
) -> None:
    """Remove a person: their logins stop working at once, their tracked hours stay in reports.

    \f
    Args:
        user_id: Id of the person.
        owner: The logged-in Owner.
        session: Database session.

    Raises:
        HTTPException: 404 if the organization has no such person, 409 if it is the Owner themselves.
    """
    try:
        auth.remove_member(session, owner, user_id)
    except auth.UserNotFound:
        raise HTTPException(404, "Member not found") from None
    except auth.CannotRemoveYourself:
        raise HTTPException(409, "You cannot remove yourself") from None
