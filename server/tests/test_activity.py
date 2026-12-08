"""Tests for activity % per 10-minute block, uploaded with each time entry (Q39 to Q45)."""

import pytest
from test_auth import MEMBER
from test_dashboard import WEEK, signed_in, words

# The fixtures are imported so pytest finds them in this module too.
from test_projects import member, other_owner, owner  # noqa: F401
from test_time_entries import CLIENT_ID, OTHER_CLIENT_ID, REASON, list_entries, task, upload  # noqa: F401

# START and STOP of test_time_entries: 09:00 to 10:30 UTC, nine full blocks.
BLOCKS = [{"block_start": f"2026-12-08T{9 + n // 6:02d}:{n % 6 * 10:02d}:00Z", "active_seconds": 420} for n in range(9)]


def upload_with(client, headers, task, activity, **fields):  # noqa: F811
    body = {
        "client_id": fields.get("client_id", CLIENT_ID),
        "task_id": task,
        "started_at": fields.get("started_at", "2026-12-08T09:00:00Z"),
        "stopped_at": fields.get("stopped_at", "2026-12-08T10:30:00Z"),
        "activity": activity,
    }
    return client.post("/api/time-entries", json=body, headers=headers)


def test_an_entry_uploads_with_its_activity(client, member, task):  # noqa: F811
    response = upload_with(client, member, task, BLOCKS)

    assert response.status_code == 201, response.text
    assert response.json()["activity_percent"] == 70


def test_an_entry_without_activity_data_has_no_percent(client, member, task):  # noqa: F811
    response = upload(client, member, task)

    assert response.status_code == 201
    assert response.json()["activity_percent"] is None


def test_an_entry_with_no_input_at_all_is_zero_percent(client, member, task):  # noqa: F811
    response = upload_with(client, member, task, [])

    assert response.json()["activity_percent"] == 0


def test_a_repeated_upload_keeps_the_first_activity(client, member, task):  # noqa: F811
    upload_with(client, member, task, BLOCKS)

    again = upload_with(client, member, task, [{**block, "active_seconds": 0} for block in BLOCKS])

    assert again.status_code == 200
    assert again.json()["activity_percent"] == 70


def test_a_partly_tracked_block_counts_only_its_tracked_seconds(client, member, task):  # noqa: F811
    # 09:05 to 09:15 touches two blocks, 300 s each; 150 s of input in each is 50%.
    activity = [
        {"block_start": "2026-12-08T09:00:00Z", "active_seconds": 150},
        {"block_start": "2026-12-08T09:10:00Z", "active_seconds": 150},
    ]

    response = upload_with(
        client, member, task, activity, started_at="2026-12-08T09:05:00Z", stopped_at="2026-12-08T09:15:00Z"
    )

    assert response.json()["activity_percent"] == 50


def test_shortening_an_entry_never_pushes_activity_over_100(client, member, task):  # noqa: F811
    entry = upload_with(client, member, task, [{**block, "active_seconds": 600} for block in BLOCKS]).json()

    response = client.patch(
        f"/api/time-entries/{entry['id']}", json={"stopped_at": "2026-12-08T09:05:00Z", "reason": REASON}, headers=member
    )

    assert response.json()["activity_percent"] == 100


@pytest.mark.parametrize(
    "block",
    [
        {"block_start": "2026-12-08T09:03:00Z", "active_seconds": 10},
        {"block_start": "2026-12-08T09:00:00Z", "active_seconds": 601},
        {"block_start": "2026-12-08T09:00:00Z", "active_seconds": -1},
        {"block_start": "2026-12-08T11:00:00Z", "active_seconds": 10},
        {"block_start": "2026-12-08T09:00:00", "active_seconds": 10},
    ],
)
def test_bad_activity_blocks_are_refused(client, member, task, block):  # noqa: F811
    response = upload_with(client, member, task, [block])

    assert response.status_code == 422
    assert list_entries(client, member) == []


def test_the_same_block_twice_is_refused(client, member, task):  # noqa: F811
    response = upload_with(client, member, task, [BLOCKS[0], BLOCKS[0]])

    assert response.status_code == 422


def test_hours_page_shows_activity_per_day_and_per_entry(client, owner, member, task):  # noqa: F811
    upload_with(client, member, task, BLOCKS)
    upload_with(
        client,
        member,
        task,
        [{"block_start": "2026-12-09T09:00:00Z", "active_seconds": 300}],
        client_id=OTHER_CLIENT_ID,
        started_at="2026-12-09T09:00:00Z",
        stopped_at="2026-12-09T09:10:00Z",
    )
    signed_in(client)

    page = words(client.get(f"/?start={WEEK}"))

    assert f"{MEMBER['email']} 0:00 1:30 70% 0:10 50% 0:00 0:00 0:00 0:00 1:40 68%" in page
    assert "1:30 70%" in page


def test_hours_page_shows_no_percent_when_there_is_no_activity_data(client, owner, member, task):  # noqa: F811
    upload(client, member, task)
    signed_in(client)

    page = words(client.get(f"/?start={WEEK}"))

    assert f"{MEMBER['email']} 0:00 1:30 0:00 0:00 0:00 0:00 0:00 1:30" in page
