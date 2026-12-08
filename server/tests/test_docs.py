"""Tests for the API docs and the OpenAPI contract."""


def test_docs_page_is_served_under_the_hivetime_name(client):
    response = client.get("/docs")

    assert response.status_code == 200
    assert "hivetime" in response.text


def test_openapi_spec_lists_health(client):
    spec = client.get("/openapi.json").json()

    assert "/health" in spec["paths"]
