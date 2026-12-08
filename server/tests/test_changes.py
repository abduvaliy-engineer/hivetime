"""Tests for edits and deletes of time with a reason, and the change history (Q24, Q28)."""

import pytest
from test_auth import MEMBER, bearer, token_for

# The fixtures are imported so pytest finds them in this module too.
from test_projects import member, other_owner, owner  # noqa: F401
from test_time_entries import REASON, STOP, list_entries, task, upload, uploaded  # noqa: F401


def patch(client, headers, entry, **body):
    return client.patch(f"/api/time-entries/{entry['id']}", json=body, headers=headers)


def changes(client, headers):
    response = client.get("/api/time-entries/changes", headers=headers)
    assert response.status_code == 200, response.text
    return response.json()


@pytest.mark.parametrize("reason", [None, "", "   "])
def test_edit_needs_a_reason(client, member, task, reason):  # noqa: F811
    entry = uploaded(client, member, task)
    body = {"stopped_at": "2026-12-08T10:00:00Z"} | ({} if reason is None else {"reason": reason})

    response = patch(client, member, entry, **body)

    assert response.status_code == 422
    assert list_entries(client, member) == [entry]


def test_delete_needs_a_reason(client, member, task):  # noqa: F811
    entry = uploaded(client, member, task)

    response = client.delete(f"/api/time-entries/{entry['id']}", headers=member)

    assert response.status_code == 422
    assert list_entries(client, member) == [entry]


def test_an_edit_is_kept_in_the_history_with_old_and_new_times(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, member, task)

    assert patch(client, member, entry, stopped_at="2026-12-08T20:30:00Z", reason=REASON).status_code == 200

    [change] = changes(client, owner)
    assert change["entry_id"] == entry["id"]
    assert change["action"] == "edit"
    assert change["changed_by"] == client.get("/api/auth/me", headers=member).json()["id"]
    assert change["old_started_at"] == change["new_started_at"] == entry["started_at"]
    assert change["old_stopped_at"] == STOP
    assert change["new_stopped_at"] == "2026-12-08T20:30:00Z"
    assert change["reason"] == REASON


def test_a_delete_is_kept_in_the_history(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, member, task)

    response = client.delete(f"/api/time-entries/{entry['id']}", params={"reason": "Wrong task"}, headers=member)

    assert response.status_code == 204
    [change] = changes(client, owner)
    assert change["action"] == "delete"
    assert change["old_stopped_at"] == STOP
    assert change["new_started_at"] is None and change["new_stopped_at"] is None
    assert change["reason"] == "Wrong task"


def test_a_deleted_entry_does_not_come_back_when_sync_uploads_it_again(client, member, task):  # noqa: F811
    entry = uploaded(client, member, task)
    assert client.delete(f"/api/time-entries/{entry['id']}", params={"reason": REASON}, headers=member).status_code == 204

    again = upload(client, member, task)

    assert again.status_code == 200
    assert list_entries(client, member) == []


def test_a_member_sees_only_the_history_of_their_own_entries(client, owner, member, task):  # noqa: F811
    own = uploaded(client, owner, task)
    assert patch(client, owner, own, stopped_at="2026-12-08T10:00:00Z", reason=REASON).status_code == 200

    assert changes(client, member) == []
    assert len(changes(client, owner)) == 1


def test_history_of_another_organization_is_not_shown(client, member, task, other_owner):  # noqa: F811
    entry = uploaded(client, member, task)
    assert patch(client, member, entry, stopped_at="2026-12-08T10:00:00Z", reason=REASON).status_code == 200

    assert changes(client, other_owner) == []


def test_member_still_cannot_edit_someone_elses_entry_with_a_reason(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, owner, task)

    response = patch(client, member, entry, stopped_at="2026-12-08T10:00:00Z", reason=REASON)

    assert response.status_code == 404
    assert changes(client, owner) == []
