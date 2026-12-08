"""Tests for screenshots: upload once per client id, who sees them, delete with a reason, 90-day prune (Q102 to Q106)."""

from datetime import UTC, datetime, timedelta

import pytest
from sqlalchemy import text
from test_auth import bearer, token_for
from test_dashboard import post, signed_in, words

# The fixtures are imported so pytest finds them in this module too.
from test_projects import member, other_owner, owner  # noqa: F401
from test_time_entries import CLIENT_ID, REASON, list_entries, task, upload, uploaded  # noqa: F401

from app.services import screenshots

SHOT_ID = "7c2d1e4f-5a6b-4c7d-8e9f-0a1b2c3d4e5f"
OTHER_SHOT_ID = "8d3e2f5a-6b7c-4d8e-9fa0-1b2c3d4e5f60"
# A tiny file is enough: the server checks the JPEG start bytes, it does not decode the image.
JPEG = b"\xff\xd8\xff\xe0" + b"fake jpeg body" * 10
# Inside the 09:40 block of the 09:00 to 10:30 entry of test_time_entries.
TAKEN_AT = "2026-12-08T09:44:10Z"


@pytest.fixture(autouse=True)
def screenshot_dir(tmp_path, monkeypatch):
    """Keep screenshot files in a fresh directory per test, with the hourly prune already done.

    Args:
        tmp_path: Pytest's per-test directory.
        monkeypatch: Pytest's monkeypatch fixture.

    Returns:
        The directory the files land in.
    """
    monkeypatch.setattr(screenshots, "SCREENSHOTS_DIR", tmp_path)
    monkeypatch.setattr(screenshots, "_pruned_at", datetime.now(UTC))
    return tmp_path


def upload_shot(client, headers, client_id=SHOT_ID, entry_client_id=CLIENT_ID, taken_at=TAKEN_AT, data=JPEG, kind="image/jpeg"):
    form = {"client_id": client_id, "entry_client_id": entry_client_id, "taken_at": taken_at}
    return client.post("/api/screenshots", data=form, files={"image": ("shot.jpg", data, kind)}, headers=headers)


def uploaded_shot(client, headers, **fields):
    response = upload_shot(client, headers, **fields)
    assert response.status_code == 201, response.text
    return response.json()


def list_shots(client, headers, start="2026-12-08T00:00:00Z", stop="2026-12-09T00:00:00Z"):
    response = client.get("/api/screenshots", params={"start": start, "stop": stop}, headers=headers)
    assert response.status_code == 200, response.text
    return response.json()


def delete_shot(client, headers, shot, reason=REASON):
    return client.delete(f"/api/screenshots/{shot['id']}", params={"reason": reason}, headers=headers)


def entry_with_activity(client, headers, task):  # noqa: F811
    body = {
        "client_id": CLIENT_ID,
        "task_id": task,
        "started_at": "2026-12-08T09:00:00Z",
        "stopped_at": "2026-12-08T10:30:00Z",
        "activity": [
            {"block_start": "2026-12-08T09:00:00Z", "active_seconds": 600},
            {"block_start": "2026-12-08T09:40:00Z", "active_seconds": 200},
            {"block_start": "2026-12-08T10:00:00Z", "active_seconds": 120},
        ],
    }
    response = client.post("/api/time-entries", json=body, headers=headers)
    assert response.status_code == 201, response.text
    return response.json()


# Upload


def test_sync_uploads_a_screenshot_of_its_entry(client, member, task, screenshot_dir):  # noqa: F811
    entry = uploaded(client, member, task)

    shot = uploaded_shot(client, member)

    assert shot == {
        "id": shot["id"],
        "client_id": SHOT_ID,
        "user_id": entry["user_id"],
        "entry_id": entry["id"],
        "taken_at": TAKEN_AT,
    }
    image = client.get(f"/api/screenshots/{shot['id']}/image", headers=member)
    assert image.status_code == 200
    assert image.headers["content-type"] == "image/jpeg"
    assert image.content == JPEG
    assert len(list(screenshot_dir.rglob("*.jpg"))) == 1


def test_uploading_the_same_client_id_again_does_not_duplicate_the_screenshot(client, member, task):  # noqa: F811
    uploaded(client, member, task)
    shot = uploaded_shot(client, member)

    again = upload_shot(client, member)

    assert again.status_code == 200
    assert again.json() == shot
    assert list_shots(client, member) == [shot]


@pytest.mark.parametrize(
    ("fields", "status"),
    [
        ({"data": b"\x89PNG\r\n\x1a\n not a jpeg"}, 415),
        ({"kind": "text/plain"}, 415),
        ({"data": b"\xff\xd8\xff" + b"0" * (2 * 1024 * 1024)}, 413),
        ({"taken_at": "2026-12-08T08:59:59Z"}, 422),
        ({"taken_at": "2026-12-08T10:30:01Z"}, 422),
        ({"taken_at": "2026-12-08T09:44:10"}, 422),
        # 422, not 404: an older server without this route answers 404, and the app must keep the screenshot then.
        ({"entry_client_id": "5f1c9d1e-93a4-4c0b-8a57-2f6f0c1e7d22"}, 422),
    ],
)
def test_a_bad_screenshot_is_refused(client, member, task, screenshot_dir, fields, status):  # noqa: F811
    uploaded(client, member, task)

    response = upload_shot(client, member, **fields)

    assert response.status_code == status, response.text
    assert list_shots(client, member) == []
    assert list(screenshot_dir.rglob("*")) == []


