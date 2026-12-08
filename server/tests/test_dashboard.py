"""Tests for the dashboard: login, projects and tasks for an Owner, hours per member per day, edit and delete of time entries."""

import re
from datetime import UTC, datetime, timedelta

import pytest
from test_auth import MEMBER, OWNER, bearer

# The fixtures are imported so pytest finds them in this module too.
from test_projects import create_project, create_task, list_projects, member, other_owner, owner, project_id  # noqa: F401
from test_time_entries import OTHER_CLIENT_ID, list_entries, task, uploaded  # noqa: F401

# A Monday. START and STOP of test_time_entries (09:00 to 10:30 UTC) fall on its Tuesday.
WEEK = "2026-12-07"
THIRD_CLIENT_ID = "9a3b6c1d-2e4f-4a5b-8c7d-3e2f1a0b9c88"
ZED = "zed@example.com"


def sign_in(client, email=OWNER["email"], password=OWNER["password"]):
    return client.post("/login", data={"email": email, "password": password}, follow_redirects=False)


def signed_in(client, email=OWNER["email"], password=OWNER["password"]):
    response = sign_in(client, email, password)
    assert response.status_code == 303, response.text
    return response


def post(client, path, **form):
    return client.post(path, data=form, follow_redirects=False)


def words(response):
    """Read a page as plain text, so a table row reads as one line.

    Args:
        response: The response carrying the page.

    Returns:
        The page with tags dropped and whitespace collapsed.
    """
    assert response.status_code == 200, response.text
    return " ".join(re.sub(r"<[^>]+>", " ", response.text).split())


def edit(client, entry, started_at, stopped_at, timezone="UTC"):
    form = {"started_at": started_at, "stopped_at": stopped_at, "timezone": timezone, "reason": "Forgot to stop"}
    return post(client, f"/entries/{entry['id']}?start={WEEK}", **form)


def delete(client, entry):
    return post(client, f"/entries/{entry['id']}/delete?start={WEEK}", reason="Tracked by mistake")


# Login


def test_login_page_shows_the_form(client):
    response = client.get("/login")

    assert response.status_code == 200
    assert 'name="email"' in response.text
    assert 'name="password"' in response.text


def test_pages_load_htmx_from_the_server_itself(client):
    page = client.get("/login").text
    script = client.get("/static/htmx.min.js")

    assert 'src="/static/htmx.min.js"' in page
    assert "hx-boost" in page
    assert script.status_code == 200
    assert "htmx" in script.text


def test_login_sets_a_cookie_that_scripts_cannot_read(client, owner):  # noqa: F811
    response = sign_in(client)

    assert response.status_code == 303
    assert response.headers["location"] == "/dashboard"
    cookie = response.headers["set-cookie"].lower()
    assert cookie.startswith("token=")
    assert "httponly" in cookie
    assert "samesite=lax" in cookie


def test_login_opens_the_hours_page(client, owner):  # noqa: F811
    signed_in(client)

    assert OWNER["email"] in words(client.get("/"))


def test_login_ignores_case_and_spaces_around_the_email(client, owner):  # noqa: F811
    response = sign_in(client, email=" Ada@Example.com ")

    assert response.status_code == 303


@pytest.mark.parametrize(("email", "password"), [(OWNER["email"], "wrong horse"), ("nobody", OWNER["password"])])
def test_login_with_wrong_credentials_shows_an_error(client, owner, email, password):  # noqa: F811
    response = sign_in(client, email, password)

    assert response.status_code == 401
    assert "Invalid email or password" in response.text
    assert "set-cookie" not in response.headers


@pytest.mark.parametrize(
    ("method", "path"),
    [
        ("GET", "/"),
        ("GET", "/projects"),
        ("POST", "/projects"),
        ("POST", "/projects/1"),
        ("POST", "/projects/1/tasks"),
        ("POST", "/tasks/1"),
        ("POST", "/entries/1"),
        ("POST", "/entries/1/delete"),
    ],
)
def test_a_visitor_without_a_login_is_sent_to_the_login_page(client, method, path):
    response = client.request(method, path, follow_redirects=False)

    assert response.status_code == 303
    assert response.headers["location"] == "/login"


def test_logout_ends_the_login_on_the_server(client, owner):  # noqa: F811
    signed_in(client)
    token = client.cookies["token"]

    response = client.post("/logout", follow_redirects=False)

    assert response.status_code == 303
    assert response.headers["location"] == "/login"
    assert "token" not in client.cookies
    # A copy of the cookie must stop working too.
    client.cookies.set("token", token)
    assert client.get("/", follow_redirects=False).status_code == 303
    assert client.get("/api/auth/me", headers=bearer(token)).status_code == 401


