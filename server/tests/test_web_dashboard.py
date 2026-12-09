"""Tests for the data behind the React Dashboard page (Q114 to Q140)."""

from test_activity import BLOCKS, upload_with
from test_auth import MEMBER
from test_dashboard import signed_in

# The fixtures are imported so pytest finds them in this module too.
from test_projects import member, owner  # noqa: F401
from test_screenshots import JPEG, entry_with_activity, screenshot_dir, uploaded_shot  # noqa: F401
from test_time_entries import OTHER_CLIENT_ID, task, uploaded  # noqa: F401

TODAY = "2026-12-08"
THIRD_CLIENT_ID = "9a3b6c1d-2e4f-4a5b-8c7d-3e2f1a0b9c88"


def data(client, today=TODAY):
    response = client.get("/dashboard/data", params={"today": today}, follow_redirects=False)
    assert response.status_code == 200, response.text
    return response.json()


def this_week(body):
    return [p for p in body["pieces"] if p["week"] == 0]


def test_dashboard_data_needs_a_login(client):
    response = client.get("/dashboard/data", follow_redirects=False)

    assert response.status_code == 303
    assert response.headers["location"] == "/login"


def test_hours_split_per_clock_hour_in_tashkent(client, owner, member, task):  # noqa: F811
    # 17:37:26 to 18:32:00 in Tashkent (UTC+5).
    uploaded(client, member, task, started_at="2026-12-08T12:37:26Z", stopped_at="2026-12-08T13:32:00Z")
    signed_in(client)

    body = data(client)

    assert body["week"] == "2026-12-07"
    assert [(p["day"], p["hour"], p["tracked"], p["active"]) for p in this_week(body)] == [
        (1, 17, 1354, None),
        (1, 18, 1920, None),
    ]
    assert this_week(body)[0]["person"] == MEMBER["email"]


def test_active_seconds_land_in_the_hour_of_their_block(client, owner, member, task):  # noqa: F811
    # 09:00 to 10:30 UTC is 14:00 to 15:30 in Tashkent; each block has 420 active seconds.
    upload_with(client, member, task, BLOCKS)
    signed_in(client)

    pieces = this_week(data(client))

    assert [(p["hour"], p["tracked"], p["active"]) for p in pieces] == [(14, 3600, 2520), (15, 1800, 1260)]


def test_member_sees_only_their_own_hours(client, owner, member, task):  # noqa: F811
    uploaded(client, owner, task)
    uploaded(client, member, task, client_id=OTHER_CLIENT_ID)
    signed_in(client, MEMBER["email"], MEMBER["password"])

    body = data(client)

    assert {p["person"] for p in body["pieces"]} == {MEMBER["email"]}
    assert body["me"]["role"] == "member"


def test_last_weeks_hours_come_marked_as_last_week(client, owner, member, task):  # noqa: F811
    uploaded(client, member, task, started_at="2026-12-01T09:00:00Z", stopped_at="2026-12-01T10:00:00Z")
    uploaded(client, member, task, client_id=OTHER_CLIENT_ID, started_at="2026-11-20T09:00:00Z", stopped_at="2026-11-20T10:00:00Z")
    signed_in(client)

    pieces = data(client)["pieces"]

    assert [(p["week"], p["day"], p["hour"]) for p in pieces] == [(-1, 1, 14)]


def test_timesheet_lists_todays_entries_oldest_first(client, owner, member, task):  # noqa: F811
    uploaded(client, member, task, started_at="2026-12-08T17:39:46Z", stopped_at="2026-12-08T18:08:09Z")
    uploaded(client, member, task, client_id=OTHER_CLIENT_ID, started_at="2026-12-08T12:37:26Z", stopped_at="2026-12-08T13:13:06Z")
    uploaded(client, member, task, client_id=THIRD_CLIENT_ID, started_at="2026-12-07T12:00:00Z", stopped_at="2026-12-07T13:00:00Z")
    signed_in(client)

    rows = data(client)["timesheet"]

    assert [(r["start"], r["stop"], r["seconds"]) for r in rows] == [("17:37", "18:13", 2140), ("22:39", "23:08", 1703)]


# Recent activity (Q119, Q164)


def shot_at(minute):
    return f"2026-12-08T{9 + minute // 60:02d}:{minute % 60:02d}:10Z"


def test_recent_activity_shows_a_screenshot_with_its_person_task_time_and_activity(client, owner, member, task):  # noqa: F811
    entry_with_activity(client, member, task)
    shot = uploaded_shot(client, member)
    signed_in(client)

    shots = data(client)["shots"]

    # 09:44 UTC is 14:44 in Tashkent; 200 active of the 600 tracked seconds in the 09:40 block.
    assert shots == [
        {"id": shot["id"], "user_id": shot["user_id"], "person": MEMBER["email"], "project": "Website",
         "task": "Design", "date": "2026-12-08", "time": "14:44", "percent": 33}
    ]


def test_recent_activity_keeps_the_latest_six_newest_first(client, owner, member, task):  # noqa: F811
    entry_with_activity(client, member, task)
    for n in range(7):
        uploaded_shot(client, member, client_id=f"7c2d1e4f-5a6b-4c7d-8e9f-0a1b2c3d4e5{n}", taken_at=shot_at(n * 10 + 1))
    signed_in(client)

    times = [s["time"] for s in data(client)["shots"]]

    assert times == ["15:01", "14:51", "14:41", "14:31", "14:21", "14:11"]


def test_my_shots_hold_only_the_viewers_own_screenshots(client, owner, member, task):  # noqa: F811
    entry_with_activity(client, member, task)
    uploaded_shot(client, member)
    signed_in(client)

    body = data(client)

    assert len(body["shots"]) == 1
    assert body["my_shots"] == []


def test_the_dashboard_serves_a_screenshot_image_from_the_login_cookie(client, owner, member, task):  # noqa: F811
    entry_with_activity(client, member, task)
    shot = uploaded_shot(client, member)
    signed_in(client)

    image = client.get(f"/dashboard/screenshots/{shot['id']}/image")

    assert image.status_code == 200
    assert image.content == JPEG


def test_a_member_gets_no_image_of_someone_elses_screenshot(client, owner, member, task):  # noqa: F811
    entry_with_activity(client, owner, task)
    shot = uploaded_shot(client, owner)
    signed_in(client, MEMBER["email"], MEMBER["password"])

    assert client.get(f"/dashboard/screenshots/{shot['id']}/image").status_code == 404
