"""Tests for projects and tasks: an Owner manages them, a Member only reads them."""

import pytest
from test_auth import MEMBER, add_member, bearer, owner_headers, register, token_for


@pytest.fixture
def owner(client):
    """Register the Owner of the organization "Hive".

    Args:
        client: The test client.

    Returns:
        Request headers carrying the Owner's token.
    """
    return owner_headers(client)


@pytest.fixture
def member(client, owner):
    """Add a Member to the Owner's organization.

    Args:
        client: The test client.
        owner: Headers of the Owner who adds the Member.

    Returns:
        Request headers carrying the Member's token.
    """
    assert add_member(client, owner).status_code == 201
    return bearer(token_for(client, MEMBER["email"], MEMBER["password"]))


@pytest.fixture
def other_owner(client):
    """Register the Owner of a second organization.

    Args:
        client: The test client.

    Returns:
        Request headers carrying that Owner's token.
    """
    assert register(client, email="zed@example.com", organization_name="Other").status_code == 201
    return bearer(token_for(client, "zed@example.com"))


def create_project(client, headers, name="Website"):
    return client.post("/api/projects", json={"name": name}, headers=headers)


def create_task(client, headers, project_id, name="Design"):
    return client.post(f"/api/projects/{project_id}/tasks", json={"name": name}, headers=headers)


def project_id(client, headers):
    response = create_project(client, headers)
    assert response.status_code == 201, response.text
    return response.json()["id"]


def task_id(client, headers):
    response = create_task(client, headers, project_id(client, headers))
    assert response.status_code == 201, response.text
    return response.json()["id"]


def list_projects(client, headers):
    response = client.get("/api/projects", headers=headers)
    assert response.status_code == 200, response.text
    return response.json()


def test_owner_creates_a_project(client, owner):
    response = create_project(client, owner, name="  Website ")

    assert response.status_code == 201
    assert response.json() == {"id": response.json()["id"], "name": "Website", "archived": False, "tasks": []}


def test_create_project_rejects_a_blank_name(client, owner):
    response = create_project(client, owner, name="   ")

    assert response.status_code == 422


def test_member_cannot_create_a_project(client, member):
    response = create_project(client, member)

    assert response.status_code == 403


def test_create_project_requires_a_token(client):
    response = client.post("/api/projects", json={"name": "Website"})

    assert response.status_code == 401


def test_owner_renames_a_project(client, owner):
    id = project_id(client, owner)

    response = client.patch(f"/api/projects/{id}", json={"name": "Shop"}, headers=owner)

    assert response.status_code == 200
    assert response.json()["name"] == "Shop"
    assert [project["name"] for project in list_projects(client, owner)] == ["Shop"]


def test_owner_archives_a_project_and_brings_it_back(client, owner):
    id = project_id(client, owner)

    archived = client.patch(f"/api/projects/{id}", json={"archived": True}, headers=owner)

    assert archived.status_code == 200
    assert archived.json()["archived"] is True
    assert archived.json()["name"] == "Website"
    assert list_projects(client, owner)[0]["archived"] is True
    restored = client.patch(f"/api/projects/{id}", json={"archived": False}, headers=owner)
    assert restored.json()["archived"] is False


def test_edit_project_ignores_a_null_name(client, owner):
    id = project_id(client, owner)

    response = client.patch(f"/api/projects/{id}", json={"name": None, "archived": True}, headers=owner)

    assert response.status_code == 200
    assert response.json()["name"] == "Website"


def test_edit_project_rejects_a_blank_name(client, owner):
    id = project_id(client, owner)

    response = client.patch(f"/api/projects/{id}", json={"name": " "}, headers=owner)

    assert response.status_code == 422


def test_member_cannot_edit_a_project(client, owner, member):
    id = project_id(client, owner)

    response = client.patch(f"/api/projects/{id}", json={"archived": True}, headers=member)

    assert response.status_code == 403
    assert list_projects(client, owner)[0]["archived"] is False


def test_edit_answers_404_for_an_unknown_project(client, owner):
    response = client.patch("/api/projects/999", json={"name": "Shop"}, headers=owner)

    assert response.status_code == 404
    assert response.json() == {"detail": "Project not found"}


