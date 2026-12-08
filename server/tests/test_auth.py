"""Tests for registration, login, tokens and the Owner and Member roles."""

from contextlib import closing
from types import SimpleNamespace

from sqlalchemy import text

from app.db import get_session
from app.main import app
from app.services import auth

OWNER = {"email": "ada@example.com", "password": "correct horse", "organization_name": "Hive"}
MEMBER = {"email": "bob@example.com", "password": "battery staple"}


def register(client, **overrides):
    """Create an organization and its Owner the way the create-owner command does (Q29: no sign-up API).

    Args:
        client: The test client, whose session override points at the test database.
        **overrides: Fields to change from OWNER.

    Returns:
        An object with the status_code the old sign-up API answered: 201, or 409 for a taken email.
    """
    body = {**OWNER, **overrides}
    # Closed on return: an open session holds a Postgres transaction that blocks the next test's drop_all.
    with closing(app.dependency_overrides[get_session]()) as sessions:
        session = next(sessions)
        try:
            user = auth.register(session, body["email"].lower(), body["password"], body["organization_name"])
        except auth.EmailTaken:
            return SimpleNamespace(status_code=409)
        return SimpleNamespace(status_code=201, user_id=user.id)


def login(client, email=OWNER["email"], password=OWNER["password"]):
    return client.post("/api/auth/login", json={"email": email, "password": password})


def token_for(client, email=OWNER["email"], password=OWNER["password"]):
    response = login(client, email, password)
    assert response.status_code == 200, response.text
    return response.json()["token"]


def bearer(token):
    return {"Authorization": f"Bearer {token}"}


def owner_headers(client):
    assert register(client).status_code == 201
    return bearer(token_for(client))


def add_member(client, headers, **overrides):
    return client.post("/api/members", json={**MEMBER, **overrides}, headers=headers)



def test_register_stores_the_password_hashed_with_argon2id(client, engine):
    assert register(client).status_code == 201

    with engine.connect() as connection:
        stored = connection.execute(text("SELECT password_hash FROM users")).scalar_one()
    assert stored.startswith("$argon2id$")
    assert OWNER["password"] not in stored





def test_login_returns_a_token_that_identifies_the_user(client):
    registered = register(client)
    assert registered.status_code == 201

    response = client.get("/api/auth/me", headers=bearer(token_for(client)))

    assert response.status_code == 200
    assert response.json()["id"] == registered.user_id
    assert response.json()["role"] == "owner"
    assert response.json()["organization"]["name"] == "Hive"


def test_login_ignores_email_case(client):
    assert register(client).status_code == 201

    response = login(client, email="ADA@example.com")

    assert response.status_code == 200


def test_login_rejects_a_wrong_password(client):
    assert register(client).status_code == 201

    response = login(client, password="wrong password")

    assert response.status_code == 401


def test_login_answers_an_unknown_email_like_a_wrong_password(client):
    assert register(client).status_code == 201
    wrong_password = login(client, password="wrong password")

    response = login(client, email="nobody@example.com")

    assert response.status_code == 401
    assert response.json() == wrong_password.json()


def test_each_login_issues_its_own_working_token(client):
    assert register(client).status_code == 201

    first, second = token_for(client), token_for(client)

    assert first != second
    assert client.get("/api/auth/me", headers=bearer(first)).status_code == 200
    assert client.get("/api/auth/me", headers=bearer(second)).status_code == 200


def test_tokens_are_stored_hashed(client, engine):
    assert register(client).status_code == 201
    token = token_for(client)

    with engine.connect() as connection:
        stored = connection.execute(text("SELECT token_hash FROM tokens")).scalar_one()
    assert stored != token


def test_me_rejects_a_request_without_a_token(client):
    response = client.get("/api/auth/me")

    assert response.status_code == 401


def test_me_rejects_an_unknown_token(client):
    response = client.get("/api/auth/me", headers=bearer("not-a-real-token"))

    assert response.status_code == 401


def test_owner_adds_a_member_to_their_organization(client):
    headers = owner_headers(client)
    owner = client.get("/api/auth/me", headers=headers).json()

    response = add_member(client, headers)

    assert response.status_code == 201
    member_token = token_for(client, MEMBER["email"], MEMBER["password"])
    member = client.get("/api/auth/me", headers=bearer(member_token)).json()
    assert member == response.json()
    assert member["email"] == "bob@example.com"
    assert member["role"] == "member"
    assert member["organization"] == owner["organization"]


def test_member_cannot_add_members(client):
    assert add_member(client, owner_headers(client)).status_code == 201
    member_headers = bearer(token_for(client, MEMBER["email"], MEMBER["password"]))

    response = add_member(client, member_headers, email="eve@example.com")

    assert response.status_code == 403


def test_add_member_requires_a_token(client):
    response = client.post("/api/members", json=MEMBER)

    assert response.status_code == 401


def test_add_member_rejects_an_email_that_is_already_taken(client):
    headers = owner_headers(client)

    response = add_member(client, headers, email=OWNER["email"])

    assert response.status_code == 409


def test_there_is_no_sign_up_api(client):
    response = client.post("/api/auth/register", json=OWNER)

    assert response.status_code == 404
