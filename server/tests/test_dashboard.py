"""Tests for login, logout and the pages around the Dashboard."""

import pytest
from test_auth import OWNER, bearer

# The fixtures are imported so pytest finds them in this module too.
from test_projects import owner  # noqa: F401


def sign_in(client, email=OWNER["email"], password=OWNER["password"]):
    return client.post("/login", data={"email": email, "password": password}, follow_redirects=False)


def signed_in(client, email=OWNER["email"], password=OWNER["password"]):
    response = sign_in(client, email, password)
    assert response.status_code == 303, response.text
    return response


# Login


def test_login_page_shows_the_form(client):
    response = client.get("/login")

    assert response.status_code == 200
    assert 'name="email"' in response.text
    assert 'name="password"' in response.text


def test_login_sets_a_cookie_that_scripts_cannot_read(client, owner):  # noqa: F811
    response = sign_in(client)

    assert response.status_code == 303
    assert response.headers["location"] == "/dashboard"
    cookie = response.headers["set-cookie"].lower()
    assert cookie.startswith("token=")
    assert "httponly" in cookie
    assert "samesite=lax" in cookie


def test_login_ignores_case_and_spaces_around_the_email(client, owner):  # noqa: F811
    response = sign_in(client, email=" Ada@Example.com ")

    assert response.status_code == 303


@pytest.mark.parametrize(("email", "password"), [(OWNER["email"], "wrong horse"), ("nobody", OWNER["password"])])
def test_login_with_wrong_credentials_shows_an_error(client, owner, email, password):  # noqa: F811
    response = sign_in(client, email, password)

    assert response.status_code == 401
    assert "Invalid email or password" in response.text
    assert "set-cookie" not in response.headers


@pytest.mark.parametrize("path", ["/dashboard", "/dashboard/data"])
def test_a_visitor_without_a_login_is_sent_to_the_login_page(client, path):
    response = client.get(path, follow_redirects=False)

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
    assert client.get("/dashboard/data", follow_redirects=False).headers["location"] == "/login"
    assert client.get("/api/auth/me", headers=bearer(token)).status_code == 401


def test_logout_keeps_the_other_logins_of_the_user(client, owner):  # noqa: F811
    signed_in(client)

    client.post("/logout", follow_redirects=False)

    assert client.get("/api/auth/me", headers=owner).status_code == 200


# The old Jinja2 pages (Q150)


def test_the_root_opens_the_dashboard(client):
    response = client.get("/", follow_redirects=False)

    assert response.status_code == 303
    assert response.headers["location"] == "/dashboard"


@pytest.mark.parametrize(
    ("method", "path"),
    [
        ("GET", "/projects"),
        ("POST", "/projects"),
        ("POST", "/projects/1"),
        ("POST", "/projects/1/tasks"),
        ("POST", "/tasks/1"),
        ("POST", "/entries/1"),
        ("POST", "/entries/1/delete"),
        ("GET", "/screenshots"),
        ("POST", "/screenshots/1/delete"),
    ],
)
def test_the_old_hours_and_projects_pages_are_gone(client, owner, method, path):  # noqa: F811
    signed_in(client)

    response = client.request(method, path, follow_redirects=False)

    assert response.status_code == 404


def test_the_login_page_loads_no_htmx(client):
    assert "htmx" not in client.get("/login").text
