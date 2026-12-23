"""Database engine and session for the server."""

import os
from collections.abc import Iterator

from sqlalchemy import create_engine
from sqlalchemy.orm import DeclarativeBase, Session

DATABASE_URL = os.environ.get("DATABASE_URL", "sqlite:///./hivetime.db")

# SQLite only: FastAPI moves a connection across threads, and psycopg refuses the unknown argument.
engine = create_engine(
    DATABASE_URL, connect_args={"check_same_thread": False} if DATABASE_URL.startswith("sqlite") else {}
)


class Base(DeclarativeBase):
    """Base class for all ORM models."""


def get_session() -> Iterator[Session]:
    """Yield a database session for one request.

    Returns:
        An iterator over one session, closed when the request ends.
    """
    with Session(engine) as session:
        yield session