def test_a_screenshot_cannot_go_on_someone_elses_entry(client, owner, member, task):  # noqa: F811
    uploaded(client, owner, task)

    assert upload_shot(client, member).status_code == 422


def test_a_screenshot_needs_a_login(client):
    assert upload_shot(client, {}).status_code == 401


# Who sees them (Q104)


def test_the_owner_sees_everyones_screenshots_and_a_member_only_their_own(client, owner, member, task):  # noqa: F811
    uploaded(client, owner, task)
    uploaded(client, member, task)
    owners = uploaded_shot(client, owner)
    members = uploaded_shot(client, member, client_id=OTHER_SHOT_ID)

    assert {shot["id"] for shot in list_shots(client, owner)} == {owners["id"], members["id"]}
    assert list_shots(client, member) == [members]
    assert client.get(f"/api/screenshots/{owners['id']}/image", headers=member).status_code == 404
    assert client.get(f"/api/screenshots/{members['id']}/image", headers=owner).status_code == 200


def test_another_organization_sees_no_screenshots(client, member, task, other_owner):  # noqa: F811
    uploaded(client, member, task)
    shot = uploaded_shot(client, member)

    assert list_shots(client, other_owner) == []
    assert client.get(f"/api/screenshots/{shot['id']}/image", headers=other_owner).status_code == 404
    assert delete_shot(client, other_owner, shot).status_code == 404


def test_screenshots_are_listed_by_date_range(client, member, task):  # noqa: F811
    uploaded(client, member, task)
    shot = uploaded_shot(client, member)

    assert list_shots(client, member, "2026-12-08T09:45:00Z", "2026-12-08T10:00:00Z") == []
    assert list_shots(client, member, "2026-12-08T09:44:00Z", "2026-12-08T09:45:00Z") == [shot]


@pytest.mark.parametrize(
    "params",
    [
        {},
        {"start": "2026-12-08T00:00:00Z", "stop": "2026-12-08T00:00:00Z"},
        {"start": "2026-12-01T00:00:00Z", "stop": "2027-01-02T00:00:00Z"},
    ],
)
def test_the_list_needs_a_range_of_at_most_31_days(client, member, params):  # noqa: F811
    assert client.get("/api/screenshots", params=params, headers=member).status_code == 422


# Delete with a reason (Q104)


def test_delete_needs_a_reason(client, member, task):  # noqa: F811
    uploaded(client, member, task)
    shot = uploaded_shot(client, member)

    assert client.delete(f"/api/screenshots/{shot['id']}", headers=member).status_code == 422
    assert delete_shot(client, member, shot, reason="  ").status_code == 422
    assert list_shots(client, member) == [shot]


def test_deleting_a_screenshot_in_the_middle_splits_the_entry_around_its_block(client, owner, member, task, engine, screenshot_dir):  # noqa: F811
    entry = entry_with_activity(client, member, task)
    shot = uploaded_shot(client, member)
    later = uploaded_shot(client, member, client_id=OTHER_SHOT_ID, taken_at="2026-12-08T10:05:00Z")

    assert delete_shot(client, member, shot).status_code == 204

    entries = sorted(list_entries(client, member), key=lambda e: e["started_at"])
    assert [(e["started_at"], e["stopped_at"]) for e in entries] == [
        ("2026-12-08T09:00:00Z", "2026-12-08T09:40:00Z"),
        ("2026-12-08T09:50:00Z", "2026-12-08T10:30:00Z"),
    ]
    assert entries[0]["id"] == entry["id"]
    # 600 of 2400 s, and 120 of 2400 s: each part keeps its own blocks.
    assert [e["activity_percent"] for e in entries] == [25, 5]
    # The 09:40 block went with the cut; 09:00 and 10:00 are left.
    with engine.connect() as connection:
        assert connection.execute(text("SELECT count(*) FROM activity_blocks")).scalar() == 2
    # The later screenshot moves to the part it lies in.
    assert [s["entry_id"] for s in list_shots(client, member)] == [entries[1]["id"]]
    assert later["entry_id"] == entry["id"]
    assert len(list(screenshot_dir.rglob("*.jpg"))) == 1
    changes = client.get("/api/time-entries/changes", headers=owner).json()
    assert {(c["action"], c["reason"]) for c in changes} == {("edit", REASON)}
    assert sorted((c["new_started_at"], c["new_stopped_at"]) for c in changes) == [
        ("2026-12-08T09:00:00Z", "2026-12-08T09:40:00Z"),
        ("2026-12-08T09:50:00Z", "2026-12-08T10:30:00Z"),
    ]


