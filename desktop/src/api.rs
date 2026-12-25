//! Calls to the hivetime server API.

use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use ureq::http;

// Long enough for a slow tailnet link, short enough that the login screen does not look hung.
const TIMEOUT: Duration = Duration::from_secs(10);

/// The longest task name the server takes, in characters.
const TASK_NAME_MAX: usize = 100;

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
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub id: i64,
    pub name: String,
    pub archived: bool,
    // Optional so a cache written before these fields existed still loads.
    #[serde(default)]
    pub description: Option<String>,
    /// UTC, like `2026-12-08T11:00:00Z`.
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
}

/// A project with its tasks as `GET /api/projects` shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub id: i64,
    pub name: String,
    pub archived: bool,
    pub tasks: Vec<Task>,
}

/// Seconds with keyboard or mouse input in one 10-minute block.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ActivityBlock {
    /// UTC, on a 10-minute mark.
    pub block_start: String,
    pub active_seconds: i64,
}

/// A finished time entry as `POST /api/time-entries` takes it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TimeEntry {
    pub client_id: String,
    pub task_id: i64,
    /// UTC, like `2026-12-08T11:00:00Z`.
    pub started_at: String,
    pub stopped_at: String,
    /// None when there was no idle source to measure input with.
    pub activity: Option<Vec<ActivityBlock>>,
}