def test_logout_keeps_the_other_logins_of_the_user(client, owner):  # noqa: F811
    signed_in(client)

    client.post("/logout", follow_redirects=False)

    assert client.get("/api/auth/me", headers=owner).status_code == 200


# Projects and tasks


def test_owner_creates_a_project(client, owner):  # noqa: F811
    signed_in(client)

    response = post(client, "/projects", name="  Website ")

    assert response.status_code == 303
    assert response.headers["location"] == "/projects"
    assert [project["name"] for project in list_projects(client, owner)] == ["Website"]
    assert 'value="Website"' in client.get("/projects").text


def test_create_project_rejects_a_blank_name(client, owner):  # noqa: F811
    signed_in(client)

    response = post(client, "/projects", name="   ")

    assert response.status_code == 422
    assert list_projects(client, owner) == []


def test_owner_adds_a_task_to_a_project(client, owner):  # noqa: F811
    project = project_id(client, owner)
    signed_in(client)

    response = post(client, f"/projects/{project}/tasks", name="Design")

    assert response.status_code == 303
    assert [added["name"] for added in list_projects(client, owner)[0]["tasks"]] == ["Design"]
    assert 'value="Design"' in client.get("/projects").text


def test_owner_renames_a_project(client, owner):  # noqa: F811
    project = project_id(client, owner)
    signed_in(client)

    response = post(client, f"/projects/{project}", name="Shop")

    assert response.status_code == 303
    assert list_projects(client, owner)[0]["name"] == "Shop"


def test_owner_archives_and_restores_a_project(client, owner):  # noqa: F811
    project = project_id(client, owner)
    signed_in(client)

    assert post(client, f"/projects/{project}", archived="true").status_code == 303
    assert list_projects(client, owner)[0]["archived"] is True
    assert "Restore" in client.get("/projects").text

    assert post(client, f"/projects/{project}", archived="false").status_code == 303
    assert list_projects(client, owner)[0]["archived"] is False
    assert "Restore" not in client.get("/projects").text


def test_owner_renames_a_task(client, owner, task):  # noqa: F811
    signed_in(client)

    response = post(client, f"/tasks/{task}", name="Build")

    assert response.status_code == 303
    assert list_projects(client, owner)[0]["tasks"][0]["name"] == "Build"


def test_owner_archives_and_restores_a_task(client, owner, task):  # noqa: F811
    signed_in(client)

    assert post(client, f"/tasks/{task}", archived="true").status_code == 303
    assert list_projects(client, owner)[0]["tasks"][0]["archived"] is True

    assert post(client, f"/tasks/{task}", archived="false").status_code == 303
    assert list_projects(client, owner)[0]["tasks"][0]["archived"] is False


def test_project_and_task_names_are_escaped(client, owner):  # noqa: F811
    project = create_project(client, owner, name="<b>Bold</b>").json()["id"]
    create_task(client, owner, project, name="<i>Slanted</i>")
    signed_in(client)

    page = client.get("/projects").text

    assert "<b>Bold</b>" not in page
    assert "&lt;b&gt;Bold&lt;/b&gt;" in page
    assert "<i>Slanted</i>" not in page


def test_member_cannot_manage_projects(client, owner, member):  # noqa: F811
    project = project_id(client, owner)
    signed_in(client, **MEMBER)

    assert client.get("/projects").status_code == 403
    assert post(client, "/projects", name="Mine").status_code == 403
    assert post(client, f"/projects/{project}", name="Mine").status_code == 403
    assert post(client, f"/projects/{project}/tasks", name="Mine").status_code == 403
    assert [(p["name"], p["tasks"]) for p in list_projects(client, owner)] == [("Website", [])]


def test_only_an_owner_gets_the_link_to_projects(client, owner, member):  # noqa: F811
    signed_in(client)
    assert 'href="/projects"' in client.get("/").text

    signed_in(client, **MEMBER)
    assert 'href="/projects"' not in client.get("/").text


def test_owner_cannot_change_a_project_of_another_organization(client, owner, other_owner):  # noqa: F811
    project = project_id(client, other_owner)
    signed_in(client)

    renamed = post(client, f"/projects/{project}", name="Taken")
    added = post(client, f"/projects/{project}/tasks", name="Taken")

    assert renamed.status_code == 404
    assert "Project not found" in renamed.text
    assert added.status_code == 404
    assert [(p["name"], p["tasks"]) for p in list_projects(client, other_owner)] == [("Website", [])]


def test_owner_cannot_change_a_task_of_another_organization(client, owner, other_owner):  # noqa: F811
    project = project_id(client, other_owner)
    other_task = create_task(client, other_owner, project).json()["id"]
    signed_in(client)

    response = post(client, f"/tasks/{other_task}", name="Taken")

    assert response.status_code == 404
    assert "Task not found" in response.text
    assert list_projects(client, other_owner)[0]["tasks"][0]["name"] == "Design"