@pytest.mark.parametrize(
    ("taken_at", "left"),
    [
        ("2026-12-08T09:03:00Z", ("2026-12-08T09:10:00Z", "2026-12-08T10:30:00Z")),
        ("2026-12-08T10:25:00Z", ("2026-12-08T09:00:00Z", "2026-12-08T10:20:00Z")),
    ],
)
def test_deleting_a_screenshot_at_an_end_trims_the_entry(client, owner, member, task, taken_at, left):  # noqa: F811
    uploaded(client, member, task)
    shot = uploaded_shot(client, member, taken_at=taken_at)

    assert delete_shot(client, owner, shot).status_code == 204

    assert [(e["started_at"], e["stopped_at"]) for e in list_entries(client, member)] == [left]
    [change] = client.get("/api/time-entries/changes", headers=owner).json()
    assert (change["action"], change["reason"]) == ("edit", REASON)


def test_deleting_the_screenshot_of_a_short_entry_deletes_the_entry(client, owner, member, task):  # noqa: F811
    uploaded(client, member, task, started_at="2026-12-08T09:02:00Z", stopped_at="2026-12-08T09:08:00Z")
    shot = uploaded_shot(client, member, taken_at="2026-12-08T09:05:00Z")

    assert delete_shot(client, member, shot).status_code == 204

    assert list_entries(client, member) == []
    [change] = client.get("/api/time-entries/changes", headers=owner).json()
    assert (change["action"], change["reason"]) == ("delete", REASON)


def test_a_member_cannot_delete_someone_elses_screenshot(client, owner, member, task):  # noqa: F811
    uploaded(client, owner, task)
    shot = uploaded_shot(client, owner)

    assert delete_shot(client, member, shot).status_code == 404
    assert list_shots(client, owner) == [shot]


# 90-day prune (Q105)


def test_screenshots_older_than_90_days_are_pruned_on_upload_at_most_hourly(client, member, task, screenshot_dir, monkeypatch):  # noqa: F811
    old = datetime.now(UTC).replace(microsecond=0) - timedelta(days=91)
    fresh = datetime.now(UTC).replace(microsecond=0) - timedelta(minutes=5)
    for client_id, at in [(CLIENT_ID, old), ("5f1c9d1e-93a4-4c0b-8a57-2f6f0c1e7d22", fresh)]:
        uploaded(client, member, task, client_id=client_id, started_at=at.isoformat(), stopped_at=(at + timedelta(minutes=1)).isoformat())
    uploaded_shot(client, member, taken_at=old.isoformat())
    assert len(list(screenshot_dir.rglob("*.jpg"))) == 1

    # The prune ran less than an hour ago (fixture), so nothing goes yet.
    uploaded_shot(client, member, client_id=OTHER_SHOT_ID, entry_client_id="5f1c9d1e-93a4-4c0b-8a57-2f6f0c1e7d22", taken_at=fresh.isoformat())
    assert len(list(screenshot_dir.rglob("*.jpg"))) == 2

    monkeypatch.setattr(screenshots, "_pruned_at", datetime.now(UTC) - timedelta(hours=2))
    upload_shot(client, member, client_id=OTHER_SHOT_ID, entry_client_id="5f1c9d1e-93a4-4c0b-8a57-2f6f0c1e7d22", taken_at=fresh.isoformat())

    left = list_shots(client, member, (old - timedelta(days=1)).isoformat(), (old + timedelta(days=30)).isoformat())
    assert left == []
    assert len(list(screenshot_dir.rglob("*.jpg"))) == 1


# Dashboard page


def test_the_dashboard_shows_a_days_screenshots_with_person_task_and_activity(client, owner, member, task):  # noqa: F811
    entry_with_activity(client, member, task)
    shot = uploaded_shot(client, member)
    signed_in(client)

    page = client.get("/screenshots", params={"day": "2026-12-08"})

    text_ = words(page)
    assert "bob@example.com" in text_
    assert "Website / Design" in text_
    assert "09:44" in text_
    # 200 active of the 600 tracked seconds in the 09:40 block.
    assert "33%" in text_
    assert f'src="/screenshots/{shot["id"]}/image"' in page.text
    image = client.get(f"/screenshots/{shot['id']}/image")
    assert image.status_code == 200 and image.content == JPEG


def test_a_member_on_the_dashboard_sees_only_their_own_screenshots(client, owner, member, task):  # noqa: F811
    uploaded(client, owner, task)
    shot = uploaded_shot(client, owner)
    signed_in(client, "bob@example.com", "battery staple")

    assert "ada@example.com" not in words(client.get("/screenshots", params={"day": "2026-12-08"}))
    assert client.get(f"/screenshots/{shot['id']}/image").status_code == 404


def test_the_dashboard_deletes_a_screenshot_with_a_reason(client, owner, member, task):  # noqa: F811
    uploaded(client, member, task)
    shot = uploaded_shot(client, member)
    signed_in(client)

    response = post(client, f"/screenshots/{shot['id']}/delete?day=2026-12-08", reason="Private chat on screen")

    assert response.status_code == 303
    assert response.headers["location"] == "/screenshots?day=2026-12-08"
    assert list_shots(client, member) == []
    assert len(list_entries(client, member)) == 2
