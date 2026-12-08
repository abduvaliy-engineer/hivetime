"""Tests that out-of-range dates and ids get a 422 instead of a 500."""

import pytest

# The fixtures are imported so pytest finds them in this module too.
from test_dashboard import WEEK, signed_in
from test_projects import member, other_owner, owner  # noqa: F401
from test_time_entries import REASON, list_entries, task, upload, uploaded  # noqa: F401

HUGE = "99999999999999999999999"


@pytest.mark.parametrize(
    ("started_at", "stopped_at"),
    [("0001-01-01T00:00:00+05:00", "0001-01-01T05:00:00+05:00"), ("9999-12-31T20:00:00-05:00", "9999-12-31T22:00:00-05:00")],
)
def test_upload_refuses_dates_far_from_now(client, member, task, started_at, stopped_at):  # noqa: F811
    response = upload(client, member, task, started_at=started_at, stopped_at=stopped_at)

    assert response.status_code == 422


def test_edit_refuses_dates_far_from_now(client, member, task):  # noqa: F811
    entry = uploaded(client, member, task)

    response = client.patch(
        f"/api/time-entries/{entry['id']}",
        json={"started_at": "0001-01-01T01:00:00+05:00", "reason": REASON},
        headers=member,
    )

    assert response.status_code == 422
    assert list_entries(client, member) == [entry]


@pytest.mark.parametrize(
    ("method", "path"),
    [
        ("PATCH", f"/api/projects/{HUGE}"),
        ("PATCH", f"/api/tasks/{HUGE}"),
        ("PATCH", f"/api/time-entries/{HUGE}"),
        ("DELETE", f"/api/time-entries/{HUGE}"),
        ("DELETE", f"/api/members/{HUGE}"),
    ],
)
def test_huge_ids_in_the_path_get_422(client, owner, method, path):  # noqa: F811
    response = client.request(method, path, json={"name": "x", "reason": REASON}, params={"reason": REASON}, headers=owner)

    assert response.status_code == 422


def test_upload_with_a_huge_task_id_gets_422(client, member):  # noqa: F811
    response = upload(client, member, int(HUGE))

    assert response.status_code == 422


@pytest.mark.parametrize("start", ["0001-01-01", "9999-12-31"])
def test_hours_page_refuses_a_week_far_from_now(client, owner, start):  # noqa: F811
    signed_in(client)

    response = client.get(f"/?start={start}")

    assert response.status_code == 422


def test_dashboard_edit_refuses_a_date_far_from_now(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, member, task)
    signed_in(client)
    form = {"started_at": "0001-01-01T01:00", "stopped_at": "2026-12-08T10:00", "timezone": "Asia/Tokyo", "reason": REASON}

    response = client.post(f"/entries/{entry['id']}?start={WEEK}", data=form, follow_redirects=False)

    assert response.status_code == 422
    assert list_entries(client, member) == [entry]


@pytest.mark.parametrize("path", [f"/entries/{HUGE}/delete", f"/projects/{HUGE}", f"/tasks/{HUGE}"])
def test_dashboard_huge_ids_get_422(client, owner, path):  # noqa: F811
    signed_in(client)

    response = client.post(path, data={"name": "x", "reason": REASON}, follow_redirects=False)

    assert response.status_code == 422
