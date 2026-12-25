"""Tests for where screenshot files live: beside the database, or in SCREENSHOTS_DIR."""

import os
import subprocess
import sys
from pathlib import Path

import pytest
from test_migrations import SERVER_DIR


def screenshots_dir(database_url, **extra):
    """Import the service in a fresh Python, because the directory is read from the environment at import.

    Args:
        database_url: DATABASE_URL of the fresh Python.
        **extra: More environment variables to set.

    Returns:
        The directory the service would use.
    """
    env = {name: value for name, value in os.environ.items() if name != "SCREENSHOTS_DIR"}
    result = subprocess.run(
        [sys.executable, "-c", "from app.services import screenshots; print(screenshots.SCREENSHOTS_DIR)"],
        cwd=SERVER_DIR,
        env={**env, "DATABASE_URL": database_url, **extra},
        capture_output=True,
        text=True,
    )
    assert result.returncode == 0, result.stderr
    return Path(result.stdout.strip())


def test_screenshots_live_beside_the_sqlite_file_by_default(tmp_path):
    assert screenshots_dir(f"sqlite:///{tmp_path}/hivetime.db") == tmp_path / "screenshots"


@pytest.mark.parametrize("database_url", ["sqlite:///./hivetime.db", "sqlite://"])
def test_a_relative_or_in_memory_database_keeps_screenshots_in_the_working_directory(database_url):
    assert screenshots_dir(database_url) == Path("screenshots")


def test_screenshots_dir_overrides_the_default(tmp_path):
    assert screenshots_dir("sqlite:///./hivetime.db", SCREENSHOTS_DIR=str(tmp_path / "shots")) == tmp_path / "shots"


def test_the_docker_image_keeps_screenshots_in_the_data_volume():
    # Existing deployments already hold their files there.
    assert "SCREENSHOTS_DIR=/data/screenshots" in (SERVER_DIR / "Dockerfile").read_text(encoding="utf-8")
