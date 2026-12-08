"""Tests for time entries: sync uploads them once, an Owner sees everyone's, a Member their own."""

import pytest

# The fixtures are imported so pytest finds them in this module too.
from test_projects import member, other_owner, owner, task_id  # noqa: F401

CLIENT_ID = "0b0e7a52-6f0c-4d2a-9c58-1d0f6a1f3b11"
OTHER_CLIENT_ID = "5f1c9d1e-93a4-4c0b-8a57-2f6f0c1e7d22"
START = "2026-12-08T09:00:00Z"
STOP = "2026-12-08T10:30:00Z"
REASON = "Forgot to stop the timer"


@pytest.fixture
def task(client, owner):  # noqa: F811
    """Create a project with one task in the Owner's organization.

    Args:
        client: The test client.
        owner: Headers of the Owner who creates them.

    Returns:
        Id of the task.
    """
    return task_id(client, owner)


def upload(client, headers, task, client_id=CLIENT_ID, started_at=START, stopped_at=STOP):
    body = {"client_id": client_id, "task_id": task, "started_at": started_at, "stopped_at": stopped_at}
    return client.post("/api/time-entries", json=body, headers=headers)


def uploaded(client, headers, task, **fields):
    response = upload(client, headers, task, **fields)
    assert response.status_code == 201, response.text
    return response.json()


def list_entries(client, headers):
    response = client.get("/api/time-entries", headers=headers)
    assert response.status_code == 200, response.text
    return response.json()


def user_id(client, headers):
    return client.get("/api/auth/me", headers=headers).json()["id"]


def test_sync_uploads_a_time_entry_on_a_task(client, member, task):  # noqa: F811
    response = upload(client, member, task)

    assert response.status_code == 201
    entry = response.json()
    assert entry == {
        "id": entry["id"],
        "client_id": CLIENT_ID,
        "user_id": user_id(client, member),
        "task_id": task,
        "started_at": START,
        "stopped_at": STOP,
        "activity_percent": None,
    }
    assert list_entries(client, member) == [entry]


def test_uploading_the_same_client_id_again_does_not_duplicate_the_entry(client, member, task):  # noqa: F811
    entry = uploaded(client, member, task)

    again = upload(client, member, task)

    assert again.status_code == 200
    assert again.json() == entry
    assert list_entries(client, member) == [entry]


def test_uploading_again_keeps_the_stored_entry(client, member, task):  # noqa: F811
    entry = uploaded(client, member, task)

    again = upload(client, member, task, stopped_at="2026-12-08T23:00:00Z")

    assert again.status_code == 200
    assert again.json() == entry
    assert list_entries(client, member) == [entry]


def test_two_users_can_upload_the_same_client_id(client, owner, member, task):  # noqa: F811
    first = uploaded(client, member, task)

    second = upload(client, owner, task)

    assert second.status_code == 201
    assert second.json()["id"] != first["id"]
    assert second.json()["user_id"] == user_id(client, owner)
    assert len(list_entries(client, owner)) == 2


def test_upload_stores_times_in_utc(client, member, task):  # noqa: F811
    entry = uploaded(client, member, task, started_at="2026-12-08T14:00:00+05:00", stopped_at="2026-12-08T15:30:00+05:00")

    assert entry["started_at"] == START
    assert entry["stopped_at"] == STOP


def test_upload_rejects_a_time_without_a_timezone(client, member, task):  # noqa: F811
    response = upload(client, member, task, started_at="2026-12-08T09:00:00")

    assert response.status_code == 422


def test_upload_rejects_a_stop_that_is_not_after_the_start(client, member, task):  # noqa: F811
    response = upload(client, member, task, started_at=STOP, stopped_at=STOP)

    assert response.status_code == 422
    assert list_entries(client, member) == []


def test_upload_rejects_a_client_id_that_is_not_a_uuid(client, member, task):  # noqa: F811
    response = upload(client, member, task, client_id="42")

    assert response.status_code == 422


def test_upload_answers_404_for_an_unknown_task(client, member):  # noqa: F811
    response = upload(client, member, 999)

    assert response.status_code == 404
    assert response.json() == {"detail": "Task not found"}


def test_upload_answers_404_for_a_task_of_another_organization(client, member, other_owner):  # noqa: F811
    response = upload(client, member, task_id(client, other_owner))

    assert response.status_code == 404
    assert response.json() == {"detail": "Task not found"}
    assert list_entries(client, member) == []


def test_upload_accepts_an_archived_task(client, owner, member, task):  # noqa: F811
    assert client.patch(f"/api/tasks/{task}", json={"archived": True}, headers=owner).status_code == 200

    response = upload(client, member, task)

    assert response.status_code == 201


def test_member_lists_only_their_own_entries(client, owner, member, task):  # noqa: F811
    uploaded(client, owner, task)
    mine = uploaded(client, member, task, client_id=OTHER_CLIENT_ID)

    assert list_entries(client, member) == [mine]


