"""Tests for the database choice: Postgres through psycopg (Q58, Q81) and the TEST_DATABASE_URL switch (Q59)."""

import subprocess
import sys

from sqlalchemy import create_engine, func, select
from sqlalchemy.orm import Session
from test_migrations import SERVER_DIR

from app.db import Base
from app.models import Organization

# Stops at the first connection attempt, before any network, and prints what the driver would be handed.
SHOW_CONNECT_ARGS = """
from sqlalchemy import event
from app.db import engine

@event.listens_for(engine, "do_connect")
def show(dialect, record, cargs, cparams):
    print(engine.driver, sorted(cparams))
    raise SystemExit(0)

engine.connect()
"""


def connect_args(database_url):
    result = subprocess.run(  # nosec B603  # fixed argv, test only
        [sys.executable, "-c", SHOW_CONNECT_ARGS],
        cwd=SERVER_DIR,
        env={"DATABASE_URL": database_url, "PATH": ""},
        capture_output=True,
        text=True,
    )
    assert result.returncode == 0, result.stderr
    return result.stdout


def test_a_postgres_url_builds_a_psycopg_engine_without_check_same_thread():
    shown = connect_args("postgresql+psycopg://hivetime:secret@db:5432/hivetime")

    assert shown.startswith("psycopg ")
    assert "check_same_thread" not in shown


def test_a_sqlite_url_keeps_check_same_thread():
    shown = connect_args("sqlite://")

    assert "check_same_thread" in shown


def test_the_engine_fixture_uses_test_database_url_with_fresh_tables(request, monkeypatch, tmp_path):
    url = f"sqlite:///{tmp_path}/switch.db"
    left_over = create_engine(url)
    Base.metadata.create_all(left_over)
    with Session(left_over) as session:
        session.add(Organization(name="Left over"))
        session.commit()
    left_over.dispose()
    monkeypatch.setenv("TEST_DATABASE_URL", url)

    engine = request.getfixturevalue("engine")

    assert str(engine.url) == url
    with Session(engine) as session:
        assert session.scalar(select(func.count()).select_from(Organization)) == 0
