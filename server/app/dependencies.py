"""Request dependencies that identify the user behind a login token."""

from typing import Annotated

from fastapi import Cookie, Depends, HTTPException
from fastapi.security import HTTPAuthorizationCredentials, HTTPBearer
from sqlalchemy.orm import Session

from app.db import get_session
from app.models import Role, User
from app.services.auth import user_for_token

# auto_error is off so a missing and an unknown token get the same 401.
_bearer = HTTPBearer(auto_error=False)


def current_user(
    credentials: HTTPAuthorizationCredentials | None = Depends(_bearer),
    session: Session = Depends(get_session),
) -> User:
    """Identify the user from the Authorization header.

    Args:
        credentials: Bearer token from the request, if any.
        session: Database session.

    Returns:
        The user the token belongs to.

    Raises:
        HTTPException: 401 if the token is missing or unknown.
    """
    user = user_for_token(session, credentials.credentials) if credentials else None
    if user is None:
        raise HTTPException(401, "Not authenticated", headers={"WWW-Authenticate": "Bearer"})
    return user


def require_owner(user: User = Depends(current_user)) -> User:
    """Let only an Owner through.

    Args:
        user: The logged-in user.

    Returns:
        The user, known to be an Owner.

    Raises:
        HTTPException: 403 if the user is a Member.
    """
    if user.role is not Role.OWNER:
        raise HTTPException(403, "Only an Owner can do this")
    return user


def dashboard_user(token: Annotated[str | None, Cookie()] = None, session: Session = Depends(get_session)) -> User:
    """Identify the user of a dashboard page from the login cookie.

    Args:
        token: Login token from the cookie, if any.
        session: Database session.

    Returns:
        The user the token belongs to.

    Raises:
        HTTPException: 303 to the login page if the cookie is missing or its token unknown.
    """
    user = user_for_token(session, token) if token else None
    if user is None:
        raise HTTPException(303, headers={"Location": "/login"})
    return user


def dashboard_owner(user: User = Depends(dashboard_user)) -> User:
    """Let only an Owner through on a dashboard route.

    Args:
        user: The logged-in user, from the cookie.

    Returns:
        The user, known to be an Owner.

    Raises:
        HTTPException: 403 if the user is a Member.
    """
    return require_owner(user)
