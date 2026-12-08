"""Registration, login and organization members."""

from typing import Annotated, Any

from fastapi import APIRouter, Depends, HTTPException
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


class Registration(NewUser):
    """A new organization and its Owner."""

    organization_name: Annotated[str, StringConstraints(strip_whitespace=True, min_length=1, max_length=100)]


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


class TokenOut(BaseModel):
    """A login token to send as `Authorization: Bearer <token>`."""

    token: str


EMAIL_TAKEN: dict[int | str, dict[str, Any]] = {409: {"description": "The email already belongs to a user."}}


# The form feed ends the OpenAPI description so Args, Returns and Raises stay out of the API docs.
@router.post("/auth/register", status_code=201, response_model=UserOut, responses=EMAIL_TAKEN, tags=["auth"])
def register(body: Registration, session: Session = Depends(get_session)) -> User:
    """Create an organization. The user who registers becomes its Owner.

    \f
    Args:
        body: Email, password and organization name.
        session: Database session.

    Returns:
        The new Owner.

    Raises:
        HTTPException: 409 if the email already belongs to a user.
    """
    try:
        return auth.register(session, body.email, body.password, body.organization_name)
    except auth.EmailTaken:
        raise HTTPException(409, "Email already registered") from None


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
