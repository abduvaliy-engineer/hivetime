"""Shared fixtures for the server tests."""

import os

# Set before app.db is imported so tests never touch a real database file.
os.environ["DATABASE_URL"] = "sqlite://"

import pytest
from fastapi.testclient import TestClient

from app.main import app


@pytest.fixture
def client():
    """Yield a test client and drop dependency overrides afterwards.

    Returns:
        A TestClient bound to the server app.
    """
    yield TestClient(app)
    app.dependency_overrides.clear()
