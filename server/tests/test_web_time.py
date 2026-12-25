"""Tests for the Time page: a week of entries on the entries' clock, edits and deletes with a reason, history (Q180)."""

from datetime import date

import pytest
from test_auth import MEMBER, OWNER
from test_dashboard import signed_in
from test_members import member_id

# The fixtures are imported so pytest finds them in this module too.
from test_projects import member, other_owner, owner  # noqa: F401
from test_time_entries import OTHER_CLIENT_ID, REASON, list_entries, task, uploaded, user_id  # noqa: F401
from test_web_projects import as_member, as_other_owner, write

from app.routers import dashboard as pages
from app.services import dashboard

TIME = "/dashboard/data/time"
WEEK = "2026-12-07"
NEXT_WEEK = "2026-12-14"
WRITES = ["PATCH", "DELETE"]


def page(client, week=WEEK):
    response = client.get(TIME, params={"week": week}, follow_redirects=False)
    assert response.status_code == 200, response.text
    return response.json()


def path(entry):
    return f"{TIME}/{entry['id']}"


# The page


def test_the_time_page_serves_the_web_app_on_reload(client, owner, tmp_path, monkeypatch):  # noqa: F811
    (tmp_path / "index.html").write_text("<title>hivetime</title>")
    monkeypatch.setattr(pages, "WEB_DIST", tmp_path)
    signed_in(client)

    response = client.get("/dashboard/time", follow_redirects=False)

    assert response.status_code == 200
    assert response.text == "<title>hivetime</title>"


@pytest.mark.parametrize("address", ["/dashboard/time", TIME])
def test_the_time_page_needs_a_login(client, address):
    response = client.get(address, follow_redirects=False)

    assert response.status_code == 303
    assert response.headers["location"] == "/login"


@pytest.mark.parametrize("method", WRITES)
def test_a_write_needs_a_login(client, member, task, method):  # noqa: F811
    entry = uploaded(client, member, task)

    response = write(client, method, path(entry), reason=REASON)

    assert response.status_code == 303
    assert list_entries(client, member) == [entry]


@pytest.mark.parametrize("method", WRITES)
def test_a_write_from_another_origin_is_refused(client, member, task, method):  # noqa: F811
    entry = uploaded(client, member, task)
    as_member(client)

    response = write(client, method, path(entry), origin="http://evil.example", reason=REASON)

    assert response.status_code == 403
    assert response.text == "Cross-origin form posts are not allowed"
    assert list_entries(client, member) == [entry]


# The week and its clock


def test_an_entry_shows_on_the_same_clock_as_the_dashboard(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, member, task, started_at="2026-12-08T09:00:30Z")
    signed_in(client)

    body = page(client)

    assert (body["week"], body["city"]) == (WEEK, "Tashkent")
    assert body["entries"] == [{
        "id": entry["id"], "user_id": entry["user_id"], "person": MEMBER["email"], "project": "Website",
        "task": "Design", "start": "2026-12-08T14:00:30", "stop": "2026-12-08T15:30:00", "seconds": 5370,
        "activity": None, "days": [{"date": "2026-12-08", "seconds": 5370}],
    }]
    [row] = client.get("/dashboard/data", params={"today": "2026-12-08"}).json()["timesheet"]
    assert (row["start"], row["stop"]) == ("14:00", "15:30")


@pytest.mark.parametrize("day", ["2026-12-07", "2026-12-10", "2026-12-13"])
def test_any_day_opens_its_monday_week(client, owner, day):  # noqa: F811
    signed_in(client)

    assert page(client, day)["week"] == WEEK


def test_without_a_week_the_page_opens_this_week_on_the_entries_clock(client, owner, monkeypatch):  # noqa: F811
    monkeypatch.setattr(dashboard, "local_today", lambda: date(2026, 12, 14))
    signed_in(client)

    body = client.get(TIME).json()

    assert (body["week"], body["today"]) == (NEXT_WEEK, NEXT_WEEK)


@pytest.mark.parametrize("week", ["soon", "2026-13-40", "0001-01-01", "9999-12-31"])
def test_a_week_that_cannot_be_shown_is_refused(client, owner, week):  # noqa: F811
    signed_in(client)

    assert client.get(TIME, params={"week": week}).status_code == 422


def test_only_the_chosen_week_is_sent_oldest_first(client, owner, member, task):  # noqa: F811
    later = uploaded(client, member, task)
    earlier = uploaded(
        client, member, task, client_id=OTHER_CLIENT_ID, started_at="2026-12-07T04:00:00Z", stopped_at="2026-12-07T05:00:00Z"
    )
    signed_in(client)

    assert [e["id"] for e in page(client)["entries"]] == [earlier["id"], later["id"]]
    assert page(client, "2026-11-30")["entries"] == []
    assert page(client, NEXT_WEEK)["entries"] == []


