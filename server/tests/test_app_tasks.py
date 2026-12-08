"""Tests for tasks as the desktop app uses them: Members add and complete tasks, tasks carry a description and dates (Q55 to Q57)."""

from datetime import datetime

# The fixtures are imported so pytest finds them in this module too.
from test_projects import create_task, list_projects, member, other_owner, owner, project_id, task_id  # noqa: F401


def test_a_task_can_have_a_description(client, owner):  # noqa: F811
    response = client.post(
        f"/api/projects/{project_id(client, owner)}/tasks",
        json={"name": "Design", "description": "Landing page hero"},
        headers=owner,
    )

    assert response.status_code == 201
    assert response.json()["description"] == "Landing page hero"


def test_a_task_description_is_at_most_1000_characters(client, owner):  # noqa: F811
    response = client.post(
        f"/api/projects/{project_id(client, owner)}/tasks", json={"name": "Design", "description": "x" * 1001}, headers=owner
    )

    assert response.status_code == 422


def test_a_new_task_carries_utc_dates(client, owner):  # noqa: F811
    task = create_task(client, owner, project_id(client, owner)).json()

    created = datetime.fromisoformat(task["created_at"])
    assert created.utcoffset().total_seconds() == 0
    assert task["updated_at"] == task["created_at"]


def test_a_change_moves_updated_at(client, owner):  # noqa: F811
    task = create_task(client, owner, project_id(client, owner)).json()

    renamed = client.patch(f"/api/tasks/{task['id']}", json={"name": "Build"}, headers=owner).json()

    assert renamed["updated_at"] >= task["updated_at"]
    assert renamed["created_at"] == task["created_at"]


def test_member_completes_a_task(client, owner, member):  # noqa: F811
    id = task_id(client, owner)

    response = client.patch(f"/api/tasks/{id}", json={"archived": True}, headers=member)

    assert response.status_code == 200
    assert list_projects(client, owner)[0]["tasks"][0]["archived"] is True


def test_member_cannot_bring_a_task_back_or_rename_it(client, owner, member):  # noqa: F811
    id = task_id(client, owner)
    client.patch(f"/api/tasks/{id}", json={"archived": True}, headers=owner)

    restore = client.patch(f"/api/tasks/{id}", json={"archived": False}, headers=member)
    both = client.patch(f"/api/tasks/{id}", json={"archived": True, "name": "Build"}, headers=member)

    assert restore.status_code == 403
    assert both.status_code == 403


def test_member_cannot_add_a_task_to_an_archived_project(client, owner, member):  # noqa: F811
    id = project_id(client, owner)
    client.patch(f"/api/projects/{id}", json={"archived": True}, headers=owner)

    response = create_task(client, member, id)

    assert response.status_code == 404


def test_member_cannot_add_a_task_in_another_organization(client, owner, member, other_owner):  # noqa: F811
    response = create_task(client, member, project_id(client, other_owner))

    assert response.status_code == 404


def test_member_cannot_complete_a_task_of_another_organization(client, member, other_owner):  # noqa: F811
    response = client.patch(f"/api/tasks/{task_id(client, other_owner)}", json={"archived": True}, headers=member)

    assert response.status_code == 404
