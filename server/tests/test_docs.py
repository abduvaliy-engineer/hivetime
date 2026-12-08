"""Tests for the API docs and the OpenAPI contract."""


def test_docs_page_is_served_under_the_hivetime_name(client):
    response = client.get("/docs")

    assert response.status_code == 200
    assert "hivetime" in response.text


def test_openapi_spec_lists_health(client):
    spec = client.get("/openapi.json").json()

    assert "/health" in spec["paths"]


def test_openapi_spec_lists_the_auth_paths(client):
    spec = client.get("/openapi.json").json()

    assert {"/api/auth/login", "/api/auth/me", "/api/members"} <= set(spec["paths"])


def test_openapi_spec_lists_the_project_and_task_paths(client):
    spec = client.get("/openapi.json").json()

    assert {
        "/api/projects",
        "/api/projects/{project_id}",
        "/api/projects/{project_id}/tasks",
        "/api/tasks/{task_id}",
    } <= set(spec["paths"])


def test_openapi_spec_lists_the_time_entry_paths(client):
    spec = client.get("/openapi.json").json()

    assert {"/api/time-entries", "/api/time-entries/{entry_id}"} <= set(spec["paths"])


def test_openapi_spec_lists_the_screenshot_paths(client):
    spec = client.get("/openapi.json").json()

    assert {"/api/screenshots", "/api/screenshots/{shot_id}", "/api/screenshots/{shot_id}/image"} <= set(spec["paths"])


def test_openapi_spec_leaves_out_the_dashboard_pages(client):
    spec = client.get("/openapi.json").json()

    assert all(path == "/health" or path.startswith("/api/") for path in spec["paths"])
