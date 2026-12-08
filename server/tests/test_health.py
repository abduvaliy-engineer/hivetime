"""Tests for the /health endpoint."""

from sqlalchemy import create_engine
from sqlalchemy.orm import Session

from app.db import get_session
from app.main import app


def test_health_reports_db_ok(client):
    response = client.get("/health")

    assert response.status_code == 200
    assert response.json() == {"db": "ok"}


def test_health_reports_db_error_when_database_is_unreachable(client, tmp_path):
    broken = create_engine(f"sqlite:///{tmp_path}/missing/hivetime.db")

    def broken_session():
        with Session(broken) as session:
            yield session

    app.dependency_overrides[get_session] = broken_session

    response = client.get("/health")

    assert response.status_code == 503
    assert response.json() == {"db": "error"}
