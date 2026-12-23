"""Shared fixtures for the server tests."""

import os

# Set before app.db is imported so tests never touch a real database file.
os.environ["DATABASE_URL"] = "sqlite://"

import pytest
from fastapi.testclient import TestClient
from sqlalchemy import create_engine
from sqlalchemy.orm import Session
from sqlalchemy.pool import StaticPool

from app.db import Base, get_session
from app.main import app


# These modules stay on SQLite even under TEST_DATABASE_URL (Q83).
SQLITE_ONLY = {"test_migrations", "test_members", "test_health"}


@pytest.fixture
def engine(request):
    """Yield a database with every table created and empty.

    In-memory SQLite by default. When TEST_DATABASE_URL is set (Q59) that database is used instead and its tables are
    dropped and created again for each test, so never point it at a database whose data matters.

    Args:
        request: The running test, to tell which module asks.

    Returns:
        An engine on the test database.
    """
    url = os.environ.get("TEST_DATABASE_URL")
    if url and request.module.__name__ not in SQLITE_ONLY:
        engine = create_engine(url)
        Base.metadata.drop_all(engine)
    else:
        # StaticPool because the test client handles requests on another thread, which would otherwise get its own empty database.
        engine = create_engine("sqlite://", connect_args={"check_same_thread": False}, poolclass=StaticPool)
    Base.metadata.create_all(engine)
    yield engine
    engine.dispose()


@pytest.fixture
def client(engine):
    """Yield a test client on the fresh database and drop dependency overrides afterwards.

    Args:
        engine: The per-test database.

    Returns:
        A TestClient bound to the server app.
    """

    def test_session():
        with Session(engine) as session:
            yield session

    app.dependency_overrides[get_session] = test_session
    yield TestClient(app)
    app.dependency_overrides.clear()
