"""Tests for the create-owner command (Q29) and removing a person while keeping their hours (Q30)."""

import subprocess
import sys

from test_auth import MEMBER, OWNER, bearer, login, token_for
from test_migrations import SERVER_DIR, run_alembic

# The fixtures are imported so pytest finds them in this module too.
from test_projects import member, other_owner, owner  # noqa: F401
from test_time_entries import list_entries, task, uploaded  # noqa: F401


def create_owner(db_path, password, email="ada@example.com", organization="Hive"):
    return subprocess.run(  # nosec B603  # fixed argv, test only
        [sys.executable, "-m", "app.cli", "create-owner", "--email", email, "--organization", organization],
        cwd=SERVER_DIR,
        env={"DATABASE_URL": f"sqlite:///{db_path}", "PATH": ""},
        input=password + "\n",
        capture_output=True,
        text=True,
    )


def member_id(client, owner):  # noqa: F811
    users = client.get("/api/members", headers=owner).json()
    return next(user["id"] for user in users if user["email"] == MEMBER["email"])


def test_create_owner_command_makes_the_first_owner(tmp_path):
    db_path = tmp_path / "hivetime.db"
    assert run_alembic(db_path, "upgrade", "head").returncode == 0

    result = create_owner(db_path, "correct horse")

    assert result.returncode == 0, result.stderr
    assert "ada@example.com" in result.stdout
    assert "correct horse" not in result.stdout + result.stderr


def test_create_owner_command_refuses_a_short_password(tmp_path):
    db_path = tmp_path / "hivetime.db"
    assert run_alembic(db_path, "upgrade", "head").returncode == 0

    result = create_owner(db_path, "short12")

    assert result.returncode != 0
    assert "8 characters" in result.stderr


def test_create_owner_command_refuses_a_taken_email(tmp_path):
    db_path = tmp_path / "hivetime.db"
    assert run_alembic(db_path, "upgrade", "head").returncode == 0
    assert create_owner(db_path, "correct horse").returncode == 0

    result = create_owner(db_path, "correct horse", email="ADA@example.com", organization="Other")

    assert result.returncode != 0
    assert "already" in result.stderr


def test_owner_lists_the_members_of_their_organization(client, owner, member, other_owner):  # noqa: F811
    response = client.get("/api/members", headers=owner)

    assert response.status_code == 200
    assert sorted(user["email"] for user in response.json()) == [OWNER["email"], MEMBER["email"]]


def test_removing_a_member_ends_their_login_at_once(client, owner, member):  # noqa: F811
    response = client.delete(f"/api/members/{member_id(client, owner)}", headers=owner)

    assert response.status_code == 204
    assert client.get("/api/auth/me", headers=member).status_code == 401
    assert login(client, MEMBER["email"], MEMBER["password"]).status_code == 401


def test_removing_a_member_keeps_their_hours(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, member, task)

    assert client.delete(f"/api/members/{member_id(client, owner)}", headers=owner).status_code == 204

    assert list_entries(client, owner) == [entry]
    [removed] = [user for user in client.get("/api/members", headers=owner).json() if user["email"] == MEMBER["email"]]
    assert removed["removed"] is True


def test_an_owner_cannot_remove_themselves(client, owner):  # noqa: F811
    me = client.get("/api/auth/me", headers=owner).json()

    response = client.delete(f"/api/members/{me['id']}", headers=owner)

    assert response.status_code == 409
    assert client.get("/api/auth/me", headers=owner).status_code == 200


def test_a_member_cannot_remove_anyone(client, owner, member):  # noqa: F811
    response = client.delete(f"/api/members/{member_id(client, owner)}", headers=member)

    assert response.status_code == 403


def test_an_owner_cannot_remove_someone_of_another_organization(client, owner, member, other_owner):  # noqa: F811
    response = client.delete(f"/api/members/{member_id(client, owner)}", headers=other_owner)

    assert response.status_code == 404
    assert client.get("/api/auth/me", headers=member).status_code == 200


def test_a_removed_email_cannot_be_added_again_silently(client, owner, member):  # noqa: F811
    assert client.delete(f"/api/members/{member_id(client, owner)}", headers=owner).status_code == 204

    response = client.post("/api/members", json=MEMBER, headers=owner)

    assert response.status_code == 409
