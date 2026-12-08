//! hivetime desktop app: log in to the server and keep the token.

mod api;
mod config;

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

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
        Self {
            config: Config::load(&config_path),
            config_path,
            email: String::new(),
            password: String::new(),
            message: String::new(),
            user: None,
            pending: None,
        }
    }

    /// Runs a blocking API call off the UI thread so the window stays responsive.
    fn request(&mut self, ctx: &egui::Context, call: impl FnOnce() -> Reply + Send + 'static) {
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = sender.send(call());
            ctx.request_repaint();
        });
        self.pending = Some(receiver);
    }

    fn log_in(&mut self, ctx: &egui::Context) {
        self.message.clear();
        let url = self.config.server_url.clone();
        let email = self.email.clone();
        let password = std::mem::take(&mut self.password);
        self.request(ctx, move || {
            Reply::Login(api::login(&url, &email, &password))
        });
    }

    /// Asks the server who the stored token belongs to.
    fn check_token(&mut self, ctx: &egui::Context) {
        let url = self.config.server_url.clone();
        let Some(token) = self.config.token.clone() else {
            return;
        };
        self.request(ctx, move || Reply::Me(api::me(&url, &token)));
    }

    fn log_out(&mut self) {
        self.config.token = None;
        self.user = None;
        self.save();
    }

    fn save(&mut self) {
        if let Err(e) = self.config.save(&self.config_path) {
            self.message = format!("Could not save {}: {e}", self.config_path.display());
        }
    }

    /// Applies the answer of a background API call.
    fn handle(&mut self, ctx: &egui::Context, reply: Reply) {
        match reply {
            Reply::Login(Ok(token)) => {
                self.config.token = Some(token);
                self.save();
                self.check_token(ctx);
            }
            Reply::Login(Err(ApiError::Unauthorized)) => {
                self.message = "Invalid email or password".into()
            }
            Reply::Me(Ok(user)) => self.user = Some(user),
            Reply::Me(Err(ApiError::Unauthorized)) => {
                self.log_out();
                self.message = "The server no longer accepts this login, log in again".into();
            }
            // The token is kept when the server is unreachable, the app must keep working offline.
            Reply::Login(Err(ApiError::Other(e))) | Reply::Me(Err(ApiError::Other(e))) => {
                self.message = e
            }
        }
    }

    fn login_form(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let busy = self.pending.is_some();
        ui.add_enabled_ui(!busy, |ui| {
            let label = ui.label("Server URL");
            ui.text_edit_singleline(&mut self.config.server_url)
                .labelled_by(label.id);
            let label = ui.label("Email");
            ui.text_edit_singleline(&mut self.email)
                .labelled_by(label.id);
            let label = ui.label("Password");
            let password = ui
                .add(egui::TextEdit::singleline(&mut self.password).password(true))
                .labelled_by(label.id);
            let enter =
                password.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            if ui.button("Log in").clicked() || enter {
                self.log_in(ctx);
            }
        });
        if busy {
            ui.spinner();
        }
    }

    fn signed_in(&mut self, ui: &mut egui::Ui) {
        if let Some(user) = &self.user {
            ui.label(format!("Logged in as {}", user.email));
            ui.label(format!("{:?} of {}", user.role, user.organization.name));
        } else if self.pending.is_some() {
            ui.spinner();
        } else {
            ui.label("Logged in");
        }
        ui.label(&self.config.server_url);
        if ui.button("Log out").clicked() {
            self.log_out();
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        match self.pending.as_ref().map(Receiver::try_recv) {
            Some(Ok(reply)) => {
                self.pending = None;
                self.handle(ctx, reply);
            }
            Some(Err(TryRecvError::Disconnected)) => self.pending = None,
            _ => {}
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("hivetime");
            ui.add_space(8.0);
            if self.config.token.is_some() {
                self.signed_in(ui);
            } else {
                self.login_form(ctx, ui);
            }
            ui.colored_label(ui.visuals().warn_fg_color, &self.message);
        });
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("hivetime")
            .with_inner_size([340.0, 300.0]),
        ..Default::default()
    };
    eframe::run_native(
        "hivetime",
        options,
        Box::new(|cc| {
            let mut app = App::new(config::path());
            app.check_token(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}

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
