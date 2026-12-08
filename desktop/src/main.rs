//! hivetime desktop app: log in to the server and keep the token.

mod api;
mod config;

use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use api::{ApiError, User};
use config::Config;
use eframe::egui;

/// What a background API call sends back to the window.
enum Reply {
    Login(Result<String, ApiError>),
    Me(Result<User, ApiError>),
}

struct App {
    config: Config,
    config_path: PathBuf,
    email: String,
    password: String,
    message: String,
    user: Option<User>,
    pending: Option<Receiver<Reply>>,
}

impl App {
    fn new(config_path: PathBuf) -> Self {
        let _ = config_path;
        todo!()
    }

    /// Applies the answer of a background API call.
    fn handle(&mut self, ctx: &egui::Context, reply: Reply) {
        let _ = (ctx, reply);
        todo!()
    }
}

fn main() {}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::api::{Organization, Role};

    /// An app whose config file holds `token`, pointed at a server nothing listens on.
    fn app(name: &str, token: Option<&str>) -> App {
        let dir = std::env::temp_dir().join(format!("hivetime-app-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        Config {
            server_url: "http://127.0.0.1:9".into(),
            token: token.map(Into::into),
        }
        .save(&path)
        .unwrap();
        App::new(path)
    }

    fn unreachable() -> ApiError {
        ApiError::Other("Could not reach the server".into())
    }

    #[test]
    fn new_app_loads_the_stored_config() {
        let app = app("loads", Some("tok-123"));
        assert_eq!(app.config.token.as_deref(), Some("tok-123"));
        assert_eq!(app.config.server_url, "http://127.0.0.1:9");
    }

    #[test]
    fn a_login_stores_the_token_on_disk() {
        let mut app = app("stores", None);
        app.handle(
            &egui::Context::default(),
            Reply::Login(Ok("tok-123".into())),
        );
        assert_eq!(
            Config::load(&app.config_path).token.as_deref(),
            Some("tok-123")
        );
    }

    #[test]
    fn a_login_asks_the_server_who_the_user_is() {
        let mut app = app("asks", None);
        app.handle(
            &egui::Context::default(),
            Reply::Login(Ok("tok-123".into())),
        );
        assert!(app.pending.is_some());
    }

    #[test]
    fn a_wrong_password_shows_a_message_and_stores_no_token() {
        let mut app = app("wrong", None);
        app.handle(
            &egui::Context::default(),
            Reply::Login(Err(ApiError::Unauthorized)),
        );
        assert_eq!(app.message, "Invalid email or password");
        assert_eq!(Config::load(&app.config_path).token, None);
    }

    #[test]
    fn a_failed_login_shows_the_error() {
        let mut app = app("failed", None);
        app.handle(&egui::Context::default(), Reply::Login(Err(unreachable())));
        assert_eq!(app.message, "Could not reach the server");
    }

    #[test]
    fn a_known_token_shows_the_user() {
        let mut app = app("known", Some("tok-123"));
        let user = User {
            email: "owner@example.com".into(),
            role: Role::Owner,
            organization: Organization {
                name: "Hive".into(),
            },
        };
        app.handle(&egui::Context::default(), Reply::Me(Ok(user.clone())));
        assert_eq!(app.user, Some(user));
    }

    #[test]
    fn a_rejected_token_is_forgotten_on_disk() {
        let mut app = app("rejected", Some("tok-123"));
        app.handle(
            &egui::Context::default(),
            Reply::Me(Err(ApiError::Unauthorized)),
        );
        assert_eq!(app.config.token, None);
        assert_eq!(Config::load(&app.config_path).token, None);
        assert!(!app.message.is_empty());
    }

    #[test]
    fn a_stored_token_survives_an_unreachable_server() {
        let mut app = app("offline", Some("tok-123"));
        app.handle(&egui::Context::default(), Reply::Me(Err(unreachable())));
        assert_eq!(
            Config::load(&app.config_path).token.as_deref(),
            Some("tok-123")
        );
        assert_eq!(app.message, "Could not reach the server");
    }
}
