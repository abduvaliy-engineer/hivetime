"""Tests for the Projects page: its cookie routes under /dashboard/data, their roles and their Origin check (Q174)."""

import pytest
from test_auth import MEMBER
from test_dashboard import signed_in

# The fixtures are imported so pytest finds them in this module too.
from test_projects import create_task, list_projects, member, other_owner, owner, project_id, task_id  # noqa: F401

from app.routers import dashboard

PROJECTS = "/dashboard/data/projects"
WRITES = [
    ("POST", PROJECTS),
    ("PATCH", f"{PROJECTS}/1"),
    ("POST", f"{PROJECTS}/1/tasks"),
    ("PATCH", "/dashboard/data/tasks/1"),
]


def write(client, method, path, origin="http://testserver", **body):
    return client.request(method, path, json=body, headers={"Origin": origin}, follow_redirects=False)


def as_member(client):
    signed_in(client, MEMBER["email"], MEMBER["password"])


def as_other_owner(client):
    signed_in(client, "zed@example.com")


# The page


def test_the_projects_page_serves_the_web_app_on_reload(client, owner, tmp_path, monkeypatch):  # noqa: F811
    (tmp_path / "index.html").write_text("<title>hivetime</title>")
    monkeypatch.setattr(dashboard, "WEB_DIST", tmp_path)
    signed_in(client)

    response = client.get("/dashboard/projects", follow_redirects=False)

    assert response.status_code == 200
    assert response.text == "<title>hivetime</title>"


@pytest.mark.parametrize("path", ["/dashboard/projects", PROJECTS])
def test_the_projects_page_needs_a_login(client, path):
    response = client.get(path, follow_redirects=False)

    assert response.status_code == 303
    assert response.headers["location"] == "/login"


@pytest.mark.parametrize(("method", "path"), WRITES)
def test_a_write_needs_a_login(client, owner, method, path):  # noqa: F811
    task_id(client, owner)

    response = write(client, method, path, name="Shop")

    assert response.status_code == 303
    assert response.headers["location"] == "/login"
    assert [p["name"] for p in list_projects(client, owner)] == ["Website"]


@pytest.mark.parametrize(("method", "path"), WRITES)
def test_a_write_from_another_origin_is_refused(client, owner, method, path):  # noqa: F811
    task_id(client, owner)
    before = list_projects(client, owner)
    signed_in(client)

    response = write(client, method, path, origin="http://evil.example", name="Shop")

    assert response.status_code == 403
    assert response.text == "Cross-origin form posts are not allowed"
    assert list_projects(client, owner) == before


def test_the_cookie_still_does_not_open_the_api(client, owner):  # noqa: F811
    signed_in(client)

    assert client.get("/api/projects").status_code == 401
    assert write(client, "POST", "/api/projects", name="Shop").status_code == 401


# The Owner


def test_the_page_lists_projects_with_tasks_and_the_viewer(client, owner):  # noqa: F811
    task_id(client, owner)
    signed_in(client)

    body = client.get(PROJECTS).json()

    assert body["projects"] == list_projects(client, owner)
    assert body["projects"][0]["tasks"][0]["name"] == "Design"
    assert body["me"] == client.get("/dashboard/data").json()["me"]


def test_owner_creates_renames_and_archives_a_project(client, owner):  # noqa: F811
    signed_in(client)

    created = write(client, "POST", PROJECTS, name="  Website ")
    assert created.status_code == 201, created.text
    path = f"{PROJECTS}/{created.json()['id']}"
    renamed = write(client, "PATCH", path, name="Shop")
    archived = write(client, "PATCH", path, archived=True)

    assert created.json()["name"] == "Website"
    assert renamed.json()["name"] == "Shop"
    assert archived.json()["archived"] is True
    # The desktop app reads the API, so a project made here must show there.
    assert list_projects(client, owner) == [archived.json()]
    assert write(client, "PATCH", path, archived=False).json()["archived"] is False


def test_owner_adds_renames_completes_and_reopens_a_task(client, owner):  # noqa: F811
    project = project_id(client, owner)
    signed_in(client)

    created = write(client, "POST", f"{PROJECTS}/{project}/tasks", name=" Design ")
    assert created.status_code == 201, created.text
    path = f"/dashboard/data/tasks/{created.json()['id']}"
    renamed = write(client, "PATCH", path, name="Build")
    completed = write(client, "PATCH", path, archived=True)
    reopened = write(client, "PATCH", path, archived=False)

    assert created.json()["name"] == "Design"
    assert renamed.json()["name"] == "Build"
    assert completed.json()["archived"] is True
    assert reopened.json()["archived"] is False


@pytest.mark.parametrize("name", ["   ", "x" * 101])
@pytest.mark.parametrize(("method", "path"), WRITES)
def test_a_blank_or_long_name_is_refused(client, owner, method, path, name):  # noqa: F811
    task_id(client, owner)
    signed_in(client)

    assert write(client, method, path, name=name).status_code == 422


# A Member: what the API allows, nothing more (Q55, Q57)


def test_member_reads_the_projects_page(client, owner, member):  # noqa: F811
    task_id(client, owner)
    as_member(client)

    body = client.get(PROJECTS).json()

    assert body["me"]["role"] == "member"
    assert body["projects"] == list_projects(client, owner)


def test_member_cannot_create_rename_or_archive_a_project(client, owner, member):  # noqa: F811
    id = project_id(client, owner)
    before = list_projects(client, owner)
    as_member(client)

    assert write(client, "POST", PROJECTS, name="Shop").status_code == 403
    assert write(client, "PATCH", f"{PROJECTS}/{id}", name="Shop").status_code == 403
    assert write(client, "PATCH", f"{PROJECTS}/{id}", archived=True).status_code == 403
    assert list_projects(client, owner) == before


def test_member_adds_and_completes_a_task_but_cannot_rename_or_reopen_it(client, owner, member):  # noqa: F811
    project = project_id(client, owner)
    as_member(client)

    created = write(client, "POST", f"{PROJECTS}/{project}/tasks", name="Design")
    assert created.status_code == 201, created.text
    path = f"/dashboard/data/tasks/{created.json()['id']}"

    assert write(client, "PATCH", path, name="Build").status_code == 403
    assert write(client, "PATCH", path, archived=True).status_code == 200
    assert write(client, "PATCH", path, archived=False).status_code == 403
    task = list_projects(client, owner)[0]["tasks"][0]
    assert (task["name"], task["archived"]) == ("Design", True)


def test_member_cannot_add_a_task_to_an_archived_project_on_the_page(client, owner, member):  # noqa: F811
    id = project_id(client, owner)
    client.patch(f"/api/projects/{id}", json={"archived": True}, headers=owner)
    as_member(client)

    assert write(client, "POST", f"{PROJECTS}/{id}/tasks", name="Design").status_code == 404


# Another organization


def test_another_organization_sees_and_changes_nothing(client, owner, other_owner):  # noqa: F811
    project = project_id(client, owner)
    task = create_task(client, owner, project).json()["id"]
    before = list_projects(client, owner)
    as_other_owner(client)

    assert client.get(PROJECTS).json()["projects"] == []
    assert write(client, "PATCH", f"{PROJECTS}/{project}", name="Stolen").status_code == 404
    assert write(client, "POST", f"{PROJECTS}/{project}/tasks", name="Stolen").status_code == 404
    assert write(client, "PATCH", f"/dashboard/data/tasks/{task}", name="Stolen").status_code == 404
    assert list_projects(client, owner) == before
