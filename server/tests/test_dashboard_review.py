"""Tests for the dashboard review fixes: Origin check, theme and logo."""

from test_auth import OWNER
from test_dashboard import signed_in

# The fixtures are imported so pytest finds them in this module too.
from test_projects import owner  # noqa: F401


def test_a_form_post_from_another_origin_is_refused(client, owner):  # noqa: F811
    signed_in(client)

    response = client.post("/logout", headers={"Origin": "http://evil.example"}, follow_redirects=False)

    assert response.status_code == 403
    assert client.get("/dashboard/data", follow_redirects=False).status_code == 200


def test_a_form_post_from_another_port_on_the_same_host_is_refused(client, owner):  # noqa: F811
    signed_in(client)

    response = client.post("/logout", headers={"Origin": "http://testserver:9000"}, follow_redirects=False)

    assert response.status_code == 403


def test_a_form_post_from_the_dashboard_itself_works(client, owner):  # noqa: F811
    signed_in(client)

    response = client.post("/logout", headers={"Origin": "http://testserver"}, follow_redirects=False)

    assert response.status_code == 303


def test_login_from_another_origin_is_refused(client, owner):  # noqa: F811
    form = {"email": OWNER["email"], "password": OWNER["password"]}

    response = client.post("/login", data=form, headers={"Origin": "http://evil.example"}, follow_redirects=False)

    assert response.status_code == 403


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
