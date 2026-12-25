"""Tests for the Members page: its Owner-only cookie routes under /dashboard/data and what they never show (Q179)."""

import pytest
from test_auth import MEMBER, login
from test_dashboard import signed_in
from test_members import member_id

# The fixtures are imported so pytest finds them in this module too.
from test_projects import member, other_owner, owner  # noqa: F401
from test_time_entries import list_entries, task, uploaded  # noqa: F401
from test_web_projects import as_member, as_other_owner, write

from app.routers import dashboard

MEMBERS = "/dashboard/data/members"
NEW = {"email": "eve@example.com", "password": "purple monkey"}
WRITES = [("POST", MEMBERS), ("DELETE", f"{MEMBERS}/2")]


def people(client, headers):
    response = client.get("/api/members", headers=headers)
    assert response.status_code == 200, response.text
    return response.json()


# The page


def test_the_members_page_serves_the_web_app_on_reload(client, owner, tmp_path, monkeypatch):  # noqa: F811
    (tmp_path / "index.html").write_text("<title>hivetime</title>")
    monkeypatch.setattr(dashboard, "WEB_DIST", tmp_path)
    signed_in(client)

    response = client.get("/dashboard/members", follow_redirects=False)

    assert response.status_code == 200
    assert response.text == "<title>hivetime</title>"


@pytest.mark.parametrize("path", ["/dashboard/members", MEMBERS])
def test_the_members_page_needs_a_login(client, path):
    response = client.get(path, follow_redirects=False)

    assert response.status_code == 303
    assert response.headers["location"] == "/login"


@pytest.mark.parametrize(("method", "path"), WRITES)
def test_a_write_needs_a_login(client, owner, member, method, path):  # noqa: F811
    before = people(client, owner)

    response = write(client, method, path, **NEW)

    assert response.status_code == 303
    assert response.headers["location"] == "/login"
    assert people(client, owner) == before


@pytest.mark.parametrize(("method", "path"), WRITES)
def test_a_write_from_another_origin_is_refused(client, owner, member, method, path):  # noqa: F811
    before = people(client, owner)
    signed_in(client)

    response = write(client, method, path, origin="http://evil.example", **NEW)

    assert response.status_code == 403
    assert response.text == "Cross-origin form posts are not allowed"
    assert people(client, owner) == before


# The Owner


def test_the_page_lists_the_organizations_people_and_the_viewer(client, owner, member, other_owner):  # noqa: F811
    signed_in(client)

    body = client.get(MEMBERS).json()

    assert body["members"] == people(client, owner)
    assert [(m["email"], m["role"], m["removed"]) for m in body["members"]] == [
        ("ada@example.com", "owner", False),
        ("bob@example.com", "member", False),
    ]
    assert body["me"] == client.get("/dashboard/data").json()["me"]


def test_owner_adds_a_member_who_can_log_in(client, owner):  # noqa: F811
    signed_in(client)

    response = write(client, "POST", MEMBERS, email=" Eve@Example.com ", password=NEW["password"])

    assert response.status_code == 201, response.text
    assert (response.json()["email"], response.json()["role"]) == (NEW["email"], "member")
    assert response.json() in people(client, owner)
    assert login(client, NEW["email"], NEW["password"]).status_code == 200


def test_a_used_email_is_refused_even_after_a_removal(client, owner, member):  # noqa: F811
    signed_in(client)
    body = {"email": MEMBER["email"], "password": NEW["password"]}

    assert write(client, "POST", MEMBERS, **body).status_code == 409
    assert write(client, "DELETE", f"{MEMBERS}/{member_id(client, owner)}").status_code == 204
    assert write(client, "POST", MEMBERS, **body).status_code == 409
    # The refused add must not let a removed person back in either.
    assert login(client, MEMBER["email"], NEW["password"]).status_code == 401


def test_removing_ends_the_login_and_keeps_the_hours(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, member, task)
    signed_in(client)

    assert write(client, "DELETE", f"{MEMBERS}/{member_id(client, owner)}").status_code == 204

    assert client.get("/api/auth/me", headers=member).status_code == 401
    assert login(client, MEMBER["email"], MEMBER["password"]).status_code == 401
    assert list_entries(client, owner) == [entry]
    assert [m["removed"] for m in client.get(MEMBERS).json()["members"]] == [False, True]


def test_an_owner_cannot_remove_themselves_on_the_page(client, owner):  # noqa: F811
    signed_in(client)
    me = client.get(MEMBERS).json()["me"]["id"]

    assert write(client, "DELETE", f"{MEMBERS}/{me}").status_code == 409
    assert client.get(MEMBERS).status_code == 200


# Passwords


@pytest.mark.parametrize("path", [MEMBERS, "/api/members"])
@pytest.mark.parametrize(
    "body",
    [
        {"email": "eve@example.com", "password": "hunter2"},
        {"email": "eve@example.com", "password": "hunter2" * 20},
        {"email": "no address", "password": "hunter2hunter2"},
        {"password": "hunter2hunter2"},
    ],
    ids=["short", "long", "bad email", "no email"],
)
def test_a_refused_member_never_gets_the_password_echoed(client, owner, path, body):  # noqa: F811
    signed_in(client)

    response = client.post(path, json=body, headers=owner)

    assert response.status_code == 422
    assert response.json()["detail"][0]["loc"][0] == "body"
    assert "hunter2" not in response.text


def test_no_answer_holds_a_password_or_its_hash(client, owner, member):  # noqa: F811
    signed_in(client)

    added = write(client, "POST", MEMBERS, **NEW)
    listed = client.get(MEMBERS)

    assert added.status_code == 201
    for response in (added, listed):
        assert "password" not in response.text
        assert "argon2" not in response.text
        assert NEW["password"] not in response.text


# A Member and another organization


def test_a_member_gets_403_from_every_route(client, owner, member):  # noqa: F811
    before = people(client, owner)
    as_member(client)

    assert client.get(MEMBERS).status_code == 403
    assert write(client, "POST", MEMBERS, **NEW).status_code == 403
    assert write(client, "DELETE", f"{MEMBERS}/{before[1]['id']}").status_code == 403
    assert write(client, "DELETE", f"{MEMBERS}/{before[0]['id']}").status_code == 403
    assert people(client, owner) == before


def test_another_organization_sees_and_removes_no_one(client, owner, member, other_owner):  # noqa: F811
    before = people(client, owner)
    as_other_owner(client)

    assert [m["email"] for m in client.get(MEMBERS).json()["members"]] == ["zed@example.com"]
    assert write(client, "DELETE", f"{MEMBERS}/{before[1]['id']}").status_code == 404
    assert people(client, owner) == before