# Hours per member per day


def test_owner_sees_hours_per_member_per_day(client, owner, member, task):  # noqa: F811
    uploaded(client, member, task)
    uploaded(
        client, member, task, client_id=OTHER_CLIENT_ID, started_at="2026-12-08T13:00:00Z", stopped_at="2026-12-08T13:45:00Z"
    )
    uploaded(
        client, member, task, client_id=THIRD_CLIENT_ID, started_at="2026-12-09T09:00:00Z", stopped_at="2026-12-09T09:20:00Z"
    )
    uploaded(client, owner, task, started_at="2026-12-08T12:00:00Z", stopped_at="2026-12-08T14:00:00Z")
    signed_in(client)

    page = words(client.get(f"/?start={WEEK}"))

    assert "Mon 07 Tue 08 Wed 09 Thu 10 Fri 11 Sat 12 Sun 13" in page
    assert f"{MEMBER['email']} 0:00 2:15 0:20 0:00 0:00 0:00 0:00 2:35" in page
    assert f"{OWNER['email']} 0:00 2:00 0:00 0:00 0:00 0:00 0:00 2:00" in page


def test_hours_page_names_the_project_and_task_of_each_entry(client, owner, member, task):  # noqa: F811
    uploaded(client, member, task)
    signed_in(client)

    page = words(client.get(f"/?start={WEEK}"))

    assert "Website" in page
    assert "Design" in page


def test_hours_page_leaves_out_entries_outside_the_week(client, owner, member, task):  # noqa: F811
    uploaded(client, member, task)
    signed_in(client)

    assert MEMBER["email"] not in words(client.get("/?start=2026-11-30"))
    assert MEMBER["email"] not in words(client.get("/?start=2026-12-09"))


def test_hours_page_opens_on_the_last_seven_days(client, owner, member, task):  # noqa: F811
    now = datetime.now(UTC).replace(microsecond=0)
    uploaded(
        client,
        member,
        task,
        started_at=(now - timedelta(minutes=40)).isoformat(),
        stopped_at=(now - timedelta(minutes=10)).isoformat(),
    )
    uploaded(
        client,
        member,
        task,
        client_id=OTHER_CLIENT_ID,
        started_at=(now - timedelta(days=10, hours=2)).isoformat(),
        stopped_at=(now - timedelta(days=10)).isoformat(),
    )
    signed_in(client)

    page = words(client.get("/"))

    # The entry of ten days ago would make the total 2:30.
    assert re.search(rf"{MEMBER['email']}( 0:[03]0){{7}} 0:30", page)


def test_hours_page_links_to_the_weeks_before_and_after(client, owner):  # noqa: F811
    signed_in(client)

    page = client.get(f"/?start={WEEK}").text

    assert 'href="/?start=2026-11-30"' in page
    assert 'href="/?start=2026-12-14"' in page


def test_days_and_times_follow_the_timezone_of_the_viewer(client, owner, member, task):  # noqa: F811
    uploaded(client, member, task, started_at="2026-12-08T20:00:00Z", stopped_at="2026-12-08T21:00:00Z")
    signed_in(client)

    in_utc = client.get(f"/?start={WEEK}")
    # The browser stores its timezone in this cookie.
    client.cookies.set("tz", "Asia/Tashkent")
    in_tashkent = client.get(f"/?start={WEEK}")

    assert f"{MEMBER['email']} 0:00 1:00 0:00" in words(in_utc)
    assert 'value="2026-12-08T20:00:00"' in in_utc.text
    # 20:00 UTC on Tuesday is 01:00 on Wednesday in Tashkent.
    assert f"{MEMBER['email']} 0:00 0:00 1:00" in words(in_tashkent)
    assert 'value="2026-12-09T01:00:00"' in in_tashkent.text
    assert "Asia/Tashkent" in words(in_tashkent)


@pytest.mark.parametrize("timezone", ["Nowhere/City", "../../etc/passwd"])
def test_an_unknown_timezone_falls_back_to_utc(client, owner, member, task, timezone):  # noqa: F811
    uploaded(client, member, task)
    signed_in(client)
    client.cookies.set("tz", timezone)

    response = client.get(f"/?start={WEEK}")

    assert response.status_code == 200
    assert 'value="2026-12-08T09:00:00"' in response.text
    assert "UTC" in words(response)


def test_member_sees_only_their_own_hours(client, owner, member, task):  # noqa: F811
    uploaded(client, member, task)
    uploaded(client, owner, task)
    signed_in(client, **MEMBER)

    page = words(client.get(f"/?start={WEEK}"))

    assert f"{MEMBER['email']} 0:00 1:30" in page
    assert OWNER["email"] not in page