def test_an_entry_crossing_midnight_counts_on_both_days(client, owner, member, task):  # noqa: F811
    # 23:30 on Tuesday to 01:30 on Wednesday in Tashkent.
    uploaded(client, member, task, started_at="2026-12-08T18:30:00Z", stopped_at="2026-12-08T20:30:00Z")
    signed_in(client)

    [entry] = page(client)["entries"]

    assert (entry["start"], entry["stop"]) == ("2026-12-08T23:30:00", "2026-12-09T01:30:00")
    assert entry["days"] == [{"date": "2026-12-08", "seconds": 1800}, {"date": "2026-12-09", "seconds": 5400}]


def test_an_entry_crossing_into_monday_shows_in_both_weeks_and_counts_once(client, owner, member, task):  # noqa: F811
    # 23:00 on Sunday to 01:30 on Monday in Tashkent.
    uploaded(client, member, task, started_at="2026-12-13T18:00:00Z", stopped_at="2026-12-13T20:30:00Z")
    signed_in(client)

    [before], [after] = page(client)["entries"], page(client, NEXT_WEEK)["entries"]

    assert before["id"] == after["id"]
    assert before["seconds"] == after["seconds"] == 9000
    assert before["days"] == [{"date": "2026-12-13", "seconds": 3600}]
    assert after["days"] == [{"date": "2026-12-14", "seconds": 5400}]


def test_an_entry_that_touches_midnight_on_monday_is_in_one_week(client, owner, member, task):  # noqa: F811
    # Monday 00:00 in Tashkent is Sunday 19:00 UTC.
    ends = uploaded(client, member, task, started_at="2026-12-13T18:00:00Z", stopped_at="2026-12-13T19:00:00Z")
    starts = uploaded(
        client, member, task, client_id=OTHER_CLIENT_ID, started_at="2026-12-13T19:00:00Z", stopped_at="2026-12-13T20:00:00Z"
    )
    signed_in(client)

    assert [e["id"] for e in page(client)["entries"]] == [ends["id"]]
    assert [e["id"] for e in page(client, NEXT_WEEK)["entries"]] == [starts["id"]]


# Who sees what


def test_the_owner_sees_everyone_and_a_member_themselves(client, owner, member, task):  # noqa: F811
    uploaded(client, owner, task)
    own = uploaded(client, member, task, client_id=OTHER_CLIENT_ID)

    signed_in(client)
    everyone = page(client)
    as_member(client)
    mine = page(client)

    assert {e["person"] for e in everyone["entries"]} == {OWNER["email"], MEMBER["email"]}
    assert [p["name"] for p in everyone["people"]] == [OWNER["email"], MEMBER["email"]]
    assert everyone["me"]["role"] == "owner"
    assert [e["id"] for e in mine["entries"]] == [own["id"]]
    assert mine["people"] == []
    assert OWNER["email"] not in str(mine)


def test_a_removed_person_keeps_their_time_and_their_place_in_the_filter(client, owner, member, task):  # noqa: F811
    uploaded(client, member, task)
    client.delete(f"/api/members/{member_id(client, owner)}", headers=owner)
    signed_in(client)

    body = page(client)

    assert body["entries"][0]["person"] == f"{MEMBER['email']} (removed)"
    assert body["people"][1]["name"] == f"{MEMBER['email']} (removed)"


def test_another_organization_sees_and_changes_nothing(client, owner, member, task, other_owner):  # noqa: F811
    entry = uploaded(client, member, task)
    client.patch(path(entry).replace(TIME, "/api/time-entries"), json={"reason": REASON}, headers=member)
    as_other_owner(client)

    body = page(client)

    assert (body["entries"], body["changes"]) == ([], [])
    for method in WRITES:
        assert write(client, method, path(entry), reason=REASON).status_code == 404
    assert list_entries(client, owner) == [entry]


def test_a_member_cannot_change_someone_elses_time(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, owner, task)
    as_member(client)

    for method in WRITES:
        assert write(client, method, path(entry), reason=REASON).status_code == 404
    assert list_entries(client, owner) == [entry]


# Edits: typed on the entries' clock, stored as UTC


def test_a_member_edits_their_time_on_the_clock_the_page_shows(client, member, task):  # noqa: F811
    entry = uploaded(client, member, task)
    as_member(client)

    response = write(
        client, "PATCH", path(entry), start="2026-12-08T13:15", stop="2026-12-08T16:45", reason=f"  {REASON} "
    )

    assert response.status_code == 200, response.text
    [saved] = list_entries(client, member)
    assert (saved["started_at"], saved["stopped_at"]) == ("2026-12-08T08:15:00Z", "2026-12-08T11:45:00Z")
    [shown] = page(client)["entries"]
    assert (shown["start"], shown["stop"]) == ("2026-12-08T13:15:00", "2026-12-08T16:45:00")


