"""Tests for the set-password and restore-member commands (Q175), run in-process on the test database."""

import io
from datetime import UTC, datetime

import pytest
from sqlalchemy import select
from sqlalchemy.orm import Session
from test_auth import MEMBER, OWNER, bearer, login, token_for
from test_members import member_id

# The fixtures are imported so pytest finds them in this module too.
from test_projects import member, owner  # noqa: F401
from test_time_entries import list_entries, task, uploaded  # noqa: F401

from app import cli
from app.models import Token, User

NEW_PASSWORD = "purple monkey dishwasher"  # nosec B105  # test value


@pytest.fixture
def run(engine, monkeypatch, capsys):
    """Run a server command on the test database.

    Args:
        engine: The per-test database.
        monkeypatch: Points the command at that database and feeds its stdin.
        capsys: Captures what the command prints.

    Returns:
        A function that takes the arguments and the typed password, and gives the exit code, stdout and stderr.
    """
    monkeypatch.setattr(cli, "engine", engine)

    def run_command(*argv, password=""):
        monkeypatch.setattr("sys.stdin", io.StringIO(password + "\n"))
        capsys.readouterr()
        code = cli.main(list(argv))
        output = capsys.readouterr()
        return code, output.out, output.err

    return run_command


def remove(client, owner):  # noqa: F811
    assert client.delete(f"/api/members/{member_id(client, owner)}", headers=owner).status_code == 204


def can_log_in(client, password):
    return login(client, MEMBER["email"], password).status_code == 200


def test_set_password_replaces_the_old_password(client, member, run):  # noqa: F811
    code, out, err = run("set-password", "--email", " BOB@example.com ", password=NEW_PASSWORD)

    assert code == 0, err
    assert MEMBER["email"] in out
    assert can_log_in(client, NEW_PASSWORD)
    assert not can_log_in(client, MEMBER["password"])


def test_set_password_ends_every_login_of_that_person_only(client, owner, member, run):  # noqa: F811
    second = bearer(token_for(client, MEMBER["email"], MEMBER["password"]))

    code, _, err = run("set-password", "--email", MEMBER["email"], password=NEW_PASSWORD)

    assert code == 0, err
    assert client.get("/api/auth/me", headers=member).status_code == 401
    assert client.get("/api/auth/me", headers=second).status_code == 401
    assert client.get("/api/auth/me", headers=owner).status_code == 200


def test_set_password_works_for_an_owner(client, owner, run):  # noqa: F811
    code, _, err = run("set-password", "--email", OWNER["email"], password=NEW_PASSWORD)

    assert code == 0, err
    assert login(client, OWNER["email"], NEW_PASSWORD).status_code == 200


@pytest.mark.parametrize("password", ["", "short12", "x" * 129])
def test_set_password_refuses_a_password_create_owner_would_refuse(client, member, run, password):  # noqa: F811
    code, _, err = run("set-password", "--email", MEMBER["email"], password=password)

    assert code == 1
    assert "8 to 128 characters" in err
    assert can_log_in(client, MEMBER["password"])
    assert client.get("/api/auth/me", headers=member).status_code == 200


def test_set_password_refuses_an_unknown_email(client, member, run):  # noqa: F811
    code, _, err = run("set-password", "--email", "nobody@example.com", password=NEW_PASSWORD)

    assert code == 1
    assert "nobody@example.com" in err


@pytest.mark.parametrize("email", [MEMBER["email"], "nobody@example.com"])
def test_set_password_never_prints_the_password(client, member, run, email):  # noqa: F811
    _, out, err = run("set-password", "--email", email, password=NEW_PASSWORD)

    assert email in out + err
    assert NEW_PASSWORD not in out + err


def test_set_password_asks_without_echo_on_a_terminal(client, engine, member, monkeypatch):  # noqa: F811
    terminal = io.StringIO("typed in the clear\n")
    terminal.isatty = lambda: True
    monkeypatch.setattr("sys.stdin", terminal)
    monkeypatch.setattr("getpass.getpass", lambda prompt: NEW_PASSWORD)
    monkeypatch.setattr(cli, "engine", engine)

    assert cli.main(["set-password", "--email", MEMBER["email"]]) == 0

    assert can_log_in(client, NEW_PASSWORD)


def test_set_password_does_not_restore_a_removed_person(client, owner, member, run):  # noqa: F811
    remove(client, owner)

    code, out, err = run("set-password", "--email", MEMBER["email"], password=NEW_PASSWORD)

    assert code == 0, err
    assert "restore-member" in out
    assert not can_log_in(client, NEW_PASSWORD)


def test_restore_member_lets_the_person_log_in_again(client, owner, member, run):  # noqa: F811
    remove(client, owner)

    code, out, err = run("restore-member", "--email", " BOB@example.com ")

    assert code == 0, err
    assert MEMBER["email"] in out
    assert can_log_in(client, MEMBER["password"])


def test_restore_member_keeps_their_past_hours(client, owner, member, task, run):  # noqa: F811
    entry = uploaded(client, member, task)
    remove(client, owner)

    code, _, err = run("restore-member", "--email", MEMBER["email"])

    assert code == 0, err
    assert list_entries(client, owner) == [entry]
    assert list_entries(client, bearer(token_for(client, MEMBER["email"], MEMBER["password"]))) == [entry]
    [restored] = [user for user in client.get("/api/members", headers=owner).json() if user["email"] == MEMBER["email"]]
    assert restored["removed"] is False


def test_restore_member_does_not_bring_back_a_token_that_outlived_the_removal(client, engine, member, run):  # noqa: F811
    with Session(engine) as session:
        user = session.scalar(select(User).where(User.email == MEMBER["email"]))
        user.removed_at = datetime.now(UTC)
        session.commit()
        assert session.scalar(select(Token).where(Token.user_id == user.id)) is not None

    code, _, err = run("restore-member", "--email", MEMBER["email"])

    assert code == 0, err
    assert client.get("/api/auth/me", headers=member).status_code == 401


def test_restore_member_refuses_an_unknown_email(client, member, run):  # noqa: F811
    code, _, err = run("restore-member", "--email", "nobody@example.com")

    assert code == 1
    assert "nobody@example.com" in err


def test_restore_member_refuses_someone_who_is_not_removed(client, member, run):  # noqa: F811
    code, _, err = run("restore-member", "--email", MEMBER["email"])

    assert code == 1
    assert "not removed" in err
    assert client.get("/api/auth/me", headers=member).status_code == 200
