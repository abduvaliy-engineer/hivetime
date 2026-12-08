"""Tests for registration, login, tokens and the Owner and Member roles."""

from sqlalchemy import text

OWNER = {"email": "ada@example.com", "password": "correct horse", "organization_name": "Hive"}
MEMBER = {"email": "bob@example.com", "password": "battery staple"}


def register(client, **overrides):
    return client.post("/api/auth/register", json={**OWNER, **overrides})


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


def test_register_creates_an_organization_with_the_user_as_owner(client):
    response = register(client)

    assert response.status_code == 201
    body = response.json()
    assert body["email"] == "ada@example.com"
    assert body["role"] == "owner"
    assert body["organization"]["name"] == "Hive"
    assert "password" not in response.text


def test_register_stores_the_password_hashed_with_argon2id(client, engine):
    assert register(client).status_code == 201

    with engine.connect() as connection:
        stored = connection.execute(text("SELECT password_hash FROM users")).scalar_one()
    assert stored.startswith("$argon2id$")
    assert OWNER["password"] not in stored


def test_register_rejects_an_email_that_is_already_taken(client):
    assert register(client).status_code == 201

    response = register(client, email="Ada@Example.com", organization_name="Other")

    assert response.status_code == 409


def test_register_rejects_a_password_shorter_than_8_characters(client):
    response = register(client, password="short12")

    assert response.status_code == 422


def test_register_rejects_a_malformed_email(client):
    response = register(client, email="not-an-email")

    assert response.status_code == 422


def test_login_returns_a_token_that_identifies_the_user(client):
    registered = register(client)
    assert registered.status_code == 201

    response = client.get("/api/auth/me", headers=bearer(token_for(client)))

    assert response.status_code == 200
    assert response.json() == registered.json()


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
