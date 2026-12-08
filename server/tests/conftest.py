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


@pytest.fixture
def engine():
    """Yield a fresh in-memory database with every table created.

    Returns:
        An engine whose single connection is shared across threads.
    """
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
