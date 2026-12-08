"""Tests for the Alembic wiring."""

import os
import sqlite3
import subprocess
import sys
from contextlib import closing
from pathlib import Path

SERVER_DIR = Path(__file__).parents[1]


def run_alembic(db_path, *args):
    return subprocess.run(
        [sys.executable, "-m", "alembic", *args],
        cwd=SERVER_DIR,
        env={**os.environ, "DATABASE_URL": f"sqlite:///{db_path}"},
        capture_output=True,
        text=True,
    )


def table_names(db_path):
    with closing(sqlite3.connect(db_path)) as connection:
        return {name for (name,) in connection.execute("SELECT name FROM sqlite_master WHERE type = 'table'")}


def test_alembic_upgrade_head_runs_against_database_url(tmp_path):
    db_path = tmp_path / "hivetime.db"

    result = run_alembic(db_path, "upgrade", "head")

    assert result.returncode == 0, result.stderr
    assert "alembic_version" in table_names(db_path)


def test_migrations_create_the_tables_the_models_describe(tmp_path):
    db_path = tmp_path / "hivetime.db"

    upgrade = run_alembic(db_path, "upgrade", "head")

    assert upgrade.returncode == 0, upgrade.stderr
    assert {"organizations", "users", "tokens", "projects", "tasks", "time_entries"} <= table_names(db_path)
    # alembic check fails when the models and the migrations have drifted apart.
    check = run_alembic(db_path, "check")
    assert check.returncode == 0, check.stdout + check.stderr