def test_an_edit_leaves_out_what_did_not_change(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, member, task, started_at="2026-12-08T09:00:42Z")
    signed_in(client)

    assert write(client, "PATCH", path(entry), stop="2026-12-08T15:00", reason=REASON).status_code == 200

    [saved] = list_entries(client, member)
    assert (saved["started_at"], saved["stopped_at"]) == ("2026-12-08T09:00:42Z", "2026-12-08T10:00:00Z")


def test_an_edit_can_cross_midnight_and_the_week(client, member, task):  # noqa: F811
    entry = uploaded(client, member, task)
    as_member(client)

    body = {"start": "2026-12-13T23:00", "stop": "2026-12-14T01:00", "reason": REASON}
    assert write(client, "PATCH", path(entry), **body).status_code == 200

    [saved] = list_entries(client, member)
    assert (saved["started_at"], saved["stopped_at"]) == ("2026-12-13T18:00:00Z", "2026-12-13T20:00:00Z")
    assert page(client)["entries"][0]["days"] == [{"date": "2026-12-13", "seconds": 3600}]
    assert page(client, NEXT_WEEK)["entries"][0]["days"] == [{"date": "2026-12-14", "seconds": 3600}]


@pytest.mark.parametrize(
    "body",
    [
        {"stop": "2026-12-08T15:00"},
        {"stop": "2026-12-08T15:00", "reason": "   "},
        {"stop": "2026-12-08T15:00", "reason": "x" * 501},
        {"stop": "2026-12-08T14:00", "reason": REASON},
        {"stop": "2026-12-08T15:00Z", "reason": REASON},
        {"start": "0001-01-01T00:00", "reason": REASON},
        {"stop": "later", "reason": REASON},
    ],
    ids=["no reason", "blank reason", "long reason", "stop at start", "own timezone", "far away", "no time"],
)
def test_a_bad_edit_is_refused(client, member, task, body):  # noqa: F811
    entry = uploaded(client, member, task)
    as_member(client)

    assert write(client, "PATCH", path(entry), **body).status_code == 422
    assert list_entries(client, member) == [entry]


# Deletes


def test_a_delete_needs_a_reason_and_takes_the_entry_away(client, member, task):  # noqa: F811
    entry = uploaded(client, member, task)
    as_member(client)

    assert write(client, "DELETE", path(entry)).status_code == 422
    assert write(client, "DELETE", path(entry), reason=" ").status_code == 422
    assert list_entries(client, member) == [entry]
    assert write(client, "DELETE", path(entry), reason=REASON).status_code == 204
    assert list_entries(client, member) == []
    assert page(client)["entries"] == []


# History


def test_the_history_shows_who_changed_what_and_why(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, member, task)
    signed_in(client)
    write(client, "PATCH", path(entry), stop="2026-12-08T15:00", reason=REASON)
    write(client, "DELETE", path(entry), reason="Wrong task")

    deleted, edited = page(client)["changes"]

    shared = {
        "user_id": user_id(client, member), "person": MEMBER["email"], "changed_by": OWNER["email"],
        "project": "Website", "task": "Design", "old_start": "2026-12-08T14:00:00",
    }
    assert {key: edited[key] for key in shared} == shared
    assert {key: deleted[key] for key in shared} == shared
    assert (edited["action"], edited["old_stop"], edited["reason"]) == ("edit", "2026-12-08T15:30:00", REASON)
    assert (edited["new_start"], edited["new_stop"]) == ("2026-12-08T14:00:00", "2026-12-08T15:00:00")
    assert (deleted["action"], deleted["old_stop"], deleted["reason"]) == ("delete", "2026-12-08T15:00:00", "Wrong task")
    assert deleted["new_start"] is None and deleted["new_stop"] is None


def test_the_history_follows_the_week_of_the_time_not_of_the_edit(client, member, task):  # noqa: F811
    entry = uploaded(client, member, task)
    as_member(client)
    body = {"start": "2026-12-15T10:00", "stop": "2026-12-15T11:00", "reason": REASON}
    assert write(client, "PATCH", path(entry), **body).status_code == 200

    # Moved time shows in the week it left and the week it went to, and nowhere else.
    assert [c["reason"] for c in page(client)["changes"]] == [REASON]
    assert [c["reason"] for c in page(client, NEXT_WEEK)["changes"]] == [REASON]
    assert page(client, "2026-11-30")["changes"] == []
    assert page(client, "2026-12-21")["changes"] == []


def test_a_member_sees_only_the_history_of_their_own_time(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, owner, task)
    signed_in(client)
    write(client, "DELETE", path(entry), reason="Private")

    as_member(client)

    assert page(client)["changes"] == []
