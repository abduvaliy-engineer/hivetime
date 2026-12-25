"""Accounts: registration, login tokens and organization members."""

import hashlib
import secrets
from collections.abc import Sequence
from datetime import UTC, datetime

from argon2 import PasswordHasher
from argon2.exceptions import VerifyMismatchError
from sqlalchemy import delete, select
from sqlalchemy.exc import IntegrityError
from sqlalchemy.orm import Session

from app.models import Organization, Role, Token, User

# PasswordHasher hashes with argon2id by default.
_hasher = PasswordHasher()
# Verified when the email is unknown, so login takes as long as it does for a wrong password.
_UNKNOWN_USER_HASH = _hasher.hash(secrets.token_urlsafe())


class EmailTaken(Exception):
    """The email already belongs to a user."""


class InvalidCredentials(Exception):
    """The email and password do not match a user."""


class UserNotFound(Exception):
    """No user matches the given id or email."""


class NotRemoved(Exception):
    """The person to restore was never removed."""


class CannotRemoveYourself(Exception):
    """An Owner tried to remove their own account, which would lock the organization out."""


def _hash_token(token: str) -> str:
    """Hash a login token for storage and lookup.

    Args:
        token: The token as the client holds it.

    Returns:
        The hex SHA-256 digest, enough for a 256-bit random token.
    """
    return hashlib.sha256(token.encode()).hexdigest()


def _add_user(session: Session, email: str, password: str, role: Role, organization: Organization) -> User:
    """Store a new user with a hashed password.

    Args:
        session: Database session.
        email: Login email, already normalized.
        password: Plain password, hashed here and never stored.
        role: Role inside the organization.
        organization: Organization the user joins.

    Returns:
        The stored user.

    Raises:
        EmailTaken: If the email already belongs to a user.
    """
    user = User(email=email, password_hash=_hasher.hash(password), role=role, organization=organization)
    session.add(user)
    try:
        session.commit()
    except IntegrityError:
        session.rollback()
        raise EmailTaken(email) from None
    return user


def register(session: Session, email: str, password: str, organization_name: str) -> User:
    """Create an organization and its Owner.

    Args:
        session: Database session.
        email: Login email of the Owner, already normalized.
        password: Plain password of the Owner.
        organization_name: Name of the new organization.

    Returns:
        The Owner of the new organization.

    Raises:
        EmailTaken: If the email already belongs to a user.
    """
    return _add_user(session, email, password, Role.OWNER, Organization(name=organization_name))


def add_member(session: Session, owner: User, email: str, password: str) -> User:
    """Add a Member to the organization of an Owner.

    Args:
        session: Database session.
        owner: The Owner adding the Member.
        email: Login email of the Member, already normalized.
        password: Plain first password of the Member.

    Returns:
        The new Member.

    Raises:
        EmailTaken: If the email already belongs to a user.
    """
    return _add_user(session, email, password, Role.MEMBER, owner.organization)


def login(session: Session, email: str, password: str) -> str:
    """Check an email and password and issue a login token.

    Args:
        session: Database session.
        email: Login email, already normalized.
        password: Plain password to check.

    Returns:
        A new token. Only its hash is stored, so it cannot be shown again.

    Raises:
        InvalidCredentials: If the email is unknown or the password is wrong.
    """
    user = session.scalar(select(User).where(User.email == email))
    try:
        _hasher.verify(user.password_hash if user else _UNKNOWN_USER_HASH, password)
    except VerifyMismatchError:
        user = None
    if user is None or user.removed_at is not None:
        raise InvalidCredentials
    token = secrets.token_urlsafe(32)
    # shortcut: tokens never expire and cannot be revoked, add expiry (created_at is stored) and logout before the server leaves the tailnet.
    session.add(Token(token_hash=_hash_token(token), user=user))
    session.commit()
    return token


def logout(session: Session, token: str) -> None:
    """Revoke one login token. Other logins of the same user stay valid.

    Args:
        session: Database session.
        token: The token as the client sent it.
    """
    session.execute(delete(Token).where(Token.token_hash == _hash_token(token)))
    session.commit()


def user_for_token(session: Session, token: str) -> User | None:
    """Find the user a login token belongs to.

    Args:
        session: Database session.
        token: The token as the client sent it.

    Returns:
        The user, or None if the token is unknown.
    """
    return session.scalar(
        select(User).join(Token).where(Token.token_hash == _hash_token(token), User.removed_at.is_(None))
    )


def list_members(session: Session, owner: User) -> Sequence[User]:
    """List everyone in an Owner's organization, removed people included.

    Args:
        session: Database session.
        owner: The logged-in Owner.

    Returns:
        The users, oldest account first.
    """
    return session.scalars(select(User).where(User.organization_id == owner.organization_id).order_by(User.id)).all()


def remove_member(session: Session, owner: User, user_id: int) -> None:
    """Remove a person from an Owner's organization: their logins end at once, their hours stay (Q30).

    Args:
        session: Database session.
        owner: The logged-in Owner.
        user_id: Id of the person to remove.

    Raises:
        UserNotFound: If the organization has no user with that id.
        CannotRemoveYourself: If the Owner names their own account.
    """
    user = session.scalar(select(User).where(User.id == user_id, User.organization_id == owner.organization_id))
    if user is None:
        raise UserNotFound(user_id)
    if user.id == owner.id:
        raise CannotRemoveYourself
    user.removed_at = datetime.now(UTC)
    session.execute(delete(Token).where(Token.user_id == user.id))
    session.commit()


def _user_by_email(session: Session, email: str) -> User:
    """Find a user of any organization, removed people included.

    Args:
        session: Database session.
        email: Login email, already normalized.

    Returns:
        The user.

    Raises:
        UserNotFound: If no user has that email.
    """
    user = session.scalar(select(User).where(User.email == email))
    if user is None:
        raise UserNotFound(email)
    return user


def set_password(session: Session, email: str, password: str) -> User:
    """Replace a person's password and end all their logins (Q175).

    Args:
        session: Database session.
        email: Login email, already normalized.
        password: New plain password, hashed here and never stored.

    Returns:
        The user, who may be removed and then still cannot log in.

    Raises:
        UserNotFound: If no user has that email.
    """
    user = _user_by_email(session, email)
    user.password_hash = _hasher.hash(password)
    # A reset often follows a leak, so whoever holds an old token must log in again.
    session.execute(delete(Token).where(Token.user_id == user.id))
    session.commit()
    return user


def restore_member(session: Session, email: str) -> User:
    """Undo a removal: the person can log in again with their password, and their hours were never gone (Q175).

    Args:
        session: Database session.
        email: Login email, already normalized.

    Returns:
        The restored user.

    Raises:
        UserNotFound: If no user has that email.
        NotRemoved: If the person was not removed.
    """
    user = _user_by_email(session, email)
    if user.removed_at is None:
        raise NotRemoved(email)
    user.removed_at = None
    # Removal deletes tokens, but a login racing it can leave one that would work again.
    session.execute(delete(Token).where(Token.user_id == user.id))
    session.commit()
    return user