def test_owner_lists_everyones_entries_newest_first(client, owner, member, task):  # noqa: F811
    older = uploaded(client, member, task)
    newer = uploaded(
        client, owner, task, client_id=OTHER_CLIENT_ID, started_at="2026-12-09T09:00:00Z", stopped_at="2026-12-09T10:00:00Z"
    )

    assert list_entries(client, owner) == [newer, older]


def test_entries_of_another_organization_are_not_listed(client, member, task, other_owner):  # noqa: F811
    uploaded(client, member, task)

    assert list_entries(client, other_owner) == []


def test_owner_edits_the_times_of_a_members_entry(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, member, task)
    changes = {"started_at": "2026-12-08T09:15:00Z", "stopped_at": "2026-12-08T10:00:00Z"}

    response = client.patch(f"/api/time-entries/{entry['id']}", json={**changes, "reason": REASON}, headers=owner)

    assert response.status_code == 200
    assert response.json() == {**entry, **changes}
    assert list_entries(client, member) == [{**entry, **changes}]


def test_member_edits_only_the_stop_of_their_own_entry(client, member, task):  # noqa: F811
    entry = uploaded(client, member, task)

    response = client.patch(
        f"/api/time-entries/{entry['id']}", json={"started_at": None, "stopped_at": "2026-12-08T10:00:00Z", "reason": REASON}, headers=member
    )

    assert response.status_code == 200
    assert response.json() == {**entry, "stopped_at": "2026-12-08T10:00:00Z"}


def test_edit_rejects_a_stop_that_is_not_after_the_start(client, member, task):  # noqa: F811
    entry = uploaded(client, member, task)

    response = client.patch(f"/api/time-entries/{entry['id']}", json={"stopped_at": "2026-12-08T08:00:00Z", "reason": REASON}, headers=member)

    assert response.status_code == 422
    assert list_entries(client, member) == [entry]


def test_member_cannot_edit_the_entry_of_someone_else(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, owner, task)

    response = client.patch(f"/api/time-entries/{entry['id']}", json={"stopped_at": "2026-12-08T10:00:00Z", "reason": REASON}, headers=member)

    assert response.status_code == 404
    assert response.json() == {"detail": "Time entry not found"}
    assert list_entries(client, owner) == [entry]


def test_owner_cannot_edit_an_entry_of_another_organization(client, member, task, other_owner):  # noqa: F811
    entry = uploaded(client, member, task)

    response = client.patch(
        f"/api/time-entries/{entry['id']}", json={"stopped_at": "2026-12-08T10:00:00Z", "reason": REASON}, headers=other_owner
    )

    assert response.status_code == 404
    assert response.json() == {"detail": "Time entry not found"}
    assert list_entries(client, member) == [entry]


def test_edit_answers_404_for_an_unknown_entry(client, owner):  # noqa: F811
    response = client.patch("/api/time-entries/999", json={"stopped_at": STOP, "reason": REASON}, headers=owner)

    assert response.status_code == 404
    assert response.json() == {"detail": "Time entry not found"}


def test_owner_deletes_a_members_entry(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, member, task)

    response = client.delete(f"/api/time-entries/{entry['id']}", params={"reason": REASON}, headers=owner)

    assert response.status_code == 204
    assert list_entries(client, member) == []


def test_member_deletes_their_own_entry(client, member, task):  # noqa: F811
    entry = uploaded(client, member, task)

    response = client.delete(f"/api/time-entries/{entry['id']}", params={"reason": REASON}, headers=member)

    assert response.status_code == 204
    assert list_entries(client, member) == []


def test_member_cannot_delete_the_entry_of_someone_else(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, owner, task)

    response = client.delete(f"/api/time-entries/{entry['id']}", params={"reason": REASON}, headers=member)

    assert response.status_code == 404
    assert response.json() == {"detail": "Time entry not found"}
    assert list_entries(client, owner) == [entry]


def test_owner_cannot_delete_an_entry_of_another_organization(client, member, task, other_owner):  # noqa: F811
    entry = uploaded(client, member, task)

    response = client.delete(f"/api/time-entries/{entry['id']}", params={"reason": REASON}, headers=other_owner)

    assert response.status_code == 404
    assert response.json() == {"detail": "Time entry not found"}
    assert list_entries(client, member) == [entry]


def test_delete_answers_404_for_an_unknown_entry(client, owner):  # noqa: F811
    response = client.delete("/api/time-entries/999", params={"reason": REASON}, headers=owner)

    assert response.status_code == 404
    assert response.json() == {"detail": "Time entry not found"}


@pytest.mark.parametrize(
    ("method", "path"),
    [
        ("GET", "/api/time-entries"),
        ("POST", "/api/time-entries"),
        ("PATCH", "/api/time-entries/1"),
        ("DELETE", "/api/time-entries/1"),
    ],
)
def test_time_entries_require_a_token(client, method, path):
    response = client.request(method, path, json={})

    assert response.status_code == 401
