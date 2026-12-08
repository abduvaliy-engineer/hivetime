//! Calls to the hivetime server API.

use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use ureq::http;

// Long enough for a slow tailnet link, short enough that the login screen does not look hung.
const TIMEOUT: Duration = Duration::from_secs(10);

/// What a user may do in their organization.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Owner,
    Member,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Organization {
    pub name: String,
}

/// The logged-in user as `GET /api/auth/me` shows them.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct User {
    pub email: String,
    pub role: Role,
    pub organization: Organization,
}

/// A task as `GET /api/projects` shows it inside its project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub id: i64,
    pub name: String,
    pub archived: bool,
}

/// A project with its tasks as `GET /api/projects` shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub id: i64,
    pub name: String,
    pub archived: bool,
    pub tasks: Vec<Task>,
}

#[derive(Debug, PartialEq)]
pub enum ApiError {
    /// The server refused the password or the token.
    Unauthorized,
    /// Anything else, as text to show the user.
    Other(String),
}

#[derive(Deserialize)]
struct TokenOut {
    token: String,
}

/// Exchanges an email and password for a token.
pub fn login(server_url: &str, email: &str, password: &str) -> Result<String, ApiError> {
    let request = agent().post(url(server_url, "/api/auth/login"));
    let sent = request.send_json(serde_json::json!({"email": email, "password": password}));
    read::<TokenOut>(server_url, sent).map(|out| out.token)
}

/// Asks the server who owns the token.
pub fn me(server_url: &str, token: &str) -> Result<User, ApiError> {
    get(server_url, "/api/auth/me", token)
}

/// Lists the projects and tasks of the user's organization, archived ones included.
pub fn projects(server_url: &str, token: &str) -> Result<Vec<Project>, ApiError> {
    get(server_url, "/api/projects", token)
}

fn get<T: DeserializeOwned>(server_url: &str, path: &str, token: &str) -> Result<T, ApiError> {
    let request = agent().get(url(server_url, path));
    read(
        server_url,
        request
            .header("Authorization", format!("Bearer {token}"))
            .call(),
    )
}

fn agent() -> ureq::Agent {
    // Statuses are read by hand so a 401 is told apart from a dead server.
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .http_status_as_error(false);
    config.build().into()
}

fn url(server_url: &str, path: &str) -> String {
    format!("{}{path}", server_url.trim().trim_end_matches('/'))
}