/// A screenshot waiting for `POST /api/screenshots`, its JPEG on disk.
#[derive(Debug, Clone, PartialEq)]
pub struct Screenshot {
    pub client_id: String,
    /// Client id of the time entry it was taken in.
    pub entry_client_id: String,
    /// UTC, like `2026-12-08T11:04:10Z`.
    pub taken_at: String,
    pub path: std::path::PathBuf,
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
    // The server checks the email's shape; its 422 body is meant for programs, not people.
    if let Ok(response) = &sent
        && response.status().as_u16() == 422
    {
        return Err(ApiError::Other("Check the email address".into()));
    }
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

/// Uploads a finished time entry. The server keeps one entry per `client_id`, so sending it again is safe.
///
/// `false` means the server will never take this entry (its task is not in the user's organization).
pub fn upload_entry(server_url: &str, token: &str, entry: &TimeEntry) -> Result<bool, ApiError> {
    let request = agent().post(url(server_url, "/api/time-entries"));
    let sent = request
        .header("Authorization", format!("Bearer {token}"))
        .send_json(entry);
    if let Ok(response) = &sent
        && matches!(response.status().as_u16(), 404 | 422)
    {
        return Ok(false);
    }
    read::<serde::de::IgnoredAny>(server_url, sent).map(|_| true)
}

/// Uploads a screenshot as a multipart form, after its time entry. Sending it again is safe (one per `client_id`).
///
/// `false` means the server will never take it: its entry is gone or was cut, or the file is.
/// A 404 is an error instead: a server older than screenshots has no such route, and the screenshot waits.
pub fn upload_screenshot(
    server_url: &str,
    token: &str,
    shot: &Screenshot,
) -> Result<bool, ApiError> {
    let Ok(jpeg) = std::fs::read(&shot.path) else {
        return Ok(false);
    };
    const BOUNDARY: &str = "hivetime-screenshot-boundary";
    let mut body = Vec::new();
    let fields = [
        ("client_id", &shot.client_id),
        ("entry_client_id", &shot.entry_client_id),
        ("taken_at", &shot.taken_at),
    ];
    for (name, value) in fields {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    body.extend_from_slice(format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"image\"; filename=\"shot.jpg\"\r\nContent-Type: image/jpeg\r\n\r\n").as_bytes());
    body.extend_from_slice(&jpeg);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    let sent = agent()
        .post(url(server_url, "/api/screenshots"))
        .header("Authorization", format!("Bearer {token}"))
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .send(&body[..]);
    if let Ok(response) = &sent
        && matches!(response.status().as_u16(), 413 | 415 | 422)
    {
        return Ok(false);
    }
    read::<serde::de::IgnoredAny>(server_url, sent).map(|_| true)
}

/// Adds a task to a project; Members may do it too (Q55). Needs the server: the task gets its id there.
pub fn create_task(
    server_url: &str,
    token: &str,
    project_id: i64,
    name: &str,
) -> Result<Task, ApiError> {
    let request = agent().post(url(
        server_url,
        &format!("/api/projects/{project_id}/tasks"),
    ));
    let sent = request
        .header("Authorization", format!("Bearer {token}"))
        .send_json(serde_json::json!({"name": name}));
    if let Ok(response) = &sent
        && response.status().as_u16() == 422
    {
        let length = name.chars().count();
        return Err(ApiError::Other(if length > TASK_NAME_MAX {
            format!("The task name has {length} characters, the most is {TASK_NAME_MAX}")
        } else {
            "The server did not accept this task name".into()
        }));
    }
    read(server_url, sent)
}

/// Completes a task: the server archives it, so it leaves every app's list (Q57).
pub fn complete_task(server_url: &str, token: &str, task_id: i64) -> Result<(), ApiError> {
    let request = agent().patch(url(server_url, &format!("/api/tasks/{task_id}")));
    let sent = request
        .header("Authorization", format!("Bearer {token}"))
        .send_json(serde_json::json!({"archived": true}));
    read::<serde::de::IgnoredAny>(server_url, sent).map(|_| ())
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
        // 201 is a time entry the server did not have yet.
        200 | 201 => response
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
                            archived: false,
                            ..Default::default()
                        },
                        Task {
                            id: 12,
                            name: "Old banner".into(),
                            archived: true,
                            ..Default::default()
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

    const STORED: &str = r#"{"id": 7, "client_id": "3e75626a-9aaa-4395-ad52-07bf974bb1e5", "user_id": 2, "task_id": 11, "started_at": "2026-12-08T11:00:00Z", "stopped_at": "2026-12-08T11:01:00Z"}"#;

    fn entry() -> TimeEntry {
        TimeEntry {
            client_id: "3e75626a-9aaa-4395-ad52-07bf974bb1e5".into(),
            task_id: 11,
            started_at: "2026-12-08T11:00:00Z".into(),
            stopped_at: "2026-12-08T11:01:00Z".into(),
            activity: None,
        }
    }

    #[test]
    fn upload_entry_posts_the_entry_as_json() {
        let (url, server) = fake_server("201 Created", STORED);
        upload_entry(&url, "tok-123", &entry()).unwrap();
        let request = server.join().unwrap();
        let (head, body) = request.split_once("\r\n\r\n").unwrap();
        assert!(
            head.starts_with("POST /api/time-entries HTTP/1.1\r\n"),
            "{head}"
        );
        assert_eq!(
            serde_json::from_str::<Value>(body).unwrap(),
            json!({
                "client_id": "3e75626a-9aaa-4395-ad52-07bf974bb1e5",
                "task_id": 11,
                "started_at": "2026-12-08T11:00:00Z",
                "stopped_at": "2026-12-08T11:01:00Z",
                "activity": null,
            })
        );
    }

    #[test]
    fn upload_entry_sends_its_activity_blocks() {
        let (url, server) = fake_server("201 Created", STORED);
        let blocks = vec![ActivityBlock {
            block_start: "2026-12-08T11:00:00Z".into(),
            active_seconds: 42,
        }];
        let entry = TimeEntry {
            activity: Some(blocks),
            ..entry()
        };
        upload_entry(&url, "tok-123", &entry).unwrap();
        let request = server.join().unwrap();
        let body: Value = serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(
            body["activity"],
            json!([{"block_start": "2026-12-08T11:00:00Z", "active_seconds": 42}])
        );
    }

    #[test]
    fn upload_entry_sends_the_token_as_bearer() {
        let (url, server) = fake_server("201 Created", STORED);
        upload_entry(&url, "tok-123", &entry()).unwrap();
        let request = server.join().unwrap();
        assert!(
            request
                .to_ascii_lowercase()
                .contains("\r\nauthorization: bearer tok-123\r\n"),
            "{request}"
        );
    }

    #[test]
    fn upload_entry_is_done_when_the_server_created_the_entry() {
        let (url, _server) = fake_server("201 Created", STORED);
        assert_eq!(upload_entry(&url, "tok-123", &entry()), Ok(true));
    }

    #[test]
    fn upload_entry_is_done_when_the_server_already_had_the_entry() {
        let (url, _server) = fake_server("200 OK", STORED);
        assert_eq!(upload_entry(&url, "tok-123", &entry()), Ok(true));
    }

    #[test]
    fn upload_entry_of_a_task_outside_the_organization_is_refused() {
        let (url, _server) = fake_server("404 Not Found", r#"{"detail": "Task not found"}"#);
        assert_eq!(upload_entry(&url, "tok-123", &entry()), Ok(false));
    }

    #[test]
    fn upload_entry_the_server_finds_invalid_is_refused() {
        let (url, _server) = fake_server("422 Unprocessable Content", r#"{"detail": []}"#);
        assert_eq!(upload_entry(&url, "tok-123", &entry()), Ok(false));
    }

    #[test]
    fn upload_entry_with_a_rejected_token_is_unauthorized() {
        let (url, _server) = fake_server("401 Unauthorized", r#"{"detail": "Not authenticated"}"#);
        assert_eq!(
            upload_entry(&url, "tok-123", &entry()),
            Err(ApiError::Unauthorized)
        );
    }

    #[test]
    fn upload_entry_reports_a_broken_server_as_an_error() {
        let (url, _server) = fake_server("500 Internal Server Error", r#"{"detail": "boom"}"#);
        let Err(ApiError::Other(message)) = upload_entry(&url, "tok-123", &entry()) else {
            panic!("expected ApiError::Other");
        };
        assert!(message.contains("500"), "{message}");
    }

    #[test]
    fn upload_entry_reports_an_unreachable_server() {
        let url = dead_url();
        let Err(ApiError::Other(message)) = upload_entry(&url, "tok-123", &entry()) else {
            panic!("expected ApiError::Other");
        };
        assert!(message.contains(&url), "{message}");
    }

    #[test]
    fn login_with_a_malformed_email_says_to_check_it() {
        let (url, _server) = fake_server("422 Unprocessable Entity", r#"{"detail": []}"#);
        assert_eq!(
            login(&url, "not-an-email", "secret-pass"),
            Err(ApiError::Other("Check the email address".into()))
        );
    }

    const TASK: &str = r#"{"id": 13, "project_id": 1, "name": "Hero", "archived": false, "description": "Landing page", "created_at": "2026-12-08T11:00:00Z", "updated_at": "2026-12-08T11:05:00Z"}"#;

    #[test]
    fn create_task_posts_the_name_to_the_project() {
        let (url, server) = fake_server("201 Created", TASK);
        let task = create_task(&url, "tok-123", 1, "Hero").unwrap();
        assert_eq!(task.id, 13);
        assert_eq!(task.description.as_deref(), Some("Landing page"));
        assert_eq!(task.updated_at.as_deref(), Some("2026-12-08T11:05:00Z"));
        let request = server.join().unwrap();
        let (head, body) = request.split_once("\r\n\r\n").unwrap();
        assert!(
            head.starts_with("POST /api/projects/1/tasks HTTP/1.1\r\n"),
            "{head}"
        );
        assert!(head.contains("Bearer tok-123"), "{head}");
        assert_eq!(
            serde_json::from_str::<Value>(body).unwrap(),
            json!({"name": "Hero"})
        );
    }

    #[test]
    fn a_task_name_over_100_characters_is_explained() {
        let (url, _server) = fake_server("422 Unprocessable Entity", r#"{"detail": []}"#);
        // Two bytes each, so counting bytes would report 202.
        let name = "\u{e9}".repeat(101);
        assert_eq!(
            create_task(&url, "tok-123", 1, &name),
            Err(ApiError::Other(
                "The task name has 101 characters, the most is 100".into()
            ))
        );
    }

    #[test]
    fn a_short_task_name_the_server_refuses_is_not_called_too_long() {
        let (url, _server) = fake_server("422 Unprocessable Entity", r#"{"detail": []}"#);
        assert_eq!(
            create_task(&url, "tok-123", 1, "Hero"),
            Err(ApiError::Other(
                "The server did not accept this task name".into()
            ))
        );
    }

    #[test]
    fn complete_task_archives_it() {
        let (url, server) = fake_server("200 OK", TASK);
        complete_task(&url, "tok-123", 13).unwrap();
        let request = server.join().unwrap();
        let (head, body) = request.split_once("\r\n\r\n").unwrap();
        assert!(
            head.starts_with("PATCH /api/tasks/13 HTTP/1.1\r\n"),
            "{head}"
        );
        assert_eq!(
            serde_json::from_str::<Value>(body).unwrap(),
            json!({"archived": true})
        );
    }

    #[test]
    fn a_task_cached_before_dates_existed_still_loads() {
        let task: Task =
            serde_json::from_str(r#"{"id": 11, "name": "Design", "archived": false}"#).unwrap();
        assert_eq!(task.description, None);
        assert_eq!(task.created_at, None);
    }

    const SHOT: &str = r#"{"id": 3, "client_id": "7c2d1e4f-5a6b-4c7d-8e9f-0a1b2c3d4e5f", "user_id": 2, "entry_id": 7, "taken_at": "2026-12-08T11:04:10Z"}"#;

    /// A screenshot whose file holds `fake-jpeg`, ASCII so the fake server can read the request as text.
    fn shot(name: &str) -> Screenshot {
        let path =
            std::env::temp_dir().join(format!("hivetime-api-{}-{name}.jpg", std::process::id()));
        std::fs::write(&path, "fake-jpeg").unwrap();
        Screenshot {
            client_id: "7c2d1e4f-5a6b-4c7d-8e9f-0a1b2c3d4e5f".into(),
            entry_client_id: "3e75626a-9aaa-4395-ad52-07bf974bb1e5".into(),
            taken_at: "2026-12-08T11:04:10Z".into(),
            path,
        }
    }

    #[test]
    fn upload_screenshot_posts_a_multipart_form_with_the_jpeg() {
        let (url, server) = fake_server("201 Created", SHOT);
        assert_eq!(upload_screenshot(&url, "tok-123", &shot("form")), Ok(true));
        let request = server.join().unwrap();
        let (head, body) = request.split_once("\r\n\r\n").unwrap();
        assert!(
            head.starts_with("POST /api/screenshots HTTP/1.1\r\n"),
            "{head}"
        );
        assert!(head.contains("Bearer tok-123"), "{head}");
        let boundary = head
            .lines()
            .find_map(|line| {
                line.to_ascii_lowercase()
                    .strip_prefix("content-type: multipart/form-data; boundary=")
                    .map(String::from)
            })
            .expect("a multipart content type");
        for part in [
            "name=\"client_id\"\r\n\r\n7c2d1e4f-5a6b-4c7d-8e9f-0a1b2c3d4e5f\r\n",
            "name=\"entry_client_id\"\r\n\r\n3e75626a-9aaa-4395-ad52-07bf974bb1e5\r\n",
            "name=\"taken_at\"\r\n\r\n2026-12-08T11:04:10Z\r\n",
            "name=\"image\"; filename=\"shot.jpg\"\r\nContent-Type: image/jpeg\r\n\r\nfake-jpeg\r\n",
        ] {
            assert!(body.contains(part), "{part} missing from {body}");
        }
        assert!(body.ends_with(&format!("--{boundary}--\r\n")), "{body}");
    }

    #[test]
    fn upload_screenshot_is_done_when_the_server_already_had_it() {
        let (url, _server) = fake_server("200 OK", SHOT);
        assert_eq!(upload_screenshot(&url, "tok-123", &shot("again")), Ok(true));
    }

    #[test]
    fn upload_screenshot_the_server_will_never_take_is_refused() {
        for status in [
            "413 Content Too Large",
            "415 Unsupported Media Type",
            "422 Unprocessable Content",
        ] {
            let (url, _server) = fake_server(status, r#"{"detail": "no"}"#);
            assert_eq!(
                upload_screenshot(&url, "tok-123", &shot("refused")),
                Ok(false),
                "{status}"
            );
        }
    }

    #[test]
    fn upload_screenshot_to_a_server_without_screenshots_keeps_it() {
        // A server older than this feature has no such route; the screenshot waits for its update.
        let (url, _server) = fake_server("404 Not Found", r#"{"detail": "Not Found"}"#);
        assert!(matches!(
            upload_screenshot(&url, "tok-123", &shot("old-server")),
            Err(ApiError::Other(_))
        ));
    }

    #[test]
    fn upload_screenshot_with_a_rejected_token_is_unauthorized() {
        let (url, _server) = fake_server("401 Unauthorized", r#"{"detail": "Not authenticated"}"#);
        assert_eq!(
            upload_screenshot(&url, "tok-123", &shot("401")),
            Err(ApiError::Unauthorized)
        );
    }

    #[test]
    fn upload_screenshot_reports_an_unreachable_server() {
        assert!(matches!(
            upload_screenshot(&dead_url(), "tok-123", &shot("dead")),
            Err(ApiError::Other(_))
        ));
    }
}