def test_owner_does_not_see_hours_of_another_organization(client, owner, other_owner):  # noqa: F811
    other_task = create_task(client, other_owner, project_id(client, other_owner)).json()["id"]
    uploaded(client, other_owner, other_task)
    signed_in(client)

    assert ZED not in words(client.get(f"/?start={WEEK}"))


# Edit and delete time entries


def test_owner_edits_the_times_of_a_members_entry(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, member, task)
    signed_in(client)

    # A browser leaves the seconds out when they are zero.
    response = edit(client, entry, "2026-12-08T09:15:30", "2026-12-08T10:00")

    assert response.status_code == 303
    assert response.headers["location"] == f"/?start={WEEK}"
    assert list_entries(client, owner) == [
        {**entry, "started_at": "2026-12-08T09:15:30Z", "stopped_at": "2026-12-08T10:00:00Z"}
    ]


def test_edit_form_names_the_timezone_of_its_times(client, owner, member, task):  # noqa: F811
    uploaded(client, member, task)
    signed_in(client)
    client.cookies.set("tz", "Asia/Tashkent")

    page = client.get(f"/?start={WEEK}").text

    assert 'name="timezone" value="Asia/Tashkent"' in page


def test_edit_reads_the_times_in_the_timezone_the_page_showed_them_in(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, member, task)
    signed_in(client)
    # The cookie can change after the page was drawn. Reading the times in the new timezone would shift them.
    client.cookies.set("tz", "America/New_York")

    response = edit(client, entry, "2026-12-08T14:15:00", "2026-12-08T15:30:00", timezone="Asia/Tashkent")

    assert response.status_code == 303
    assert list_entries(client, owner) == [{**entry, "started_at": "2026-12-08T09:15:00Z"}]


def test_edit_needs_the_timezone_of_its_times(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, member, task)
    signed_in(client)

    response = post(client, f"/entries/{entry['id']}", started_at="2026-12-08T09:15:00", stopped_at="2026-12-08T10:00:00")

    assert response.status_code == 422
    assert list_entries(client, owner) == [entry]


def test_member_edits_their_own_entry(client, member, task):  # noqa: F811
    entry = uploaded(client, member, task)
    signed_in(client, **MEMBER)

    response = edit(client, entry, "2026-12-08T09:00:00", "2026-12-08T10:00:00")

    assert response.status_code == 303
    assert list_entries(client, member) == [{**entry, "stopped_at": "2026-12-08T10:00:00Z"}]


def test_edit_rejects_a_stop_that_is_not_after_the_start(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, member, task)
    signed_in(client)

    response = edit(client, entry, "2026-12-08T11:00:00", "2026-12-08T10:30:00")

    assert response.status_code == 422
    assert "A time entry must stop after it starts" in response.text
    assert list_entries(client, owner) == [entry]


def test_an_error_page_stays_out_of_the_address_bar(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, member, task)
    signed_in(client)

    response = edit(client, entry, "2026-12-08T11:00:00", "2026-12-08T10:30:00")

    # htmx would otherwise show the address of the form, where a reload answers 405.
    assert response.headers["hx-push-url"] == "false"


def test_member_cannot_edit_the_entry_of_someone_else(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, owner, task)
    signed_in(client, **MEMBER)

    response = edit(client, entry, "2026-12-08T09:15:00", "2026-12-08T10:00:00")

    assert response.status_code == 404
    assert "Time entry not found" in response.text
    assert list_entries(client, owner) == [entry]


def test_owner_cannot_edit_an_entry_of_another_organization(client, member, task, other_owner):  # noqa: F811
    entry = uploaded(client, member, task)
    signed_in(client, ZED)

    response = edit(client, entry, "2026-12-08T09:15:00", "2026-12-08T10:00:00")

    assert response.status_code == 404
    assert list_entries(client, member) == [entry]


def test_owner_deletes_a_members_entry(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, member, task)
    signed_in(client)

    response = delete(client, entry)

    assert response.status_code == 303
    assert response.headers["location"] == f"/?start={WEEK}"
    assert list_entries(client, owner) == []


def test_delete_asks_before_it_deletes(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, member, task)
    signed_in(client)

    page = client.get(f"/?start={WEEK}").text

    assert f'action="/entries/{entry["id"]}/delete?start={WEEK}" hx-confirm=' in page


def test_member_cannot_delete_the_entry_of_someone_else(client, owner, member, task):  # noqa: F811
    entry = uploaded(client, owner, task)
    signed_in(client, **MEMBER)

    response = delete(client, entry)

    assert response.status_code == 404
    assert "Time entry not found" in response.text
    assert list_entries(client, owner) == [entry]


def test_owner_cannot_delete_an_entry_of_another_organization(client, member, task, other_owner):  # noqa: F811
    entry = uploaded(client, member, task)
    signed_in(client, ZED)

    response = delete(client, entry)

    assert response.status_code == 404
    assert list_entries(client, member) == [entry]