fn read<T: DeserializeOwned>(
    server_url: &str,
    sent: Result<http::Response<ureq::Body>, ureq::Error>,
) -> Result<T, ApiError> {
    let mut response =
        sent.map_err(|e| ApiError::Other(format!("Could not reach {server_url}: {e}")))?;
    match response.status().as_u16() {
        200 => response
            .body_mut()
            .read_json()
            .map_err(|e| ApiError::Other(format!("Unexpected answer: {e}"))),
        401 => Err(ApiError::Unauthorized),
        status => Err(ApiError::Other(format!("Server answered {status}"))),
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread::{self, JoinHandle};

    use serde_json::{Value, json};

    use super::*;

    const USER: &str = r#"{"id": 1, "email": "owner@example.com", "role": "owner", "organization": {"id": 1, "name": "Hive"}}"#;

    const PROJECTS: &str = r#"[
        {"id": 1, "name": "Website", "archived": false, "tasks": [
            {"id": 11, "project_id": 1, "name": "Design", "archived": false},
            {"id": 12, "project_id": 1, "name": "Old banner", "archived": true}]},
        {"id": 2, "name": "Retired", "archived": true, "tasks": []}]"#;

    /// Answers one request with a canned response and hands back the request text.
    fn fake_server(status: &str, body: &str) -> (String, JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = String::new();
            let mut buf = [0; 1024];
            loop {
                let n = stream.read(&mut buf).unwrap();
                assert!(n > 0, "client hung up before sending a whole request");
                request.push_str(std::str::from_utf8(&buf[..n]).unwrap());
                if let Some((head, sent)) = request.split_once("\r\n\r\n") {
                    let length = head
                        .lines()
                        .find_map(|line| {
                            line.to_ascii_lowercase()
                                .strip_prefix("content-length: ")?
                                .parse()
                                .ok()
                        })
                        .unwrap_or(0);
                    if sent.len() >= length {
                        break;
                    }
                }
            }
            stream.write_all(response.as_bytes()).unwrap();
            request
        });
        (url, handle)
    }

    /// A URL nothing listens on.
    fn dead_url() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", listener.local_addr().unwrap())
    }

    #[test]
    fn login_returns_the_token() {
        let (url, _server) = fake_server("200 OK", r#"{"token": "tok-123"}"#);
        assert_eq!(
            login(&url, "owner@example.com", "secret-pass"),
            Ok("tok-123".to_string())
        );
    }

    #[test]
    fn login_posts_email_and_password_as_json() {
        let (url, server) = fake_server("200 OK", r#"{"token": "tok-123"}"#);
        login(&url, "owner@example.com", "secret-pass").unwrap();
        let request = server.join().unwrap();
        let (head, body) = request.split_once("\r\n\r\n").unwrap();
        assert!(
            head.starts_with("POST /api/auth/login HTTP/1.1\r\n"),
            "{head}"
        );
        assert!(
            head.to_ascii_lowercase()
                .contains("content-type: application/json"),
            "{head}"
        );
        assert_eq!(
            serde_json::from_str::<Value>(body).unwrap(),
            json!({"email": "owner@example.com", "password": "secret-pass"})
        );
    }

    #[test]
    fn login_accepts_a_server_url_with_a_trailing_slash() {
        let (url, server) = fake_server("200 OK", r#"{"token": "tok-123"}"#);
        login(&format!("{url}/"), "owner@example.com", "secret-pass").unwrap();
        assert!(
            server
                .join()
                .unwrap()
                .starts_with("POST /api/auth/login HTTP/1.1\r\n")
        );
    }

    #[test]
    fn login_with_a_wrong_password_is_unauthorized() {
        let (url, _server) = fake_server(
            "401 Unauthorized",
            r#"{"detail": "Invalid email or password"}"#,
        );
        assert_eq!(
            login(&url, "owner@example.com", "wrong-pass"),
            Err(ApiError::Unauthorized)
        );
    }

    #[test]
    fn login_reports_an_unexpected_status() {
        let (url, _server) = fake_server("500 Internal Server Error", r#"{"detail": "boom"}"#);
        let Err(ApiError::Other(message)) = login(&url, "owner@example.com", "secret-pass") else {
            panic!("expected ApiError::Other");
        };
        assert!(message.contains("500"), "{message}");
    }

    #[test]
    fn login_reports_an_unreachable_server() {
        let url = dead_url();
        let Err(ApiError::Other(message)) = login(&url, "owner@example.com", "secret-pass") else {
            panic!("expected ApiError::Other");
        };
        assert!(message.contains(&url), "{message}");
    }

    #[test]
    fn me_returns_the_user() {
        let (url, _server) = fake_server("200 OK", USER);
        let user = me(&url, "tok-123").unwrap();
        assert_eq!(
            user,
            User {
                email: "owner@example.com".into(),
                role: Role::Owner,
                organization: Organization {
                    name: "Hive".into()
                },
            }
        );
    }

    #[test]
    fn me_sends_the_token_as_bearer() {
        let (url, server) = fake_server("200 OK", USER);
        me(&url, "tok-123").unwrap();
        let request = server.join().unwrap();
        assert!(
            request.starts_with("GET /api/auth/me HTTP/1.1\r\n"),
            "{request}"
        );
        assert!(
            request
                .to_ascii_lowercase()
                .contains("\r\nauthorization: bearer tok-123\r\n"),
            "{request}"
        );
    }

    #[test]
    fn me_with_a_rejected_token_is_unauthorized() {
        let (url, _server) = fake_server("401 Unauthorized", r#"{"detail": "Not authenticated"}"#);
        assert_eq!(me(&url, "tok-123"), Err(ApiError::Unauthorized));
    }

    #[test]
    fn me_reports_an_unreachable_server() {
        assert!(matches!(
            me(&dead_url(), "tok-123"),
            Err(ApiError::Other(_))
        ));
    }

    #[test]
    fn projects_returns_the_projects_with_their_tasks() {
        let (url, _server) = fake_server("200 OK", PROJECTS);
        assert_eq!(
            projects(&url, "tok-123").unwrap(),
            vec![
                Project {
                    id: 1,
                    name: "Website".into(),
                    archived: false,
                    tasks: vec![
                        Task {
                            id: 11,
                            name: "Design".into(),
                            archived: false
                        },
                        Task {
                            id: 12,
                            name: "Old banner".into(),
                            archived: true
                        },
                    ],
                },
                Project {
                    id: 2,
                    name: "Retired".into(),
                    archived: true,
                    tasks: vec![]
                },
            ]
        );
    }

    #[test]
    fn projects_sends_the_token_as_bearer() {
        let (url, server) = fake_server("200 OK", "[]");
        assert_eq!(projects(&url, "tok-123"), Ok(vec![]));
        let request = server.join().unwrap();
        assert!(
            request.starts_with("GET /api/projects HTTP/1.1\r\n"),
            "{request}"
        );
        assert!(
            request
                .to_ascii_lowercase()
                .contains("\r\nauthorization: bearer tok-123\r\n"),
            "{request}"
        );
    }

    #[test]
    fn projects_with_a_rejected_token_is_unauthorized() {
        let (url, _server) = fake_server("401 Unauthorized", r#"{"detail": "Not authenticated"}"#);
        assert_eq!(projects(&url, "tok-123"), Err(ApiError::Unauthorized));
    }

    #[test]
    fn projects_reports_an_unreachable_server() {
        assert!(matches!(
            projects(&dead_url(), "tok-123"),
            Err(ApiError::Other(_))
        ));
    }
}
