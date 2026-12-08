"""Tests for the dashboard review fixes: hours split at midnight, Origin check, change history, removed people, theme."""

from test_auth import MEMBER, OWNER
from test_dashboard import THIRD_CLIENT_ID, WEEK, post, signed_in, words

# The fixtures are imported so pytest finds them in this module too.
from test_members import member_id
from test_projects import member, other_owner, owner  # noqa: F401
from test_time_entries import OTHER_CLIENT_ID, REASON, task, uploaded  # noqa: F401


def test_an_entry_over_midnight_counts_on_both_days(client, owner, member, task):  # noqa: F811
    uploaded(client, member, task, started_at="2026-12-08T22:00:00Z", stopped_at="2026-12-09T02:00:00Z")
    signed_in(client)

    page = words(client.get(f"/?start={WEEK}"))

    assert f"{MEMBER['email']} 0:00 2:00 2:00 0:00 0:00 0:00 0:00 4:00" in page


def test_an_entry_that_started_before_the_week_counts_its_part_inside(client, owner, member, task):  # noqa: F811
    uploaded(client, member, task, started_at="2026-12-06T23:00:00Z", stopped_at="2026-12-07T01:30:00Z")
    signed_in(client)

    page = words(client.get(f"/?start={WEEK}"))

    assert f"{MEMBER['email']} 1:30 0:00 0:00 0:00 0:00 0:00 0:00 1:30" in page


def test_an_entry_that_runs_past_the_week_counts_only_its_part_inside(client, owner, member, task):  # noqa: F811
    uploaded(client, member, task, started_at="2026-12-13T23:00:00Z", stopped_at="2026-12-14T03:00:00Z")
    signed_in(client)

    page = words(client.get(f"/?start={WEEK}"))

    assert f"{MEMBER['email']} 0:00 0:00 0:00 0:00 0:00 0:00 1:00 1:00" in page


def test_a_form_post_from_another_origin_is_refused(client, owner):  # noqa: F811
    signed_in(client)

    response = client.post("/projects", data={"name": "Evil"}, headers={"Origin": "http://evil.example"}, follow_redirects=False)

    assert response.status_code == 403
    assert "Evil" not in client.get("/projects").text


def test_a_form_post_from_another_port_on_the_same_host_is_refused(client, owner):  # noqa: F811
    signed_in(client)

    response = client.post(
        "/projects", data={"name": "Evil"}, headers={"Origin": "http://testserver:9000"}, follow_redirects=False
    )

    assert response.status_code == 403


def test_a_form_post_from_the_dashboard_itself_works(client, owner):  # noqa: F811
    signed_in(client)

    response = client.post("/projects", data={"name": "Website"}, headers={"Origin": "http://testserver"}, follow_redirects=False)

    assert response.status_code == 303


def test_login_from_another_origin_is_refused(client, owner):  # noqa: F811
    form = {"email": OWNER["email"], "password": OWNER["password"]}

    response = client.post("/login", data=form, headers={"Origin": "http://evil.example"}, follow_redirects=False)

    assert response.status_code == 403


def test_dashboard_edit_needs_a_reason(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, member, task)
    signed_in(client)
    form = {"started_at": "2026-12-08T09:00:00", "stopped_at": "2026-12-08T20:00:00", "timezone": "UTC"}

    response = post(client, f"/entries/{entry['id']}?start={WEEK}", **form)

    assert response.status_code == 422


def test_hours_page_shows_the_change_history_with_reasons(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, member, task)
    signed_in(client, MEMBER["email"], MEMBER["password"])
    form = {"started_at": "2026-12-08T09:00:00", "stopped_at": "2026-12-08T20:30:00", "timezone": "UTC", "reason": REASON}
    assert post(client, f"/entries/{entry['id']}?start={WEEK}", **form).status_code == 303
    signed_in(client)

    page = words(client.get(f"/?start={WEEK}"))

    assert "Changes" in page
    assert REASON in page
    assert "10:30" in page and "20:30" in page


def test_hours_page_marks_a_removed_person(client, owner, member, task):  # noqa: F811
    uploaded(client, member, task)
    assert client.delete(f"/api/members/{member_id(client, owner)}", headers=owner).status_code == 204
    signed_in(client)

    page = words(client.get(f"/?start={WEEK}"))

    assert f"{MEMBER['email']} (removed) 0:00 1:30" in page


def test_pages_use_the_humblebee_theme_and_local_fonts(client):
    page = client.get("/login").text

    assert "--primary: #ffb902" in page
    assert "--bg: #111111" in page
    for font in ("manrope.woff2", "ibm-plex-mono-400.woff2"):
        assert f"/static/fonts/{font}" in page
        response = client.get(f"/static/fonts/{font}")
        assert response.status_code == 200
        assert response.content[:4] == b"wOF2"


def test_pages_show_the_hivetime_logo(client):
    page = client.get("/login").text

    assert 'rel="icon" href="/static/logo-64.png"' in page
    assert '<img src="/static/logo-64.png"' in page
    logo = client.get("/static/logo-64.png")
    assert logo.status_code == 200
    assert logo.content[:8] == b"\x89PNG\r\n\x1a\n"