def test_owner_cannot_edit_a_project_of_another_organization(client, owner, other_owner):
    id = project_id(client, owner)

    response = client.patch(f"/api/projects/{id}", json={"name": "Stolen"}, headers=other_owner)

    assert response.status_code == 404
    assert list_projects(client, owner)[0]["name"] == "Website"


def test_owner_adds_a_task_to_a_project(client, owner):
    id = project_id(client, owner)

    response = create_task(client, owner, id, name=" Design  ")

    assert response.status_code == 201
    task = response.json()
    assert task == {
        "id": task["id"],
        "project_id": id,
        "name": "Design",
        "archived": False,
        "description": None,
        "created_at": task["created_at"],
        "updated_at": task["created_at"],
    }
    assert list_projects(client, owner)[0]["tasks"] == [task]


def test_create_task_rejects_a_blank_name(client, owner):
    response = create_task(client, owner, project_id(client, owner), name="")

    assert response.status_code == 422


def test_member_adds_a_task(client, owner, member):
    # Q55 reverses the earlier Owner-only rule: Members add tasks from the desktop app, as in Hubstaff.
    id = project_id(client, owner)

    response = create_task(client, member, id)

    assert response.status_code == 201
    assert [task["name"] for task in list_projects(client, owner)[0]["tasks"]] == ["Design"]


def test_create_task_answers_404_for_an_unknown_project(client, owner):
    response = create_task(client, owner, 999)

    assert response.status_code == 404
    assert response.json() == {"detail": "Project not found"}


def test_owner_cannot_add_a_task_to_a_project_of_another_organization(client, owner, other_owner):
    id = project_id(client, owner)

    response = create_task(client, other_owner, id)

    assert response.status_code == 404
    assert list_projects(client, owner)[0]["tasks"] == []


def test_owner_renames_a_task(client, owner):
    id = task_id(client, owner)

    response = client.patch(f"/api/tasks/{id}", json={"name": "Build"}, headers=owner)

    assert response.status_code == 200
    assert response.json()["name"] == "Build"
    assert list_projects(client, owner)[0]["tasks"][0]["name"] == "Build"


def test_owner_archives_a_task_and_brings_it_back(client, owner):
    id = task_id(client, owner)

    archived = client.patch(f"/api/tasks/{id}", json={"archived": True}, headers=owner)

    assert archived.status_code == 200
    assert archived.json()["archived"] is True
    assert archived.json()["name"] == "Design"
    project = list_projects(client, owner)[0]
    assert project["tasks"][0]["archived"] is True
    assert project["archived"] is False
    restored = client.patch(f"/api/tasks/{id}", json={"archived": False}, headers=owner)
    assert restored.json()["archived"] is False


def test_member_cannot_edit_a_task(client, owner, member):
    id = task_id(client, owner)

    response = client.patch(f"/api/tasks/{id}", json={"name": "Build"}, headers=member)

    assert response.status_code == 403
    assert list_projects(client, owner)[0]["tasks"][0]["name"] == "Design"


def test_edit_answers_404_for_an_unknown_task(client, owner):
    response = client.patch("/api/tasks/999", json={"name": "Build"}, headers=owner)

    assert response.status_code == 404
    assert response.json() == {"detail": "Task not found"}


def test_owner_cannot_edit_a_task_of_another_organization(client, owner, other_owner):
    id = task_id(client, owner)

    response = client.patch(f"/api/tasks/{id}", json={"name": "Stolen"}, headers=other_owner)

    assert response.status_code == 404
    assert list_projects(client, owner)[0]["tasks"][0]["name"] == "Design"


def test_member_reads_the_projects_and_tasks_of_their_organization(client, owner, member):
    first = project_id(client, owner)
    second = create_project(client, owner, name="Shop").json()["id"]
    task = create_task(client, owner, first).json()

    projects = list_projects(client, member)

    assert projects == [
        {"id": first, "name": "Website", "archived": False, "tasks": [task]},
        {"id": second, "name": "Shop", "archived": False, "tasks": []},
    ]
    assert projects == list_projects(client, owner)


def test_projects_of_another_organization_are_not_listed(client, owner, other_owner):
    project_id(client, owner)

    assert list_projects(client, other_owner) == []


def test_list_projects_requires_a_token(client):
    response = client.get("/api/projects")

    assert response.status_code == 401
