//! hivetime desktop app: log in to the server, pick a task and track time on it.
// A release build on Windows opens no console window beside the app.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod activity;
mod api;
mod config;
mod notify;
mod screenshot;
mod store;
mod theme;
mod update;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use activity::{IDLE_LIMIT, IdleAnswer, IdleEvent, Meter};
use api::{ApiError, Project, Task, User};
use config::Config;
use eframe::egui;
use store::{Running, Store};

/// Seconds between two sync rounds.
const SYNC_EVERY: i64 = 60;

/// Seconds between two rounds of the worker, at most.
const WORK_EVERY: i64 = 15;

/// Seconds between two heartbeats of the running entry (Q178).
const BEAT_EVERY: i64 = 60;

/// Told when the server ended the running entry (Q186).
const TIMER_ENDED: &str =
    "Timer stopped: you started one on another computer, or this entry was changed on the web";

/// What a background API call sends back to the window.
enum Reply {
    Login(Result<String, ApiError>),
    Me(Result<User, ApiError>),
    Projects(Result<Vec<Project>, ApiError>),
    /// The project id and the task the server created in it.
    TaskCreated(i64, Result<Task, ApiError>),
    /// The id of the task the server completed.
    TaskCompleted(i64, Result<(), ApiError>),
}

/// The open idle question and the time entry it is about (Q173).
#[derive(Debug, Clone, Copy, PartialEq)]
struct IdlePrompt {
    /// Start of the entry the user was idle in, which tells it from any later one.
    entry_started_at: i64,
    since: i64,
    back: i64,
}

struct App {
    config: Config,
    config_path: PathBuf,
    store: Store,
    /// Address in the login card's Server field; it becomes the config's at a login (Q177).
    server: String,
    /// The Server field is open instead of the link.
    server_open: bool,
    email: String,
    password: String,
    message: String,
    user: Option<User>,
    projects: Vec<Project>,
    project: Option<i64>,
    task: Option<i64>,
    running: Option<Running>,
    pending: Option<Receiver<Reply>>,
    /// Unix second the next sync round is due at.
    sync_at: i64,
    /// Measures input while an idle source exists; None means no activity is claimed.
    meter: Option<Meter>,
    idle_events: Option<Receiver<IdleEvent>>,
    /// Errors of the worker's screenshots and uploads, to show the user.
    worker_messages: Option<Receiver<String>>,
    /// An idle span of 5 minutes or more waiting for Keep or Drop (Q43).
    idle_prompt: Option<IdlePrompt>,
    /// Unix second the active seconds are next written to disk.
    flush_at: i64,
    /// Read by the idle thread, which notifies even while the window is hidden.
    timer_on: Arc<AtomicBool>,
    /// Text typed into "Search projects".
    search: String,
    /// Name typed into "Create a task".
    new_task: String,
    /// Unix second the projects last came from the server.
    last_synced: Option<i64>,
    /// The Completed tab is open instead of Open.
    show_completed: bool,
    /// Newer releases found by the update check (Q172).
    update_events: Option<Receiver<String>>,
    /// The newest release above this one, shown under "Last synced".
    update_available: Option<String>,
}

impl App {
    fn new(config_path: PathBuf, store_path: PathBuf) -> rusqlite::Result<Self> {
        let mut store = Store::open(&store_path)?;
        let saved = Config::saved(&config_path);
        let known = saved.is_some();
        let config = saved.unwrap_or_default();
        store.set_account(config.account.as_deref());
        store.set_server(Some(&config.server()));
        // Without a config file the address is only the default, so the next login adopts them instead (Q183).
        if known {
            store.adopt()?;
        }
        let running = store.running()?;
        // An entry still running here was left by a crash: ask about the time since the last heartbeat (Q178).
        let back = now();
        let idle_prompt = running
            .as_ref()
            .zip(store.last_beat()?)
            .filter(|(_, since)| back - since >= IDLE_LIMIT)
            .map(|(running, since)| IdlePrompt {
                entry_started_at: running.started_at,
                since,
                back,
            });
        let timer_on = Arc::new(AtomicBool::new(running.is_some()));
        Ok(Self {
            server: config.server_url.clone(),
            server_open: false,
            config,
            config_path,
            email: String::new(),
            password: String::new(),
            message: String::new(),
            user: None,
            projects: store.projects()?,
            project: None,
            task: None,
            running,
            store,
            pending: None,
            sync_at: 0,
            meter: None,
            idle_events: None,
            worker_messages: None,
            idle_prompt,
            flush_at: 0,
            timer_on,
            search: String::new(),
            new_task: String::new(),
            last_synced: None,
            show_completed: false,
            update_events: None,
            update_available: None,
        })
    }

    /// Takes the newest release the update check has found, if any.
    fn take_updates(&mut self) {
        if let Some(version) = self
            .update_events
            .iter()
            .flat_map(Receiver::try_iter)
            .last()
        {
            self.update_available = Some(version);
        }
    }

    /// Starts measuring input; called once an idle source is listening.
    fn enable_activity(&mut self, now: i64) {
        self.meter = Some(Meter::new(now));
        self.store.set_tracks_activity(true);
    }

    /// Writes the seconds with input since the last write to the running entry's blocks.
    ///
    /// Held back while the idle question is open: the answer decides which entry they belong to.
    fn flush_activity(&mut self, now: i64) {
        if self.idle_prompt.is_some() {
            return;
        }
        let Some(meter) = self.meter.as_mut() else {
            return;
        };
        // Saved first: an entry cut at an older heartbeat would lose the seconds written below.
        if let Err(e) = self.store.beat(now) {
            self.message = format!("Could not save the time entry: {e}");
        }
        for (from, to) in meter.take(now) {
            for (block, seconds) in activity::split(from, to) {
                if let Err(e) = self.store.add_active(block, seconds) {
                    self.message = format!("Could not save the activity: {e}");
                }
            }
        }
    }

    /// Applies what the compositor reported about input.
    fn on_idle(&mut self, event: IdleEvent) {
        let Some(meter) = self.meter.as_mut() else {
            return;
        };
        match event {
            IdleEvent::Idle(at) => meter.idled(at),
            IdleEvent::Resumed(at) => {
                let span = meter.resumed(at);
                let started = self.running.as_ref().map(|running| running.started_at);
                if let (Some((since, back)), Some(started), None) =
                    (span, started, self.idle_prompt)
                {
                    let since = since.max(started);
                    if back - since >= IDLE_LIMIT {
                        // Input before the break belongs to the running entry whatever the answer.
                        self.flush_activity(back);
                        self.idle_prompt = Some(IdlePrompt {
                            entry_started_at: started,
                            since,
                            back,
                        });
                    }
                }
            }
        }
    }

    /// Keeps or drops the idle span the user was asked about.
    fn answer_idle(&mut self, answer: IdleAnswer, now: i64) {
        let Some(prompt) = self.idle_prompt.take() else {
            return;
        };
        let IdlePrompt { since, back, .. } = prompt;
        let still_running = self
            .running
            .as_ref()
            .is_some_and(|running| running.started_at == prompt.entry_started_at);
        let result = match (answer, still_running) {
            (IdleAnswer::Keep, _) | (_, false) => Ok(()),
            (IdleAnswer::DropAndContinue, true) => self.store.split(since, back).and_then(|next| {
                self.running = next;
                // The answer may come long after `back`, and the app was alive all that time.
                self.store.beat(now)
            }),
            (IdleAnswer::DropAndStop, true) => self.store.stop(since).map(|()| {
                self.running = None;
                // Input since the break belongs to no entry now.
                if let Some(meter) = self.meter.as_mut() {
                    meter.take(now);
                }
            }),
        };
        if let Err(e) = result {
            self.message = format!("Could not save the time entry: {e}");
        }
        self.timer_on
            .store(self.running.is_some(), Ordering::Relaxed);
    }

    /// Starts a time entry on the picked task.
    fn start_timer(&mut self, now: i64) {
        let Some(task_id) = self.task else {
            return;
        };
        // The question ends with its entry, and unanswered means keep (Q173).
        self.answer_idle(IdleAnswer::Keep, now);
        // Input so far belongs to the entry that was running, if any.
        self.flush_activity(now);
        match self.store.start(task_id, now) {
            Ok(running) => self.running = Some(running),
            Err(e) => self.message = format!("Could not save the time entry: {e}"),
        }
        self.timer_on
            .store(self.running.is_some(), Ordering::Relaxed);
    }

    /// Shows what the worker reports, and stops the timer when the worker ended its entry (Q186).
    fn on_worker_message(&mut self, message: String, now: i64) {
        if self.running.is_some() && matches!(self.store.running(), Ok(None)) {
            self.stop_timer(now);
        }
        self.message = message;
    }

    /// Stops the running time entry.
    fn stop_timer(&mut self, now: i64) {
        // The question ends with its entry, and unanswered means keep (Q173).
        self.answer_idle(IdleAnswer::Keep, now);
        self.flush_activity(now);
        self.timer_on.store(false, Ordering::Relaxed);
        match self.store.stop(now) {
            Ok(()) => self.running = None,
            Err(e) => self.message = format!("Could not save the time entry: {e}"),
        }
    }

    /// Project and task name of a task, for the running timer.
    fn task_label(&self, task_id: i64) -> String {
        let label = self.projects.iter().find_map(|project| {
            let task = project.tasks.iter().find(|task| task.id == task_id)?;
            Some(format!("{} / {}", project.name, task.name))
        });
        label.unwrap_or_else(|| format!("Task {task_id}"))
    }

    /// Projects that are not archived and match the search, ignoring case.
    fn shown_projects(&self) -> Vec<&Project> {
        let search = self.search.trim().to_lowercase();
        let matches = |project: &&Project| project.name.to_lowercase().contains(&search);
        self.projects
            .iter()
            .filter(|project| !project.archived)
            .filter(matches)
            .collect()
    }

    /// Asks the server to add the typed task to the picked project (Q55).
    fn create_task(&mut self, ctx: &egui::Context) {
        let name = self.new_task.trim().to_string();
        let Some(project_id) = self.project.filter(|_| !name.is_empty()) else {
            return;
        };
        self.message.clear();
        self.request_as_user(ctx, move |url, token| {
            Reply::TaskCreated(project_id, api::create_task(url, token, project_id, &name))
        });
    }

    /// Asks the server to complete a task (Q57).
    fn complete_task(&mut self, ctx: &egui::Context, task_id: i64) {
        self.request_as_user(ctx, move |url, token| {
            Reply::TaskCompleted(task_id, api::complete_task(url, token, task_id))
        });
    }

    /// Caches the projects after a task changed, so a restart offline shows the change.
    fn save_projects(&mut self) {
        if let Err(e) = self.store.save_projects(&self.projects) {
            self.message = format!("Could not save the projects: {e}");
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

    /// Starts a sync round when one is due: check the token, pull the projects; the worker uploads.
    fn sync_when_due(&mut self, ctx: &egui::Context, now: i64) {
        if self.pending.is_none() && self.config.token.is_some() && now >= self.sync_at {
            self.sync_at = now + SYNC_EVERY;
            self.check_token(ctx);
        }
    }

    fn log_in(&mut self, ctx: &egui::Context) {
        self.message.clear();
        let url = match config::server_address(&self.server) {
            Ok(url) => url,
            Err(e) => {
                self.message = e;
                self.server_open = true;
                return;
            }
        };
        self.server = url.clone();
        // Only a login that works writes it to the config file.
        self.config.server_url = url.clone();
        let email = self.email.clone();
        let password = std::mem::take(&mut self.password);
        self.request(ctx, move || {
            Reply::Login(api::login(&url, &email, &password))
        });
    }

    /// Asks the server who the stored token belongs to.
    fn check_token(&mut self, ctx: &egui::Context) {
        self.request_as_user(ctx, |url, token| Reply::Me(api::me(url, token)));
    }

    /// Runs an API call that needs the stored token.
    fn request_as_user(
        &mut self,
        ctx: &egui::Context,
        call: impl FnOnce(&str, &str) -> Reply + Send + 'static,
    ) {
        let url = self.config.server_url.clone();
        let Some(token) = self.config.token.clone() else {
            return;
        };
        self.request(ctx, move || call(&url, &token));
    }

    /// Keeps what belongs to another server apart from the one just logged in to (Q183).
    fn enter_server(&mut self) {
        self.store.set_server(Some(&self.config.server()));
        let elsewhere = self
            .store
            .adopt()
            .and_then(|()| self.store.runs_elsewhere());
        match elsewhere {
            // Its task does not exist here, so the entry ends and waits for its own server.
            Ok(true) => self.stop_timer(now()),
            Ok(false) => {}
            Err(e) => self.message = format!("Could not use the local database: {e}"),
        }
        self.projects = self.store.projects().unwrap_or_default();
    }

    fn log_out(&mut self) {
        // The time tracked so far belongs to the user who is leaving.
        self.stop_timer(now());
        // An answer still on its way belongs to the old login.
        self.pending = None;
        self.config.token = None;
        self.config.account = None;
        self.store.set_account(None);
        self.user = None;
        self.projects.clear();
        self.project = None;
        self.task = None;
        if let Err(e) = self.store.clear_projects() {
            self.message = format!("Could not clear the projects: {e}");
        }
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
                // Before the save, which is what lets the worker upload.
                self.enter_server();
                self.save();
                self.sync_at = 0;
                self.sync_when_due(ctx, now());
            }
            Reply::Login(Err(ApiError::Unauthorized)) => {
                self.message = "Invalid email or password".into()
            }
            Reply::Me(Ok(user)) => {
                // The server answers again, so an older "could not reach" no longer holds.
                self.message.clear();
                if self.config.account.as_deref() != Some(user.email.as_str()) {
                    self.config.account = Some(user.email.clone());
                    self.store.set_account(Some(&user.email));
                    self.save();
                }
                self.user = Some(user);
                self.request_as_user(ctx, |url, token| Reply::Projects(api::projects(url, token)));
            }
            Reply::Projects(Ok(projects)) => {
                if let Err(e) = self.store.save_projects(&projects) {
                    self.message = format!("Could not save the projects: {e}");
                }
                self.projects = projects;
                self.last_synced = Some(now());
            }
            Reply::TaskCreated(project_id, Ok(task)) => {
                let task_id = task.id;
                // Another name may have been typed while this one was on its way.
                if self.new_task.trim() == task.name {
                    self.new_task.clear();
                }
                if let Some(project) = self.projects.iter_mut().find(|p| p.id == project_id) {
                    project.tasks.push(task);
                }
                if self.project == Some(project_id) {
                    self.task = Some(task_id);
                }
                self.save_projects();
            }
            Reply::TaskCompleted(task_id, Ok(())) => {
                let mut tasks = self
                    .projects
                    .iter_mut()
                    .flat_map(|project| &mut project.tasks);
                if let Some(task) = tasks.find(|task| task.id == task_id) {
                    task.archived = true;
                }
                if self.task == Some(task_id) {
                    self.task = None;
                }
                self.save_projects();
            }
            Reply::Me(Err(ApiError::Unauthorized))
            | Reply::Projects(Err(ApiError::Unauthorized))
            | Reply::TaskCreated(_, Err(ApiError::Unauthorized))
            | Reply::TaskCompleted(_, Err(ApiError::Unauthorized)) => {
                self.log_out();
                self.message = "The server no longer accepts this login, log in again".into();
            }
            // The token is kept when the server is unreachable, the app must keep working offline.
            Reply::Login(Err(ApiError::Other(e)))
            | Reply::Me(Err(ApiError::Other(e)))
            | Reply::Projects(Err(ApiError::Other(e)))
            | Reply::TaskCreated(_, Err(ApiError::Other(e)))
            | Reply::TaskCompleted(_, Err(ApiError::Other(e))) => self.message = e,
        }
    }

    /// The login card: logo, email, password and one Log in button and the Change server link.
    fn login_form(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let busy = self.pending.is_some();
        // Loaded outside memory_mut: load_texture takes the same context lock and would deadlock.
        let id = egui::Id::new("logo");
        let logo = ctx
            .data(|data| data.get_temp::<egui::TextureHandle>(id))
            .unwrap_or_else(|| {
                let icon = theme::icon();
                let size = [icon.width as usize, icon.height as usize];
                let image = egui::ColorImage::from_rgba_unmultiplied(size, &icon.rgba);
                let texture = ctx.load_texture("logo", image, egui::TextureOptions::LINEAR);
                ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
                texture
            });
        ui.add(egui::Image::new(&logo).fit_to_exact_size(egui::vec2(56.0, 56.0)));
        ui.add_space(20.0);
        ui.label(
            egui::RichText::new("Log in to hivetime")
                .size(22.0)
                .strong(),
        );
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("Track time on your project tasks")
                .size(13.0)
                .color(theme::MUTED),
        );
        ui.add_space(28.0);
        ui.add_enabled_ui(!busy, |ui| {
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                let field =
                    |ui: &mut egui::Ui, name: &str, text: &mut String, hint: &str, secret: bool| {
                        let label =
                            ui.label(egui::RichText::new(name).size(13.0).color(theme::DIM));
                        let response = ui
                            .add(
                                egui::TextEdit::singleline(text)
                                    .password(secret)
                                    .hint_text(egui::RichText::new(hint).color(theme::MUTED))
                                    .margin(egui::Margin::symmetric(12, 11))
                                    .desired_width(f32::INFINITY),
                            )
                            .labelled_by(label.id);
                        theme::focus_ring(ui, &response);
                        response
                    };
                field(ui, "Email", &mut self.email, "you@example.com", false);
                ui.add_space(8.0);
                let password = field(ui, "Password", &mut self.password, "Your password", true);
                ui.add_space(16.0);
                let enter =
                    password.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                let label = if busy { "Logging in..." } else { "Log in" };
                let button =
                    filled_button(label, 44.0).min_size(egui::vec2(ui.available_width(), 44.0));
                // A button's text follows the layout's alignment; centred here.
                let clicked = ui.vertical_centered(|ui| ui.add(button).clicked()).inner;
                let mut opened = false;
                if !self.server_open {
                    let text = egui::RichText::new("Change server")
                        .size(12.0)
                        .color(theme::MUTED);
                    let link = egui::Button::new(text).frame(false).truncate();
                    opened = ui.vertical_centered(|ui| ui.add(link).clicked()).inner;
                    self.server_open = opened;
                }
                let mut server_enter = false;
                if self.server_open {
                    ui.add_space(8.0);
                    let hint = "http://192.168.1.10:8300";
                    let server = field(ui, "Server", &mut self.server, hint, false);
                    if opened {
                        server.request_focus();
                    }
                    server_enter = server.lost_focus()
                        && ui.input(|input| input.key_pressed(egui::Key::Enter));
                }
                if clicked || enter || server_enter {
                    self.log_in(ctx);
                }
            });
        });
        if !self.message.is_empty() {
            ui.add_space(14.0);
            ui.colored_label(theme::WARN, &self.message);
        }
    }

    /// Picks a task and starts the timer on it, ending whatever entry was running.
    fn start_task(&mut self, task_id: i64, now: i64) {
        self.task = Some(task_id);
        self.start_timer(now);
    }

    /// Shows a task in the right column; a running timer goes on untouched.
    fn pick_task(&mut self, task_id: i64) {
        self.task = Some(task_id);
    }

    /// Tasks of the picked project on the open tab, or the completed ones.
    fn shown_tasks(&self) -> Vec<&Task> {
        let picked = self.projects.iter().filter(|p| Some(p.id) == self.project);
        let tasks = picked.flat_map(|project| &project.tasks);
        tasks
            .filter(|task| task.archived == self.show_completed)
            .collect()
    }

    /// The project name and task of a task id, if it is in the cached projects.
    fn find_task(&self, task_id: i64) -> Option<(String, Task)> {
        self.projects.iter().find_map(|project| {
            let task = project.tasks.iter().find(|task| task.id == task_id)?;
            Some((project.name.clone(), task.clone()))
        })
    }

    /// Three columns as in the design: timer and projects, the project's tasks, the picked task.
    fn signed_in(&mut self, ctx: &egui::Context) {
        let now = now();
        let today = self.store.today_by_task(now).unwrap_or_default();
        let tracked = self.store.seconds_by_task(0, now).unwrap_or_default();
        egui::SidePanel::left("projects")
            .exact_width(280.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(theme::BG))
            .show(ctx, |ui| {
                egui::TopBottomPanel::bottom("account")
                    .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(20, 16)))
                    .show_inside(ui, |ui| self.account_footer(ui));
                egui::CentralPanel::default()
                    .frame(egui::Frame::new())
                    .show_inside(ui, |ui| {
                        self.idle_question(ui);
                        self.timer(ui);
                        section(ui, egui::Margin::symmetric(20, 14), |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("Today").size(13.0).color(theme::MUTED),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new(hours(today.values().sum()))
                                                .monospace()
                                                .size(14.0),
                                        );
                                    },
                                );
                            });
                        });
                        self.project_list(ui, &today);
                    });
            });
        egui::SidePanel::right("task")
            .exact_width(340.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::BG)
                    .inner_margin(egui::Margin::symmetric(24, 28)),
            )
            .show(ctx, |ui| self.task_detail(ctx, ui, &tracked));
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::BG)
                    .inner_margin(egui::Margin::symmetric(32, 28)),
            )
            .show(ctx, |ui| self.task_pane(ctx, ui, &tracked));
    }

    /// Closes the window; eframe then runs on_exit, which stops the timer (Q166).
    fn quit(&self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// Ctrl+Q quits from any screen, since tiling compositors draw no close button (Q166).
    fn quit_on_shortcut(&self, ctx: &egui::Context) {
        let ctrl_q = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Q);
        if ctx.input_mut(|input| input.consume_shortcut(&ctrl_q)) {
            self.quit(ctx);
        }
    }

    /// "Last synced", who is logged in, Log out and Quit, pinned to the bottom of the left column.
    fn account_footer(&mut self, ui: &mut egui::Ui) {
        let synced = self.last_synced.map_or("Not synced yet".into(), |at| {
            format!("Last synced {}", local_time(at))
        });
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(synced).size(12.0).color(theme::MUTED));
            if self.pending.is_some() {
                ui.spinner();
            }
        });
        for (server, count) in self.store.waiting_elsewhere().unwrap_or_default() {
            ui.add_space(6.0);
            let text = egui::RichText::new(waiting_notice(&server, count))
                .size(12.0)
                .color(theme::WARN);
            ui.add(egui::Label::new(text).wrap());
        }
        if let Some(version) = &self.update_available {
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(update::notice(version, update::is_setup()))
                        .size(12.0)
                        .color(theme::PRIMARY),
                )
                .wrap(),
            );
            #[cfg(any(windows, target_os = "macos"))]
            if update::is_setup() && ui.small_button("Download").clicked() {
                update::open_releases();
            }
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let (name, role) = match &self.user {
                Some(user) => (user.shown_name().to_owned(), format!("{:?}", user.role)),
                None => (
                    self.config.account.clone().unwrap_or_default(),
                    String::new(),
                ),
            };
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let out =
                    egui::Button::new(egui::RichText::new("Log out").size(13.0).color(theme::DIM))
                        .min_size(egui::vec2(0.0, 32.0));
                if ui.add(out).clicked() {
                    self.log_out();
                }
                let quit =
                    egui::Button::new(egui::RichText::new("Quit").size(13.0).color(theme::DIM))
                        .min_size(egui::vec2(0.0, 32.0));
                if ui
                    .add(quit)
                    .on_hover_text("Quit hivetime (Ctrl+Q)")
                    .clicked()
                {
                    self.quit(ui.ctx());
                }
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add(egui::Label::new(egui::RichText::new(name).size(13.0)).truncate());
                    ui.label(egui::RichText::new(role).size(12.0).color(theme::MUTED));
                });
            });
        });
    }

    /// The idle question of Q43, shown above the timer until answered.
    fn idle_question(&mut self, ui: &mut egui::Ui) {
        let Some(IdlePrompt { since, back, .. }) = self.idle_prompt else {
            return;
        };
        section(ui, egui::Margin::same(20), |ui| {
            let text = format!(
                "You were idle {} min ({} to {}).",
                (back - since) / 60,
                local_time(since),
                local_time(back)
            );
            ui.label(egui::RichText::new(text).strong().color(theme::PRIMARY));
            ui.horizontal_wrapped(|ui| {
                if ui.add(filled_button("Keep", 32.0)).clicked() {
                    self.answer_idle(IdleAnswer::Keep, now());
                }
                if ui.button("Drop and continue").clicked() {
                    self.answer_idle(IdleAnswer::DropAndContinue, now());
                }
                if ui.button("Drop and stop").clicked() {
                    self.answer_idle(IdleAnswer::DropAndStop, now());
                }
            });
        });
    }

    /// The clock with the square start/stop button, and what it tracks.
    fn timer(&mut self, ui: &mut egui::Ui) {
        let running = self
            .running
            .as_ref()
            .map(|running| (running.task_id, now() - running.started_at));
        if running.is_some() {
            // The clock on screen moves once a second.
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
        let shown = running
            .map(|(task_id, _)| task_id)
            .or(self.task)
            .and_then(|id| self.find_task(id));
        section(ui, egui::Margin::same(20), |ui| {
            ui.horizontal(|ui| {
                let color = if running.is_some() {
                    theme::PRIMARY
                } else {
                    theme::FG
                };
                let seconds = running.map_or(0, |(_, seconds)| seconds);
                ui.label(
                    egui::RichText::new(clock(seconds))
                        .monospace()
                        .size(28.0)
                        .color(color),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (fill, label) = if running.is_some() {
                        (theme::FG, "Stop timer")
                    } else {
                        (theme::PRIMARY, "Start timer")
                    };
                    let enabled = running.is_some() || self.task.is_some();
                    let icon = if running.is_some() {
                        Icon::Pause
                    } else {
                        Icon::Play
                    };
                    if icon_button(ui, 44.0, icon, fill, fill, theme::BG, enabled, label).clicked()
                    {
                        if running.is_some() {
                            self.stop_timer(now());
                        } else {
                            self.start_timer(now());
                        }
                    }
                });
            });
            ui.add_space(14.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            match shown {
                Some((project, task)) => {
                    ui.add(egui::Label::new(egui::RichText::new(task.name).strong()).truncate());
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(project).size(13.0).color(theme::MUTED),
                        )
                        .truncate(),
                    );
                }
                // A running entry on a task no longer cached still says which task it is.
                None => match running {
                    Some((task_id, _)) => {
                        ui.label(egui::RichText::new(self.task_label(task_id)).strong());
                    }
                    None => {
                        ui.label(egui::RichText::new("Pick a task to track").color(theme::MUTED));
                    }
                },
            }
        });
    }

    /// Organization name, search, and every project with the time tracked on it today.
    fn project_list(&mut self, ui: &mut egui::Ui, today: &HashMap<i64, i64>) {
        let margin = egui::Margin {
            left: 12,
            right: 12,
            top: 20,
            bottom: 12,
        };
        egui::Frame::new().inner_margin(margin).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            if let Some(user) = &self.user {
                let name = egui::RichText::new(user.organization.name.to_uppercase())
                    .size(11.0)
                    .extra_letter_spacing(0.9)
                    .color(theme::MUTED);
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.label(name);
                });
            }
            let search = ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text(
                        egui::RichText::new("Search projects")
                            .size(13.0)
                            .color(theme::MUTED),
                    )
                    .font(egui::FontId::proportional(13.0))
                    .margin(egui::Margin::symmetric(10, 8))
                    .desired_width(f32::INFINITY),
            );
            theme::focus_ring(ui, &search);
            let rows: Vec<_> = self
                .shown_projects()
                .into_iter()
                .map(|project| {
                    let seconds = project
                        .tasks
                        .iter()
                        .filter_map(|task| today.get(&task.id))
                        .sum::<i64>();
                    (project.id, project.name.clone(), seconds)
                })
                .collect();
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    for (id, name, seconds) in rows {
                        let picked = self.project == Some(id);
                        let row = ui.allocate_response(
                            egui::vec2(ui.available_width(), 40.0),
                            egui::Sense::click(),
                        );
                        row.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::WidgetType::SelectableLabel,
                                true,
                                picked,
                                &name,
                            )
                        });
                        let painter = ui.painter_at(row.rect);
                        if picked || row.hovered() || row.has_focus() {
                            painter.rect_filled(
                                row.rect,
                                0,
                                if picked {
                                    theme::CARD_HOVER
                                } else {
                                    theme::CARD
                                },
                            );
                        }
                        if picked || row.has_focus() {
                            let bar = egui::Rect::from_min_size(
                                row.rect.min,
                                egui::vec2(2.0, row.rect.height()),
                            );
                            painter.rect_filled(bar, 0, theme::FG);
                        }
                        let (color, time_color) = if picked {
                            (theme::WHITE, theme::FG)
                        } else {
                            (theme::DIM, theme::MUTED)
                        };
                        let name_rect = row
                            .rect
                            .shrink2(egui::vec2(10.0, 0.0))
                            .with_max_x(row.rect.right() - 56.0);
                        let galley = painter.layout(
                            name.clone(),
                            egui::FontId::proportional(14.0),
                            color,
                            name_rect.width(),
                        );
                        let galley_pos = egui::pos2(
                            name_rect.left(),
                            row.rect.center().y - galley.size().y / 2.0,
                        );
                        ui.painter_at(name_rect).galley(galley_pos, galley, color);
                        painter.text(
                            row.rect.right_center() - egui::vec2(8.0, 0.0),
                            egui::Align2::RIGHT_CENTER,
                            hours(seconds),
                            egui::FontId::monospace(12.0),
                            time_color,
                        );
                        if row.clicked() && !picked {
                            self.project = Some(id);
                            self.task = None;
                            self.show_completed = false;
                        }
                    }
                });
        });
    }

    /// The picked project's tasks: tabs, add a task, and the table with a play button per row.
    fn task_pane(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, tracked: &HashMap<i64, i64>) {
        let Some(project) = self
            .projects
            .iter()
            .find(|p| Some(p.id) == self.project)
            .cloned()
        else {
            ui.label(egui::RichText::new("Tasks").size(12.0).color(theme::MUTED));
            ui.label(
                egui::RichText::new("Pick a project on the left")
                    .size(20.0)
                    .strong(),
            );
            ui.colored_label(theme::WARN, &self.message);
            return;
        };
        let open = project.tasks.iter().filter(|task| !task.archived).count();
        let header = ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.label(egui::RichText::new("Tasks").size(12.0).color(theme::MUTED));
                ui.label(egui::RichText::new(&project.name).size(20.0).strong());
                ui.add_space(10.0);
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Max), |ui| {
                ui.spacing_mut().item_spacing.x = 20.0;
                let mut underlined = None;
                for (label, completed) in [
                    ("Completed".to_string(), true),
                    (format!("Open {open}"), false),
                ] {
                    let picked = self.show_completed == completed;
                    let response = tab(ui, &label, picked);
                    if response.clicked() {
                        self.show_completed = completed;
                    }
                    if picked || response.has_focus() {
                        underlined = Some(response.rect.x_range());
                    }
                }
                underlined
            })
            .inner
        });
        // The picked tab's underline lies on the header line itself, as in the design.
        let line = header.response.rect;
        let painter = ui.painter();
        painter.hline(
            line.x_range(),
            line.bottom(),
            egui::Stroke::new(1.0_f32, theme::BORDER),
        );
        if let Some(x_range) = header.inner {
            painter.hline(
                x_range,
                line.bottom(),
                egui::Stroke::new(1.0_f32, theme::FG),
            );
        }
        ui.add_space(20.0);
        let busy = self.pending.is_some();
        if !self.show_completed {
            ui.horizontal(|ui| {
                let field = ui.add(
                    egui::TextEdit::singleline(&mut self.new_task)
                        .hint_text(
                            egui::RichText::new("Add a task and press Enter").color(theme::MUTED),
                        )
                        .margin(egui::Margin::symmetric(12, 11))
                        .desired_width(ui.available_width() - 104.0),
                );
                theme::focus_ring(ui, &field);
                let enter =
                    field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                let ready = !busy && !self.new_task.trim().is_empty();
                let add = ui.add_enabled(ready, filled_button("Add task", 40.0));
                if (add.clicked() || enter) && ready {
                    self.create_task(ctx);
                }
            });
            ui.add_space(20.0);
        }
        if !self.message.is_empty() {
            ui.colored_label(theme::WARN, &self.message);
        }
        self.task_table(ui, tracked);
    }

    /// The task table: play button, name, time tracked on this computer, last update.
    fn task_table(&mut self, ui: &mut egui::Ui, tracked: &HashMap<i64, i64>) {
        let columns =
            |rect: egui::Rect| (rect.left() + 48.0, rect.right() - 118.0, rect.right() - 8.0);
        let head = ui.allocate_space(egui::vec2(ui.available_width(), 34.0)).1;
        let (name_x, tracked_x, updated_x) = columns(head);
        let small = egui::FontId::proportional(11.0);
        let painter = ui.painter();
        painter.text(
            egui::pos2(name_x, head.center().y),
            egui::Align2::LEFT_CENTER,
            "TASK",
            small.clone(),
            theme::MUTED,
        );
        painter.text(
            egui::pos2(tracked_x, head.center().y),
            egui::Align2::RIGHT_CENTER,
            "TRACKED",
            small.clone(),
            theme::MUTED,
        );
        painter.text(
            egui::pos2(updated_x, head.center().y),
            egui::Align2::RIGHT_CENTER,
            "UPDATED",
            small,
            theme::MUTED,
        );
        painter.hline(
            head.x_range(),
            head.bottom(),
            egui::Stroke::new(1.0_f32, theme::BORDER),
        );
        let tasks: Vec<Task> = self.shown_tasks().into_iter().cloned().collect();
        if tasks.is_empty() {
            ui.add_space(16.0);
            let empty = if self.show_completed {
                "No completed tasks yet"
            } else {
                "No open tasks. Add one above."
            };
            ui.label(egui::RichText::new(empty).color(theme::MUTED));
            return;
        }
        let active = self.running.as_ref().map(|running| running.task_id);
        ui.spacing_mut().item_spacing.y = 0.0;
        // The list scrolls on its own, so the header and the add field stay in sight.
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .show(ui, |ui| {
                for task in &tasks {
                    let picked = self.task == Some(task.id);
                    let running = active == Some(task.id);
                    let row = ui.allocate_response(
                        egui::vec2(ui.available_width(), 44.0),
                        egui::Sense::click(),
                    );
                    row.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            true,
                            picked,
                            &task.name,
                        )
                    });
                    let painter = ui.painter_at(row.rect);
                    if picked || row.hovered() || row.has_focus() {
                        painter.rect_filled(row.rect, 0, theme::CARD);
                    }
                    if picked || row.has_focus() {
                        painter.rect_filled(
                            egui::Rect::from_min_size(
                                row.rect.min,
                                egui::vec2(2.0, row.rect.height()),
                            ),
                            0,
                            theme::FG,
                        );
                    }
                    painter.hline(
                        row.rect.x_range(),
                        row.rect.bottom() - 0.5,
                        egui::Stroke::new(1.0_f32, theme::ROW_LINE),
                    );
                    let (name_x, tracked_x, updated_x) = columns(row.rect);
                    let name_rect =
                        egui::Rect::from_x_y_ranges(name_x..=tracked_x - 100.0, row.rect.y_range());
                    let color = if picked { theme::WHITE } else { theme::SOFT };
                    let galley = painter.layout(
                        task.name.clone(),
                        egui::FontId::proportional(14.0),
                        color,
                        f32::INFINITY,
                    );
                    let at = egui::pos2(
                        name_rect.left(),
                        row.rect.center().y - galley.size().y / 2.0,
                    );
                    ui.painter_at(name_rect).galley(at, galley, color);
                    let time_color = if running {
                        theme::PRIMARY
                    } else {
                        theme::MUTED
                    };
                    let seconds = tracked.get(&task.id).copied().unwrap_or(0);
                    painter.text(
                        egui::pos2(tracked_x, row.rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        hours(seconds),
                        egui::FontId::monospace(13.0),
                        time_color,
                    );
                    painter.text(
                        egui::pos2(updated_x, row.rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        month_day(&task.updated_at, false),
                        egui::FontId::proportional(13.0),
                        theme::MUTED,
                    );
                    if row.clicked() {
                        self.pick_task(task.id);
                    }
                    if self.show_completed {
                        continue;
                    }
                    // The play button sits on the row and wins its own clicks.
                    let play = egui::Rect::from_center_size(
                        egui::pos2(row.rect.left() + 21.0, row.rect.center().y),
                        egui::vec2(26.0, 26.0),
                    );
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(play));
                    let (fill, stroke, icon, label) = if running {
                        (
                            theme::PRIMARY,
                            theme::PRIMARY,
                            Icon::Pause,
                            format!("Stop timer on {}", task.name),
                        )
                    } else {
                        let dim = if row.hovered() || row.has_focus() {
                            1.0
                        } else {
                            0.4
                        };
                        (
                            egui::Color32::TRANSPARENT,
                            egui::Color32::from_gray(0x33).gamma_multiply(dim),
                            Icon::Play,
                            format!("Start timer on {}", task.name),
                        )
                    };
                    let glyph = if running { theme::BG } else { theme::FG };
                    if icon_button(&mut child, 26.0, icon, fill, stroke, glyph, true, &label)
                        .clicked()
                    {
                        if running {
                            self.stop_timer(now());
                        } else {
                            self.start_task(task.id, now());
                        }
                    }
                }
            });
    }

    /// The picked task: Start or Stop, Complete, time tracked, last update and description.
    fn task_detail(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, tracked: &HashMap<i64, i64>) {
        let Some((project, task)) = self.task.and_then(|id| self.find_task(id)) else {
            ui.label(egui::RichText::new("Pick a task to see it here").color(theme::MUTED));
            return;
        };
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.add(
            egui::Label::new(egui::RichText::new(project).size(12.0).color(theme::MUTED))
                .truncate(),
        );
        ui.add(egui::Label::new(egui::RichText::new(&task.name).size(18.0).strong()).wrap());
        ui.add_space(18.0);
        let running = self
            .running
            .as_ref()
            .is_some_and(|running| running.task_id == task.id);
        let busy = self.pending.is_some();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if !task.archived {
                let label = if running { "Stop timer" } else { "Start timer" };
                let width = ui.available_width() - 108.0;
                let start = filled_button(label, 40.0).min_size(egui::vec2(width, 40.0));
                if ui.add(start).clicked() {
                    if running {
                        self.stop_timer(now());
                    } else {
                        self.start_task(task.id, now());
                    }
                }
                // A running task is stopped first, so its time entry does not point at a completed task mid-way.
                let complete = egui::Button::new("Complete").min_size(egui::vec2(100.0, 40.0));
                if ui.add_enabled(!busy && !running, complete).clicked() {
                    self.complete_task(ctx, task.id);
                }
            } else {
                ui.label(egui::RichText::new("Completed").color(theme::MUTED));
            }
        });
        ui.add_space(18.0);
        let seconds = tracked.get(&task.id).copied().unwrap_or(0);
        let rows = [
            ("Tracked", hours(seconds), true),
            ("Updated", month_day(&task.updated_at, true), false),
        ];
        let top = ui.cursor().top();
        ui.painter().hline(
            ui.max_rect().x_range(),
            top,
            egui::Stroke::new(1.0_f32, theme::BORDER),
        );
        for (term, value, mono) in rows {
            let line = ui.horizontal(|ui| {
                ui.set_min_height(42.0);
                ui.label(egui::RichText::new(term).size(13.0).color(theme::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let text = egui::RichText::new(value).size(13.0);
                    ui.label(if mono { text.monospace() } else { text });
                });
            });
            let rect = line.response.rect;
            ui.painter().hline(
                rect.x_range(),
                rect.bottom() + 3.0,
                egui::Stroke::new(1.0_f32, theme::BORDER),
            );
        }
        ui.add_space(24.0);
        ui.label(
            egui::RichText::new("Description")
                .size(12.0)
                .color(theme::MUTED),
        );
        // shortcut: read-only; editing descriptions in the app needs a server rule for Members first.
        egui::Frame::new()
            .stroke(egui::Stroke::new(1.0_f32, theme::BORDER_STRONG))
            .corner_radius(theme::RADIUS)
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(100.0);
                match task.description.as_deref() {
                    Some(text) => ui.label(text),
                    None => ui.label(egui::RichText::new("No description").color(theme::MUTED)),
                };
            });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.quit_on_shortcut(ctx);
        let events: Vec<_> = self
            .idle_events
            .iter()
            .flat_map(Receiver::try_iter)
            .collect();
        let asked = self.idle_prompt.is_some();
        for event in events {
            self.on_idle(event);
        }
        if !asked && self.idle_prompt.is_some() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if now() >= self.flush_at {
            // shortcut: active seconds reach the disk once a minute, so a crash loses up to a minute of them.
            self.flush_activity(now());
            self.flush_at = now() + SYNC_EVERY;
        }
        match self.pending.as_ref().map(Receiver::try_recv) {
            Some(Ok(reply)) => {
                self.pending = None;
                self.handle(ctx, reply);
            }
            Some(Err(TryRecvError::Disconnected)) => self.pending = None,
            _ => {}
        }
        if let Some(message) = self
            .worker_messages
            .iter()
            .flat_map(Receiver::try_iter)
            .last()
        {
            self.on_worker_message(message, now());
        }
        self.take_updates();
        self.sync_when_due(ctx, now());
        ctx.request_repaint_after(Duration::from_secs(SYNC_EVERY as u64));
        if self.config.token.is_some() {
            self.signed_in(ctx);
            return;
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG))
            .show(ctx, |ui| {
                // The card is about 400 px tall; this centres it in the window.
                ui.add_space(((ui.available_height() - 400.0) / 2.0).max(24.0));
                ui.vertical_centered(|ui| {
                    ui.set_max_width(340.0);
                    self.login_form(ctx, ui);
                });
            });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // A closed app tracks nothing, so the time entry ends here.
        self.stop_timer(now());
    }
}

/// Takes the screenshots and uploads on a thread of its own: a hidden window gets no repaints, so update() would stop them.
struct Worker {
    config_path: PathBuf,
    /// Its own connection to the window's database.
    store: Store,
    /// The block the next screenshot is planned for and its moment (Q102).
    next_shot: Option<(i64, i64)>,
    /// Unix second the next heartbeat is due at.
    beat_at: i64,
    /// The running entry last reported to the server and the second its next report is due (Q185).
    report: Option<(String, i64)>,
}

impl Worker {
    fn new(config_path: PathBuf, store_path: &Path) -> rusqlite::Result<Self> {
        Ok(Self {
            config_path,
            store: Store::open(store_path)?,
            next_shot: None,
            beat_at: 0,
            report: None,
        })
    }

    /// Saves a heartbeat when one is due, so a crash is noticed at the next start (Q178).
    fn beat(&mut self, now: i64) -> Result<(), ApiError> {
        if now >= self.beat_at {
            self.store.beat(now).map_err(local)?;
            self.beat_at = now + BEAT_EVERY;
        }
        Ok(())
    }

    /// Whether a screenshot is due: once per 10-minute block, at a random moment of its tracked part (Q102).
    fn shot_due(&mut self, now: i64) -> bool {
        // The window starts and stops the timer; the worker sees it in the database.
        let Ok(Some(running)) = self.store.running() else {
            return false;
        };
        let block = now - now.rem_euclid(activity::BLOCK);
        // shortcut: the plan lives in memory, so a restart mid-block may take a second screenshot in it; keep it in the store if that matters.
        if self.next_shot.map(|(planned, _)| planned) != Some(block) {
            let random = uuid::Uuid::new_v4().as_u128() as u64;
            let at = screenshot::moment(block, running.started_at, random);
            self.next_shot = Some((block, at));
        }
        let due = self.next_shot.is_some_and(|(_, at)| now >= at);
        if due {
            self.next_shot = Some((block, i64::MAX));
        }
        due
    }

    /// Takes a screenshot when one is due and queues it; false when capture failed or no entry ran then (Q103).
    fn shoot(
        &mut self,
        now: i64,
        capture: impl FnOnce() -> Option<Vec<Vec<u8>>>,
    ) -> Result<bool, ApiError> {
        let Some(monitors) = self.shot_due(now).then(capture).flatten() else {
            return Ok(false);
        };
        // An entry cut at an older heartbeat would leave this screenshot outside, and the server refuses it.
        self.store.beat(now).map_err(local)?;
        // The shared moment is what makes them one screenshot on the web (Q189).
        for jpeg in &monitors {
            if !self.store.add_screenshot(now, jpeg).map_err(local)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn upload(&mut self) -> Result<(), ApiError> {
        self.upload_at(now())
    }

    /// Uploads the stopped time entries with their activity, reports the running one, then uploads the screenshots
    /// of entries the server has (Q106, Q185).
    fn upload_at(&mut self, now: i64) -> Result<(), ApiError> {
        // Read every round: the window logs in and out.
        let config = Config::load(&self.config_path);
        let Some(token) = config.token.as_deref() else {
            return Ok(());
        };
        let url = &config.server_url;
        self.store.set_account(config.account.as_deref());
        self.store.set_server(Some(&config.server()));
        let mut refused = false;
        for entry in self.store.unsynced().map_err(local)? {
            if api::upload_entry(url, token, &entry)? {
                self.store.mark_synced(&entry.client_id).map_err(local)?;
            } else {
                // The entry is not lost: it is offered to the server again at every round.
                refused = true;
            }
        }
        let (reported, ended) = self.report_running(url, token, now)?;
        for shot in self
            .store
            .unsynced_screenshots(reported.as_deref())
            .map_err(local)?
        {
            // A refused screenshot goes too: its entry was deleted or cut, so the server will never take it.
            api::upload_screenshot(url, token, &shot)?;
            self.store
                .forget_screenshot(&shot.client_id)
                .map_err(local)?;
        }
        if ended {
            return Err(ApiError::Other(TIMER_ENDED.into()));
        }
        if refused {
            return Err(ApiError::Other(
                "The server refused a time entry, it stays on this computer".into(),
            ));
        }
        Ok(())
    }

    /// Reports the running entry at its start and then once a minute (Q185).
    ///
    /// Gives the entry's client id when the server took a report now, and whether the server has ended it (Q186).
    fn report_running(
        &mut self,
        url: &str,
        token: &str,
        now: i64,
    ) -> Result<(Option<String>, bool), ApiError> {
        let Some(entry) = self.store.running_entry(now).map_err(local)? else {
            return Ok((None, false));
        };
        if matches!(&self.report, Some((id, due)) if *id == entry.client_id && now < *due) {
            return Ok((None, false));
        }
        let reported = api::report_running(url, token, &entry)?;
        self.report = Some((entry.client_id.clone(), now + SYNC_EVERY));
        Ok(match reported {
            None => (None, false),
            Some(reported) if reported.running => (Some(entry.client_id), false),
            Some(reported) => {
                let ended = self
                    .store
                    .end_running(&entry.client_id, &reported.stopped_at);
                (None, ended.map_err(local)?)
            }
        })
    }

    /// Seconds to sleep: until the planned screenshot moment, at most WORK_EVERY.
    fn wait(&self, now: i64) -> i64 {
        match self.next_shot {
            Some((_, at)) if at > now => (at - now).min(WORK_EVERY),
            _ => WORK_EVERY,
        }
    }
}

/// Says that time tracked on another server is still on this computer (Q183).
fn waiting_notice(server: &str, count: i64) -> String {
    if count == 1 {
        format!("1 time entry waits for {server}. Log in there to upload it.")
    } else {
        format!("{count} time entries wait for {server}. Log in there to upload them.")
    }
}

/// A local database error, as text for the user.
fn local(e: rusqlite::Error) -> ApiError {
    ApiError::Other(format!("Could not use the local database: {e}"))
}

/// A Unix second as the local `HH:MM` the user sees on their clock.
fn local_time(seconds: i64) -> String {
    // The bundled SQLite knows the system timezone on every system, the same way the store finds local midnight.
    rusqlite::Connection::open_in_memory()
        .and_then(|db| {
            db.query_row(
                "SELECT strftime('%H:%M', ?1, 'unixepoch', 'localtime')",
                [seconds],
                |row| row.get(0),
            )
        })
        .unwrap_or_else(|_| clock(seconds % 86_400)[..5].to_string())
}

/// A padded block of the left column with a 1 px line under it.
fn section<R>(ui: &mut egui::Ui, margin: egui::Margin, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let inner = egui::Frame::new().inner_margin(margin).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    });
    let rect = inner.response.rect;
    ui.painter().hline(
        rect.x_range(),
        rect.bottom(),
        egui::Stroke::new(1.0_f32, theme::BORDER),
    );
    inner.inner
}

/// The light filled button of the design, for the main action of a block.
fn filled_button(label: &str, height: f32) -> egui::Button<'static> {
    let text = egui::RichText::new(label.to_string())
        .strong()
        .color(theme::BG);
    egui::Button::new(text)
        .fill(theme::FG)
        .stroke(egui::Stroke::new(1.0_f32, theme::FG))
        .min_size(egui::vec2(0.0, height))
}

/// A text tab; the caller draws the underline of the picked one on the header line.
fn tab(ui: &mut egui::Ui, label: &str, picked: bool) -> egui::Response {
    let color = if picked { theme::FG } else { theme::MUTED };
    let button = egui::Button::new(egui::RichText::new(label).size(13.0).color(color))
        .frame(false)
        .min_size(egui::vec2(0.0, 40.0));
    ui.add(button)
}

/// The icon drawn on a timer button.
#[derive(Clone, Copy)]
enum Icon {
    Play,
    Pause,
}

/// A square button with a drawn play or pause icon; drawn shapes need no font glyph.
#[allow(clippy::too_many_arguments)]
fn icon_button(
    ui: &mut egui::Ui,
    size: f32,
    icon: Icon,
    fill: egui::Color32,
    stroke: egui::Color32,
    glyph: egui::Color32,
    enabled: bool,
    label: &str,
) -> egui::Response {
    let fade = if enabled { 1.0 } else { 0.4 };
    // Allocated at an exact size: egui's Button stretches to its minimum height and padding.
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), sense);
    let response = response.on_hover_text(label);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    // About a quarter of the side: a soft square, 10 px on the 44 px timer button.
    let radius = (size * 0.23).round() as u8;
    let lift = if enabled && response.hovered() {
        1.15
    } else {
        1.0
    };
    ui.painter().rect(
        rect,
        radius,
        fill.gamma_multiply(fade * lift),
        egui::Stroke::new(1.0_f32, stroke.gamma_multiply(fade)),
        egui::StrokeKind::Inside,
    );
    let (c, h) = (response.rect.center(), size * 0.16);
    let color = glyph.gamma_multiply(fade);
    let painter = ui.painter();
    match icon {
        Icon::Play => {
            let points = vec![
                c + egui::vec2(-0.6 * h, -h),
                c + egui::vec2(h, 0.0),
                c + egui::vec2(-0.6 * h, h),
            ];
            painter.add(egui::Shape::convex_polygon(
                points,
                color,
                egui::Stroke::NONE,
            ));
        }
        Icon::Pause => {
            for (left, right) in [(-0.85, -0.2), (0.2, 0.85)] {
                let bar = egui::Rect::from_min_max(
                    c + egui::vec2(left * h, -h),
                    c + egui::vec2(right * h, h),
                );
                painter.rect_filled(bar, 0, color);
            }
        }
    }
    if response.has_focus() {
        painter.rect_stroke(
            response.rect.expand(2.0),
            radius + 2,
            egui::Stroke::new(1.0_f32, theme::FG),
            egui::StrokeKind::Outside,
        );
    }
    response
}

/// A server date as `Dec 8`, or `Dec 8, 2026` with the year.
fn month_day(stamp: &Option<String>, with_year: bool) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    // shortcut: the UTC date; switch to local time if people near midnight find it confusing.
    let parts = stamp.as_deref().and_then(|stamp| {
        let year = stamp.get(..4)?;
        let month: usize = stamp.get(5..7)?.parse().ok()?;
        let day: u32 = stamp.get(8..10)?.parse().ok()?;
        Some((year.to_string(), MONTHS.get(month.checked_sub(1)?)?, day))
    });
    match parts {
        Some((year, month, day)) if with_year => format!("{month} {day}, {year}"),
        Some((_, month, day)) => format!("{month} {day}"),
        None => "-".into(),
    }
}

/// Seconds as `H:MM`, Hubstaff's form for today's totals.
fn hours(seconds: i64) -> String {
    format!("{}:{:02}", seconds / 3600, seconds / 60 % 60)
}

/// Tracked seconds as `HH:MM:SS`.
fn clock(seconds: i64) -> String {
    let seconds = seconds.max(0);
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

/// The system time in Unix seconds, the form time entries are stored in.
fn now() -> i64 {
    let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH);
    since_epoch.map_or(0, |since_epoch| since_epoch.as_secs() as i64)
}

/// Window options. Vsync is off: egui only paints on input or a timer, and a vsync swap
/// blocks the main thread whenever Hyprland holds back frame callbacks.
fn native_options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("hivetime")
            .with_icon(theme::icon())
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([1000.0, 600.0]),
        vsync: false,
        ..Default::default()
    }
}

/// Holds a named mutex until the app ends, so the setup program waits for it to be closed (Q181).
#[cfg(windows)]
fn tell_setup_it_runs() {
    use windows_sys::Win32::System::Threading::CreateMutexW;
    // The same name as AppMutex in installer/hivetime.iss.
    let name: Vec<u16> = "hivetime-running\0".encode_utf16().collect();
    // SAFETY: the name ends in a zero; the handle is left open on purpose and Windows closes it at exit.
    unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
}

fn main() -> eframe::Result {
    // hivetime.sh reads this to tell which release is installed.
    if std::env::args().any(|arg| arg == "--version") {
        println!("hivetime {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    #[cfg(windows)]
    tell_setup_it_runs();
    eframe::run_native(
        "hivetime",
        native_options(),
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            let mut app = App::new(config::path(), store::path())?;
            let (ctx, timer_on) = (cc.egui_ctx.clone(), app.timer_on.clone());
            let mut idle_since = None;
            let events = activity::watch(move |event| {
                ctx.request_repaint();
                // A hidden window gets no frames, so the idle thread tells the user itself.
                match event {
                    IdleEvent::Idle(at) => idle_since = Some(at),
                    IdleEvent::Resumed(at) => {
                        let away = idle_since.take().map_or(0, |since| at - since);
                        if away >= IDLE_LIMIT && timer_on.load(Ordering::Relaxed) {
                            let text = format!(
                                "You were idle {} min. Open hivetime to keep or drop it.",
                                away / 60
                            );
                            notify::show(&text);
                        }
                    }
                }
            });
            if let Some(events) = events {
                app.idle_events = Some(events);
                app.enable_activity(now());
            }
            let mut worker = Worker::new(config::path(), &store::path())?;
            let (sender, messages) = mpsc::channel();
            let ctx = cc.egui_ctx.clone();
            thread::spawn(move || {
                loop {
                    let beat = worker.beat(now());
                    let shot = worker.shoot(now(), screenshot::capture);
                    if shot == Ok(true) {
                        screenshot::notify();
                    }
                    for result in [beat, shot.map(|_| ()), worker.upload()] {
                        // A rejected token is left to the window's own check: acting here could log out a newer login.
                        if let Err(ApiError::Other(e)) = result {
                            // The window is often hidden, and time would go on untracked.
                            if e == TIMER_ENDED {
                                notify::show(&e);
                            }
                            let _ = sender.send(e);
                            ctx.request_repaint();
                        }
                    }
                    thread::sleep(Duration::from_secs(worker.wait(now()) as u64));
                }
            });
            app.worker_messages = Some(messages);
            let ctx = cc.egui_ctx.clone();
            app.update_events = Some(update::watch(move || ctx.request_repaint()));
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::sync::Mutex;

    use super::*;
    use crate::api::{Organization, Role, Task};
    use crate::store::Store;

    /// An app with no time entries whose config file holds `token`, pointed at a server nothing listens on.
    fn app(name: &str, token: Option<&str>) -> App {
        let dir = std::env::temp_dir().join(format!("hivetime-app-{}-{name}", std::process::id()));
        // A leftover of an older run with the same process id would bring its time entries along.
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        Config {
            server_url: "http://127.0.0.1:9".into(),
            token: token.map(Into::into),
            account: None,
        }
        .save(&path)
        .unwrap();
        App::new(path, dir.join("hivetime.db")).unwrap()
    }

    fn db_path(app: &App) -> PathBuf {
        app.config_path.with_file_name("hivetime.db")
    }

    /// What the app has written to disk.
    fn stored(app: &App) -> Store {
        let mut store = Store::open(&db_path(app)).unwrap();
        store.set_server(Some(&app.config.server()));
        store
    }

    /// The app started again on the same files, without a clean exit before.
    fn restarted(app: App) -> App {
        let db = db_path(&app);
        App::new(app.config_path, db).unwrap()
    }

    fn unreachable() -> ApiError {
        ApiError::Other("Could not reach the server".into())
    }

    fn user() -> User {
        User {
            email: "owner@example.com".into(),
            name: None,
            role: Role::Owner,
            organization: Organization {
                name: "Hive".into(),
            },
        }
    }

    fn projects() -> Vec<Project> {
        vec![Project {
            id: 1,
            name: "Website".into(),
            archived: false,
            tasks: vec![Task {
                id: 11,
                name: "Design".into(),
                archived: false,
                ..Default::default()
            }],
        }]
    }

    /// An app whose timer was started on task 11 at second 1000.
    fn tracking(name: &str) -> App {
        let mut app = app(name, Some("tok-123"));
        app.task = Some(11);
        app.start_timer(1000);
        app
    }

    #[test]
    fn a_known_token_asks_for_the_projects() {
        let mut app = app("asks-projects", Some("tok-123"));
        app.handle(&egui::Context::default(), Reply::Me(Ok(user())));
        assert!(app.pending.is_some());
    }

    #[test]
    fn projects_from_the_server_are_offered() {
        let mut app = app("offered", Some("tok-123"));
        app.handle(&egui::Context::default(), Reply::Projects(Ok(projects())));
        assert_eq!(app.projects, projects());
    }

    #[test]
    fn projects_from_the_server_are_cached_on_disk() {
        let mut app = app("cached", Some("tok-123"));
        app.handle(&egui::Context::default(), Reply::Projects(Ok(projects())));
        assert_eq!(stored(&app).projects().unwrap(), projects());
    }

    #[test]
    fn cached_projects_are_offered_after_a_restart() {
        let mut app = app("cache-restart", Some("tok-123"));
        app.handle(&egui::Context::default(), Reply::Projects(Ok(projects())));
        assert_eq!(restarted(app).projects, projects());
    }

    #[test]
    fn cached_projects_stay_when_the_server_is_unreachable() {
        let mut app = app("cache-offline", Some("tok-123"));
        app.handle(&egui::Context::default(), Reply::Projects(Ok(projects())));
        app.handle(
            &egui::Context::default(),
            Reply::Projects(Err(unreachable())),
        );
        assert_eq!(app.projects, projects());
        assert_eq!(app.message, "Could not reach the server");
        assert_eq!(app.config.token.as_deref(), Some("tok-123"));
    }

    #[test]
    fn a_token_rejected_on_the_projects_call_is_forgotten_on_disk() {
        let mut app = app("projects-rejected", Some("tok-123"));
        app.handle(
            &egui::Context::default(),
            Reply::Projects(Err(ApiError::Unauthorized)),
        );
        assert_eq!(app.config.token, None);
        assert_eq!(Config::load(&app.config_path).token, None);
        assert!(!app.message.is_empty());
    }

    #[test]
    fn start_saves_a_running_entry_on_the_picked_task() {
        let app = tracking("start");
        let running = Running {
            task_id: 11,
            started_at: 1000,
        };
        assert_eq!(app.running, Some(running.clone()));
        assert_eq!(stored(&app).running().unwrap(), Some(running));
    }

    #[test]
    fn start_without_a_picked_task_does_nothing() {
        let mut app = app("start-no-task", Some("tok-123"));
        app.start_timer(1000);
        assert_eq!(app.running, None);
        assert_eq!(stored(&app).entries().unwrap(), vec![]);
    }

    #[test]
    fn stop_saves_the_time_entry() {
        let mut app = tracking("stop");
        app.stop_timer(1060);
        assert_eq!(app.running, None);
        let entries = stored(&app).entries().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(
            (
                entries[0].task_id,
                entries[0].started_at,
                entries[0].stopped_at
            ),
            (11, 1000, Some(1060))
        );
    }

    #[test]
    fn the_timer_works_with_no_network() {
        let mut app = app("no-network", Some("tok-123"));
        app.handle(&egui::Context::default(), Reply::Me(Err(unreachable())));
        app.task = Some(11);
        app.start_timer(1000);
        app.stop_timer(1060);
        assert_eq!(stored(&app).entries().unwrap()[0].stopped_at, Some(1060));
        // Starting and stopping asks the server nothing.
        assert!(app.pending.is_none());
    }

    #[test]
    fn an_entry_left_running_is_still_running_after_a_restart() {
        let app = restarted(tracking("crash"));
        assert_eq!(
            app.running,
            Some(Running {
                task_id: 11,
                started_at: 1000
            })
        );
    }

    #[test]
    fn closing_the_app_stops_the_timer() {
        let mut app = tracking("close");
        eframe::App::on_exit(&mut app, None);
        assert_eq!(app.running, None);
        assert!(stored(&app).entries().unwrap()[0].stopped_at.is_some());
    }

    /// Runs one frame with these keyboard events and returns the commands sent to the window.
    fn commands_after(app: &App, events: Vec<egui::Event>) -> Vec<egui::ViewportCommand> {
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut output = ctx.run(input, |ctx| app.quit_on_shortcut(ctx));
        output
            .viewport_output
            .remove(&egui::ViewportId::ROOT)
            .map(|viewport| viewport.commands)
            .unwrap_or_default()
    }

    fn key_q(modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key: egui::Key::Q,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn ctrl_q_closes_the_window() {
        let app = tracking("ctrl-q");
        let commands = commands_after(&app, vec![key_q(egui::Modifiers::COMMAND)]);
        assert!(commands.contains(&egui::ViewportCommand::Close));
    }

    #[test]
    fn q_without_ctrl_does_not_close_the_window() {
        let app = tracking("plain-q");
        let commands = commands_after(&app, vec![key_q(egui::Modifiers::NONE)]);
        assert!(!commands.contains(&egui::ViewportCommand::Close));
    }

    #[test]
    fn quit_closes_the_window() {
        let app = tracking("quit");
        let ctx = egui::Context::default();
        let mut output = ctx.run(egui::RawInput::default(), |ctx| app.quit(ctx));
        let commands = output
            .viewport_output
            .remove(&egui::ViewportId::ROOT)
            .map(|viewport| viewport.commands)
            .unwrap_or_default();
        assert!(commands.contains(&egui::ViewportCommand::Close));
    }

    #[test]
    fn log_out_stops_the_timer() {
        let mut app = tracking("log-out");
        app.log_out();
        assert_eq!(app.running, None);
        assert!(stored(&app).entries().unwrap()[0].stopped_at.is_some());
    }

    /// An app with one stopped, not yet uploaded time entry per start second.
    fn tracked(name: &str, starts: &[i64]) -> App {
        let mut app = app(name, Some("tok-123"));
        app.task = Some(11);
        for &start in starts {
            app.start_timer(start);
            app.stop_timer(start + 60);
        }
        app
    }

    /// Client ids of the time entries on disk that still wait for upload, oldest first.
    fn waiting(app: &App) -> Vec<String> {
        let entries = stored(app).unsynced().unwrap();
        entries.into_iter().map(|entry| entry.client_id).collect()
    }

    /// The app after the server sent the projects, with that call no longer pending.
    fn pulled(mut app: App) -> App {
        app.handle(&egui::Context::default(), Reply::Projects(Ok(projects())));
        app.pending = None;
        app
    }

    #[test]
    fn the_window_leaves_uploads_to_the_worker() {
        // Two uploaders would race on the same entries.
        let mut app = tracked("upload-not-ui", &[1000]);
        app.handle(&egui::Context::default(), Reply::Projects(Ok(projects())));
        assert!(app.pending.is_none());
    }

    /// A background worker on the app's files.
    fn worker(app: &App) -> Worker {
        Worker::new(app.config_path.clone(), &db_path(app)).unwrap()
    }

    /// Puts a server answering every request with `status` in place of the app's; hands back the requests it got.
    fn serving(app: &mut App, status: &'static str) -> Arc<Mutex<Vec<String>>> {
        let server = listening(status);
        moved_to(app, server)
    }

    fn moved_to(
        app: &mut App,
        (url, seen): (String, Arc<Mutex<Vec<String>>>),
    ) -> Arc<Mutex<Vec<String>>> {
        // Stands in for the server the entries were tracked on, so they move along.
        rusqlite::Connection::open(db_path(app))
            .unwrap()
            .execute("UPDATE time_entries SET server = ?1", [&url])
            .unwrap();
        app.store.set_server(Some(&url));
        app.config.server_url = url;
        app.save();
        seen
    }

    /// The address of a server answering every request with `status`, and the requests it got.
    fn listening(status: &'static str) -> (String, Arc<Mutex<Vec<String>>>) {
        answering(
            status,
            r#"{"running": true, "stopped_at": "2026-12-08T11:01:00Z"}"#,
        )
    }

    /// Like `listening`, with `report` as the answer to a report of the running entry.
    fn answering(status: &'static str, report: &'static str) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut reader = BufReader::new(stream.unwrap());
                let mut head = Vec::new();
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    head.push(line.trim().to_string());
                }
                let length = head.iter().find_map(|line| {
                    let line = line.to_ascii_lowercase();
                    line.strip_prefix("content-length: ")?.parse().ok()
                });
                reader
                    .read_exact(&mut vec![0; length.unwrap_or(0)])
                    .unwrap();
                log.lock()
                    .unwrap()
                    .push(head[0].rsplit_once(' ').unwrap().0.to_string());
                let body = if head[0].starts_with("PUT") {
                    report
                } else {
                    "{}"
                };
                let answer = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                reader.into_inner().write_all(answer.as_bytes()).unwrap();
            }
        });
        (url, seen)
    }

    /// Logs in as the same user at the server typed into the login card.
    fn log_in_at(app: &mut App, typed: &str) {
        let ctx = egui::Context::default();
        app.server = typed.into();
        app.log_in(&ctx);
        assert!(app.pending.is_some(), "{}", app.message);
        app.handle(&ctx, Reply::Login(Ok("tok-123".into())));
        app.handle(&ctx, Reply::Me(Ok(user())));
        app.pending = None;
    }

    /// The entries and screenshots among the requests a server got.
    fn uploads(seen: &Mutex<Vec<String>>) -> Vec<String> {
        let mut seen = seen.lock().unwrap().clone();
        seen.retain(|line| line.ends_with("/time-entries") || line.ends_with("/screenshots"));
        seen
    }

    #[test]
    fn entries_go_up_only_to_the_server_they_were_tracked_on() {
        let (a, seen_a) = listening("201 Created");
        let (b, seen_b) = listening("201 Created");
        let mut app = app("two-servers", None);
        log_in_at(&mut app, &a);
        app.start_task(11, 1_000);
        app.stop_timer(1_060);
        app.log_out();
        log_in_at(&mut app, &b);
        assert_eq!(worker(&app).upload(), Ok(()));
        assert_eq!(uploads(&seen_b), Vec::<String>::new());
        assert_eq!(app.store.waiting_elsewhere().unwrap(), [(a.clone(), 1)]);
        app.log_out();
        // The slash and spaces do not make it another server.
        log_in_at(&mut app, &format!(" {a}/ "));
        assert_eq!(app.store.waiting_elsewhere().unwrap(), vec![]);
        assert_eq!(worker(&app).upload(), Ok(()));
        assert_eq!(uploads(&seen_a), ["POST /api/time-entries"]);
    }

    #[test]
    fn a_screenshot_goes_up_only_to_the_server_of_its_entry() {
        let (a, seen_a) = listening("201 Created");
        let (b, seen_b) = listening("201 Created");
        let mut app = app("two-servers-shot", None);
        log_in_at(&mut app, &a);
        app.start_task(11, 1_000);
        shot_seconds(&mut worker(&app), 1_000, 1_200, Some(b"fake-jpeg"));
        app.stop_timer(1_200);
        // The entry made it to the server, its screenshot not yet.
        let entry = app.store.unsynced().unwrap().remove(0).client_id;
        app.store.mark_synced(&entry).unwrap();
        app.log_out();
        log_in_at(&mut app, &b);
        assert_eq!(worker(&app).upload(), Ok(()));
        assert_eq!(uploads(&seen_b), Vec::<String>::new());
        assert_eq!(app.store.waiting_elsewhere().unwrap(), [(a.clone(), 1)]);
        let files = || fs::read_dir(db_path(&app).with_file_name("screenshots")).unwrap();
        assert_eq!(files().count(), 1);
        app.log_out();
        log_in_at(&mut app, &a);
        assert_eq!(worker(&app).upload(), Ok(()));
        assert_eq!(uploads(&seen_a), ["POST /api/screenshots"]);
    }

    /// The app started again after its config file was changed by `edit`, or lost when that gives None.
    fn reconfigured(app: App, edit: impl FnOnce(Config) -> Option<Config>) -> App {
        match edit(app.config.clone()) {
            Some(config) => config.save(&app.config_path).unwrap(),
            None => fs::remove_file(&app.config_path).unwrap(),
        }
        restarted(app)
    }

    fn at_server(url: &'static str) -> impl FnOnce(Config) -> Option<Config> {
        move |config| {
            Some(Config {
                server_url: url.into(),
                ..config
            })
        }
    }

    /// Makes the database look like one from before entries had a server.
    fn forget_servers(app: &App) {
        rusqlite::Connection::open(db_path(app))
            .unwrap()
            .execute_batch(
                "UPDATE time_entries SET server = NULL; UPDATE projects_cache SET server = NULL;",
            )
            .unwrap();
    }

    #[test]
    fn a_trailing_slash_in_the_config_file_is_the_same_server() {
        let app = tracked("config-slash", &[1_000]);
        let app = reconfigured(app, at_server("http://127.0.0.1:9/"));
        assert_eq!(app.store.unsynced().unwrap().len(), 1);
        assert_eq!(app.store.waiting_elsewhere().unwrap(), vec![]);
    }

    #[test]
    fn older_entries_belong_to_the_server_in_the_config() {
        let app = tracked("adopt-config", &[1_000]);
        forget_servers(&app);
        let mut app = restarted(app);
        app.log_out();
        log_in_at(&mut app, "http://localhost:9");
        assert_eq!(app.store.unsynced().unwrap(), vec![]);
        let waiting = [("http://127.0.0.1:9".to_string(), 1)];
        assert_eq!(app.store.waiting_elsewhere().unwrap(), waiting);
    }

    #[test]
    fn older_entries_without_a_config_belong_to_the_next_login() {
        let app = tracked("adopt-login", &[1_000]);
        forget_servers(&app);
        // The built-in default address is only a guess, so it does not claim them.
        let mut app = reconfigured(app, |_| None);
        log_in_at(&mut app, "http://localhost:9");
        assert_eq!(app.store.unsynced().unwrap().len(), 1);
        app.log_out();
        log_in_at(&mut app, "http://127.0.0.1:9");
        assert_eq!(app.store.unsynced().unwrap(), vec![]);
    }

    #[test]
    fn projects_of_another_server_are_not_offered() {
        let app = pulled(app("projects-elsewhere", Some("tok-123")));
        let app = reconfigured(app, at_server("http://localhost:9"));
        assert_eq!(app.projects, vec![]);
        assert_eq!(app.task, None);
    }

    #[test]
    fn projects_of_another_server_leave_the_window_at_a_login() {
        let app = pulled(app("projects-login", Some("tok-123")));
        let mut app = reconfigured(app, |config| {
            Some(Config {
                token: None,
                ..config
            })
        });
        assert_eq!(app.projects, projects());
        log_in_at(&mut app, "http://localhost:9");
        assert_eq!(app.projects, vec![]);
    }

    #[test]
    fn a_login_at_another_server_stops_the_running_entry() {
        let mut app = reconfigured(tracking("running-elsewhere"), |_| None);
        assert!(app.running.is_some());
        log_in_at(&mut app, "http://localhost:9");
        assert_eq!(app.running, None);
        assert!(!app.timer_on.load(Ordering::Relaxed));
        let waiting = [("http://127.0.0.1:9".to_string(), 1)];
        assert_eq!(app.store.waiting_elsewhere().unwrap(), waiting);
    }

    #[test]
    fn a_login_at_the_same_server_leaves_the_running_entry() {
        let mut app = reconfigured(tracking("running-same"), |_| None);
        log_in_at(&mut app, "http://127.0.0.1:9/");
        assert_eq!(app.running.as_ref().map(|r| r.started_at), Some(1_000));
    }

    #[test]
    fn the_footer_says_which_server_entries_wait_for() {
        let app = tracked("waiting-footer", &[1_000, 2_000]);
        let mut app = reconfigured(app, at_server("http://localhost:9"));
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        ctx.enable_accesskit();
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.account_footer(ui));
        });
        let nodes = output.platform_output.accesskit_update.unwrap().nodes;
        let notice = "2 time entries wait for http://127.0.0.1:9. Log in there to upload them.";
        assert!(nodes.iter().any(|(_, node)| node.value() == Some(notice)));
    }

    #[test]
    fn one_waiting_entry_is_not_called_entries() {
        assert_eq!(
            waiting_notice("http://a:8300", 1),
            "1 time entry waits for http://a:8300. Log in there to upload it."
        );
    }

    #[test]
    fn the_worker_uploads_stopped_entries_without_the_window() {
        let mut app = tracked("worker-upload", &[1000, 2000]);
        let seen = serving(&mut app, "201 Created");
        assert_eq!(worker(&app).upload(), Ok(()));
        assert_eq!(*seen.lock().unwrap(), ["POST /api/time-entries"; 2]);
        assert_eq!(waiting(&app), Vec::<String>::new());
    }

    #[test]
    fn the_worker_reports_a_running_entry_and_leaves_it_running() {
        let mut app = tracking("worker-running");
        let seen = serving(&mut app, "200 OK");
        assert_eq!(worker(&app).upload(), Ok(()));
        assert_eq!(*seen.lock().unwrap(), ["PUT /api/time-entries/running"]);
        assert!(app.store.running().unwrap().is_some());
    }

    #[test]
    fn a_running_entry_is_reported_once_a_minute_and_at_every_start() {
        let mut app = tracking("report-pace");
        let seen = serving(&mut app, "200 OK");
        let mut worker = worker(&app);
        worker.upload_at(5_000).unwrap();
        worker.upload_at(5_015).unwrap();
        assert_eq!(seen.lock().unwrap().len(), 1);
        worker.upload_at(5_060).unwrap();
        assert_eq!(seen.lock().unwrap().len(), 2);
        app.start_task(12, 5_061);
        worker.upload_at(5_062).unwrap();
        // The finished entry goes first, so the server never has two running.
        assert_eq!(
            seen.lock().unwrap()[2..],
            ["POST /api/time-entries", "PUT /api/time-entries/running"]
        );
    }

    #[test]
    fn screenshots_of_the_running_entry_go_up_after_its_report() {
        let mut app = tracking("live-shot");
        let mut worker = worker(&app);
        shot_seconds(&mut worker, 1_000, 1_200, Some(b"fake-jpeg"));
        let seen = serving(&mut app, "200 OK");
        worker.upload_at(1_200).unwrap();
        assert_eq!(
            *seen.lock().unwrap(),
            ["PUT /api/time-entries/running", "POST /api/screenshots"]
        );
        // One taken after a report waits for the next: the server refuses it outside the entry it knows.
        shot_seconds(&mut worker, 1_200, 1_800, Some(b"fake-jpeg"));
        worker.upload_at(1_215).unwrap();
        assert_eq!(seen.lock().unwrap().len(), 2);
        worker.upload_at(1_800).unwrap();
        assert_eq!(seen.lock().unwrap().len(), 4);
    }

    #[test]
    fn a_timer_ended_by_the_server_stops_here_at_the_servers_time() {
        let mut app = tracking("ended-elsewhere");
        // 1970-01-01T00:20:00Z is second 1200.
        let server = answering(
            "200 OK",
            r#"{"running": false, "stopped_at": "1970-01-01T00:20:00Z"}"#,
        );
        moved_to(&mut app, server);
        let Err(ApiError::Other(message)) = worker(&app).upload_at(5_000) else {
            panic!("the user is not told");
        };
        assert!(message.contains("Timer stopped"), "{message}");
        assert_eq!(app.store.entries().unwrap()[0].stopped_at, Some(1_200));
        // The server has it already.
        assert_eq!(waiting(&app), Vec::<String>::new());

        app.on_worker_message(message.clone(), 5_001);
        assert!(app.running.is_none());
        assert_eq!(app.message, message);
    }

    #[test]
    fn a_worker_message_leaves_a_running_timer_alone() {
        let mut app = tracking("message-running");
        app.on_worker_message("Could not reach the server".into(), 5_000);
        assert!(app.running.is_some());
        assert!(app.store.running().unwrap().is_some());
    }

    #[test]
    fn a_server_without_reports_does_not_stop_the_timer() {
        let mut app = tracking("report-old-server");
        serving(&mut app, "405 Method Not Allowed");
        assert_eq!(worker(&app).upload_at(5_000), Ok(()));
        assert!(app.store.running().unwrap().is_some());
    }

    #[test]
    fn the_worker_uploads_nothing_without_a_token() {
        let mut app = tracked("worker-no-token", &[1000]);
        let seen = serving(&mut app, "201 Created");
        app.config.token = None;
        app.save();
        assert_eq!(worker(&app).upload(), Ok(()));
        assert_eq!(*seen.lock().unwrap(), Vec::<String>::new());
        assert_eq!(waiting(&app).len(), 1);
    }

    #[test]
    fn a_refused_entry_keeps_waiting_and_the_next_one_is_uploaded() {
        let mut app = tracked("upload-refused", &[1000, 2000]);
        let ids = waiting(&app);
        let seen = serving(&mut app, "422 Unprocessable Entity");
        assert!(matches!(worker(&app).upload(), Err(ApiError::Other(_))));
        assert_eq!(seen.lock().unwrap().len(), 2);
        assert_eq!(waiting(&app), ids);
    }

    #[test]
    fn an_unreachable_server_ends_the_upload_and_the_entries_keep_waiting() {
        let app = tracked("upload-offline", &[1000, 2000]);
        let ids = waiting(&app);
        assert!(matches!(worker(&app).upload(), Err(ApiError::Other(_))));
        assert_eq!(waiting(&app), ids);
    }

    #[test]
    fn a_rejected_token_ends_the_upload_and_the_entries_keep_waiting() {
        let mut app = tracked("upload-rejected", &[1000, 2000]);
        let ids = waiting(&app);
        let seen = serving(&mut app, "401 Unauthorized");
        assert_eq!(worker(&app).upload(), Err(ApiError::Unauthorized));
        assert_eq!(seen.lock().unwrap().len(), 1);
        assert_eq!(waiting(&app), ids);
    }

    #[test]
    fn a_sync_is_due_when_the_app_starts() {
        let mut app = app("sync-start", Some("tok-123"));
        app.sync_when_due(&egui::Context::default(), 1000);
        assert!(app.pending.is_some());
    }

    #[test]
    fn no_sync_without_a_token() {
        let mut app = app("sync-no-token", None);
        app.sync_when_due(&egui::Context::default(), 1000);
        assert!(app.pending.is_none());
    }

    #[test]
    fn the_next_sync_is_due_a_minute_later() {
        let mut app = app("sync-again", Some("tok-123"));
        let ctx = egui::Context::default();
        app.sync_when_due(&ctx, 1000);
        app.pending = None;
        app.sync_when_due(&ctx, 1059);
        assert!(app.pending.is_none());
        app.sync_when_due(&ctx, 1060);
        assert!(app.pending.is_some());
    }

    #[test]
    fn an_answer_from_the_server_clears_the_offline_message() {
        let mut app = app("back-online", Some("tok-123"));
        app.handle(&egui::Context::default(), Reply::Me(Err(unreachable())));
        app.handle(&egui::Context::default(), Reply::Me(Ok(user())));
        assert_eq!(app.message, "");
    }

    #[test]
    fn a_task_is_labelled_with_its_project() {
        let mut app = app("label", Some("tok-123"));
        app.projects = projects();
        assert_eq!(app.task_label(11), "Website / Design");
    }

    #[test]
    fn a_task_missing_from_the_cache_is_labelled_by_its_id() {
        let app = app("label-missing", Some("tok-123"));
        assert_eq!(app.task_label(99), "Task 99");
    }

    #[test]
    fn clock_shows_hours_minutes_and_seconds() {
        assert_eq!(clock(0), "00:00:00");
        assert_eq!(clock(3723), "01:02:03");
        assert_eq!(clock(360_000), "100:00:00");
    }

    #[test]
    fn clock_stays_at_zero_when_the_system_clock_was_set_back() {
        assert_eq!(clock(-5), "00:00:00");
    }

    #[test]
    fn local_time_of_local_midnight_is_midnight_on_every_system() {
        let app = app("local-midnight", None);
        let midnight = stored(&app).local_midnight(1_796_727_600).unwrap();
        assert_eq!(local_time(midnight), "00:00");
        assert_eq!(local_time(midnight + 9 * 3_600 + 5 * 60 + 59), "09:05");
    }

    #[test]
    fn a_newer_release_from_the_update_check_shows_in_the_app() {
        let mut app = app("update-notice", None);
        let (sender, receiver) = mpsc::channel();
        app.update_events = Some(receiver);
        assert_eq!(app.update_available, None);
        sender.send("0.2.0".to_string()).unwrap();
        sender.send("0.3.0".to_string()).unwrap();
        app.take_updates();
        assert_eq!(app.update_available.as_deref(), Some("0.3.0"));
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
        app.handle(&egui::Context::default(), Reply::Me(Ok(user())));
        assert_eq!(app.user, Some(user()));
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

    fn user_named(email: &str) -> User {
        User {
            email: email.into(),
            ..user()
        }
    }

    #[test]
    fn log_out_drops_a_request_still_on_its_way() {
        let mut app = app("log-out-pending", Some("tok-123"));
        app.check_token(&egui::Context::default());
        assert!(app.pending.is_some());
        app.log_out();
        assert!(app.pending.is_none());
    }

    #[test]
    fn the_account_is_remembered_on_disk() {
        let mut app = app("account-saved", Some("tok-123"));
        app.handle(&egui::Context::default(), Reply::Me(Ok(user())));
        assert_eq!(
            Config::load(&app.config_path).account.as_deref(),
            Some("owner@example.com")
        );
    }

    #[test]
    fn log_out_forgets_the_account_and_the_cached_projects() {
        let mut app = app("log-out-cache", Some("tok-123"));
        app.handle(&egui::Context::default(), Reply::Me(Ok(user())));
        app.handle(&egui::Context::default(), Reply::Projects(Ok(projects())));
        app.log_out();
        assert_eq!(app.projects, vec![]);
        assert_eq!(stored(&app).projects().unwrap(), vec![]);
        assert_eq!(Config::load(&app.config_path).account, None);
    }

    #[test]
    fn the_next_account_does_not_upload_the_time_of_the_one_before() {
        let ctx = egui::Context::default();
        let mut app = app("two-accounts", Some("tok-123"));
        app.handle(&ctx, Reply::Me(Ok(user_named("ada@example.com"))));
        app.pending = None;
        app.task = Some(11);
        app.start_timer(1000);
        app.stop_timer(1060);
        app.log_out();
        app.handle(&ctx, Reply::Login(Ok("tok-bob".into())));
        app.pending = None;
        app.handle(&ctx, Reply::Me(Ok(user_named("bob@example.com"))));
        app.pending = None;
        let seen = serving(&mut app, "201 Created");
        assert_eq!(worker(&app).upload(), Ok(()));
        assert_eq!(
            *seen.lock().unwrap(),
            Vec::<String>::new(),
            "Bob uploaded Ada's time"
        );
    }

    #[test]
    fn the_first_account_gets_its_time_uploaded_when_it_logs_in_again() {
        let ctx = egui::Context::default();
        let mut app = app("account-back", Some("tok-123"));
        app.handle(&ctx, Reply::Me(Ok(user_named("ada@example.com"))));
        app.pending = None;
        app.task = Some(11);
        app.start_timer(1000);
        app.stop_timer(1060);
        app.log_out();
        app.handle(&ctx, Reply::Login(Ok("tok-ada".into())));
        app.pending = None;
        app.handle(&ctx, Reply::Me(Ok(user_named("ada@example.com"))));
        app.pending = None;
        let seen = serving(&mut app, "201 Created");
        assert_eq!(worker(&app).upload(), Ok(()));
        assert_eq!(*seen.lock().unwrap(), ["POST /api/time-entries"]);
    }

    #[test]
    fn the_window_uses_the_design_palette() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let visuals = ctx.style().visuals.clone();
        assert!(visuals.dark_mode);
        assert_eq!(
            visuals.panel_fill,
            egui::Color32::from_rgb(0x0a, 0x0a, 0x0a)
        );
        // Honey only marks the running timer and Start, as in the design.
        assert_eq!(theme::PRIMARY, egui::Color32::from_rgb(0xf5, 0xb0, 0x14));
    }

    #[test]
    fn the_theme_bundles_manrope_and_plex_mono() {
        let fonts = theme::fonts();
        assert!(fonts.font_data.contains_key("manrope"));
        assert!(fonts.font_data.contains_key("plex-mono"));
        assert_eq!(
            fonts.families[&egui::FontFamily::Proportional][0],
            "manrope"
        );
        assert_eq!(fonts.families[&egui::FontFamily::Monospace][0], "plex-mono");
    }

    #[test]
    fn the_window_icon_is_the_hivetime_logo() {
        let icon = theme::icon();
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
    }

    #[test]
    fn swaps_never_wait_for_the_compositor() {
        // With vsync on, eglSwapBuffers waited for a frame callback Hyprland did not send,
        // so the window stopped answering pings and got the "not responding" dialog.
        assert!(!native_options().vsync);
    }

    /// An app with an idle source whose timer was started on task 11 at second 1000.
    fn watched(name: &str) -> App {
        let mut app = app(name, Some("tok-123"));
        app.enable_activity(1000);
        app.task = Some(11);
        app.start_timer(1000);
        app
    }

    #[test]
    fn a_short_break_asks_nothing() {
        let mut app = watched("short-idle");
        app.on_idle(IdleEvent::Idle(1_100));
        app.on_idle(IdleEvent::Resumed(1_100 + 299));
        assert_eq!(app.idle_prompt, None);
    }

    #[test]
    fn five_minutes_without_input_asks_what_to_do_with_them() {
        let mut app = watched("long-idle");
        app.on_idle(IdleEvent::Idle(1_100));
        app.on_idle(IdleEvent::Resumed(1_400));
        assert_eq!(
            app.idle_prompt,
            Some(IdlePrompt {
                entry_started_at: 1_000,
                since: 1_100,
                back: 1_400
            })
        );
    }

    #[test]
    fn idle_with_no_timer_running_asks_nothing() {
        let mut app = app("idle-no-timer", Some("tok-123"));
        app.enable_activity(1000);
        app.on_idle(IdleEvent::Idle(1_100));
        app.on_idle(IdleEvent::Resumed(2_000));
        assert_eq!(app.idle_prompt, None);
    }

    #[test]
    fn keep_leaves_the_entry_running() {
        let mut app = watched("idle-keep");
        app.on_idle(IdleEvent::Idle(1_100));
        app.on_idle(IdleEvent::Resumed(1_400));
        app.answer_idle(IdleAnswer::Keep, 1_420);
        assert_eq!(app.idle_prompt, None);
        assert_eq!(stored(&app).entries().unwrap().len(), 1);
        assert_eq!(app.running.as_ref().map(|r| r.started_at), Some(1000));
    }

    #[test]
    fn drop_and_continue_cuts_the_idle_time_out() {
        let mut app = watched("idle-continue");
        app.on_idle(IdleEvent::Idle(1_100));
        app.on_idle(IdleEvent::Resumed(1_400));
        app.answer_idle(IdleAnswer::DropAndContinue, 1_420);
        let entries = stored(&app).entries().unwrap();
        assert_eq!(entries[0].stopped_at, Some(1_100));
        assert_eq!(
            (
                entries[1].task_id,
                entries[1].started_at,
                entries[1].stopped_at
            ),
            (11, 1_400, None)
        );
        assert_eq!(app.running.as_ref().map(|r| r.started_at), Some(1_400));
    }

    #[test]
    fn drop_and_stop_ends_the_entry_where_idle_began() {
        let mut app = watched("idle-stop");
        app.on_idle(IdleEvent::Idle(1_100));
        app.on_idle(IdleEvent::Resumed(1_400));
        app.answer_idle(IdleAnswer::DropAndStop, 1_420);
        let entries = stored(&app).entries().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].stopped_at, Some(1_100));
        assert_eq!(app.running, None);
    }

    /// Active seconds per block of the oldest waiting entry.
    fn activity_of_first(app: &App) -> Option<Vec<i64>> {
        let entry = stored(app).unsynced().unwrap().remove(0);
        entry.activity.map(|blocks| {
            blocks
                .into_iter()
                .map(|block| block.active_seconds)
                .collect()
        })
    }

    #[test]
    fn stopping_saves_the_active_seconds() {
        let mut app = watched("activity-stop");
        app.on_idle(IdleEvent::Idle(1_100));
        app.on_idle(IdleEvent::Resumed(1_150));
        app.stop_timer(1_180);
        // 1000 to 1100 and 1150 to 1180, all inside the 600 to 1200 block.
        assert_eq!(activity_of_first(&app), Some(vec![130]));
    }

    #[test]
    fn input_while_the_question_is_open_goes_to_the_entry_that_goes_on() {
        let mut app = watched("activity-continue");
        app.on_idle(IdleEvent::Idle(1_100));
        app.on_idle(IdleEvent::Resumed(1_400));
        app.answer_idle(IdleAnswer::DropAndContinue, 1_420);
        app.stop_timer(1_500);
        // First entry: 1000 to 1100 active. Second: 1400 to 1500 active.
        assert_eq!(activity_of_first(&app), Some(vec![100]));
        let second = stored(&app).unsynced().unwrap().remove(1);
        let seconds: Vec<_> = second
            .activity
            .unwrap()
            .into_iter()
            .map(|b| b.active_seconds)
            .collect();
        assert_eq!(seconds, [100]);
    }

    /// Active seconds per block of every waiting entry, oldest entry first.
    fn activity_of_all(app: &App) -> Vec<Vec<i64>> {
        let entries = stored(app).unsynced().unwrap();
        entries
            .into_iter()
            .map(|entry| {
                let blocks = entry.activity.unwrap().into_iter();
                blocks.map(|block| block.active_seconds).collect()
            })
            .collect()
    }

    /// An app started on task 11 at `start` with the idle question open about seconds 100 to 400 after it.
    fn asked(name: &str, start: i64) -> App {
        let mut app = app(name, Some("tok-123"));
        app.enable_activity(start);
        app.task = Some(11);
        app.start_timer(start);
        app.on_idle(IdleEvent::Idle(start + 100));
        app.on_idle(IdleEvent::Resumed(start + 400));
        assert!(app.idle_prompt.is_some());
        app
    }

    #[test]
    fn stopping_with_the_question_open_keeps_the_idle_time() {
        let mut app = asked("asked-stop", 1_000);
        app.stop_timer(1_500);
        assert_eq!(app.idle_prompt, None);
        assert_eq!(stored(&app).entries().unwrap()[0].stopped_at, Some(1_500));
        // 1000 to 1100 in the 600 block, 1400 to 1500 in the 1200 block.
        assert_eq!(activity_of_all(&app), [[100, 100]]);
    }

    #[test]
    fn a_late_drop_and_stop_leaves_the_next_entry_alone() {
        let mut app = asked("asked-switch", 1_000);
        app.start_task(12, 1_500);
        assert_eq!(app.idle_prompt, None);
        app.answer_idle(IdleAnswer::DropAndStop, 5_100);
        let stops: Vec<_> = stored(&app)
            .entries()
            .unwrap()
            .iter()
            .map(|entry| (entry.task_id, entry.stopped_at))
            .collect();
        assert_eq!(stops, [(11, Some(1_500)), (12, None)]);
        assert_eq!(app.running.as_ref().map(|r| r.task_id), Some(12));
        assert_eq!(activity_of_all(&app), [[100, 100]]);
    }

    #[test]
    fn a_late_keep_gives_the_next_entry_only_its_own_activity() {
        let mut app = asked("asked-late-keep", 1_000);
        app.stop_timer(1_500);
        app.start_task(12, 1_900);
        app.answer_idle(IdleAnswer::Keep, 1_950);
        app.stop_timer(2_000);
        assert_eq!(activity_of_all(&app), [vec![100, 100], vec![100]]);
    }

    /// Checks that the entry of `asked` ran on to its stop and has the input from both sides of the break.
    fn assert_idle_time_kept(app: &App, start: i64) {
        assert_eq!(app.idle_prompt, None);
        assert_eq!(app.running, None);
        let stopped = stored(app).entries().unwrap()[0].stopped_at.unwrap();
        assert!(stopped >= start + 1_800);
        let active: i64 = activity_of_all(app)[0].iter().sum();
        assert_eq!(active, 100 + stopped - (start + 400));
    }

    #[test]
    fn log_out_with_the_question_open_keeps_the_idle_time() {
        let start = now() - 1_800;
        let mut app = asked("asked-log-out", start);
        app.log_out();
        assert_idle_time_kept(&app, start);
    }

    #[test]
    fn quitting_with_the_question_open_keeps_the_idle_time() {
        let start = now() - 1_800;
        let mut app = asked("asked-quit", start);
        eframe::App::on_exit(&mut app, None);
        assert_idle_time_kept(&app, start);
    }

    /// An app that died 2 hours after its timer started at `start`, with input in its first 700 seconds, started again.
    fn after_a_crash(name: &str, start: i64) -> App {
        let mut app = app(name, Some("tok-123"));
        app.enable_activity(start);
        app.task = Some(11);
        app.start_timer(start);
        app.flush_activity(start + 700);
        let mut app = restarted(app);
        app.enable_activity(now());
        app
    }

    #[test]
    fn a_crash_asks_about_the_time_the_app_was_down() {
        let start = now() - 7_200;
        let app = after_a_crash("gap-asks", start);
        let prompt = app.idle_prompt.expect("no question after a crash");
        assert_eq!(prompt.entry_started_at, start);
        assert_eq!(prompt.since, start + 700);
        assert!((0..60).contains(&(prompt.back - start - 7_200)));
        assert_eq!(app.running.as_ref().map(|r| r.started_at), Some(start));
    }

    #[test]
    fn a_quick_restart_after_a_crash_asks_nothing() {
        let app = tracking("gap-short");
        app.store.beat(now() - 60).unwrap();
        let app = restarted(app);
        assert_eq!(app.idle_prompt, None);
        assert_eq!(app.running.as_ref().map(|r| r.started_at), Some(1_000));
    }

    #[test]
    fn a_crash_with_no_heartbeat_saved_asks_nothing() {
        let app = tracking("gap-old-database");
        rusqlite::Connection::open(db_path(&app))
            .unwrap()
            .execute("UPDATE time_entries SET heartbeat_at = NULL", [])
            .unwrap();
        let app = restarted(app);
        assert_eq!(app.idle_prompt, None);
        assert_eq!(app.running.as_ref().map(|r| r.started_at), Some(1_000));
    }

    #[test]
    fn a_clean_quit_leaves_nothing_to_ask() {
        let mut app = tracking("gap-quit");
        eframe::App::on_exit(&mut app, None);
        let app = restarted(app);
        assert_eq!(app.idle_prompt, None);
        assert_eq!(app.running, None);
    }

    #[test]
    fn dropping_the_gap_keeps_the_activity_before_the_crash() {
        let start = now() - 7_200;
        let mut app = after_a_crash("gap-drop", start);
        app.answer_idle(IdleAnswer::DropAndStop, now());
        assert_eq!(app.running, None);
        let stopped = stored(&app).entries().unwrap()[0].stopped_at;
        assert_eq!(stopped, Some(start + 700));
        assert_eq!(activity_of_all(&app)[0].iter().sum::<i64>(), 700);
    }

    #[test]
    fn dropping_the_gap_and_going_on_starts_a_new_entry_at_the_restart() {
        let start = now() - 7_200;
        let mut app = after_a_crash("gap-continue", start);
        let back = app.idle_prompt.unwrap().back;
        app.answer_idle(IdleAnswer::DropAndContinue, back + 400);
        let entries = stored(&app).entries().unwrap();
        assert_eq!(entries[0].stopped_at, Some(start + 700));
        assert_eq!((entries[1].started_at, entries[1].stopped_at), (back, None));
        // A crash right after a late answer must not ask about the time before it.
        assert_eq!(stored(&app).last_beat().unwrap(), Some(back + 400));
    }

    #[test]
    fn stopping_with_the_gap_unanswered_keeps_it() {
        let start = now() - 7_200;
        let mut app = after_a_crash("gap-unanswered", start);
        app.stop_timer(start + 7_300);
        assert_eq!(app.idle_prompt, None);
        let entries = stored(&app).entries().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].stopped_at, Some(start + 7_300));
    }

    #[test]
    fn without_an_idle_source_no_activity_is_claimed() {
        let mut app = tracking("activity-none");
        app.stop_timer(1_180);
        assert_eq!(activity_of_first(&app), None);
    }

    fn task_named(id: i64, name: &str) -> Task {
        Task {
            id,
            name: name.into(),
            archived: false,
            ..Default::default()
        }
    }

    #[test]
    fn a_created_task_joins_its_project_and_gets_picked() {
        let mut app = pulled(app("task-created", Some("tok-123")));
        app.project = Some(1);
        app.handle(
            &egui::Context::default(),
            Reply::TaskCreated(1, Ok(task_named(13, "Hero"))),
        );
        let names: Vec<_> = app.projects[0]
            .tasks
            .iter()
            .map(|t| t.name.as_str())
            .collect();
        assert_eq!(names, ["Design", "Hero"]);
        assert_eq!(app.task, Some(13));
        assert_eq!(stored(&app).projects().unwrap()[0].tasks.len(), 2);
    }

    #[test]
    fn a_completed_task_leaves_the_list() {
        let mut app = pulled(app("task-completed", Some("tok-123")));
        app.task = Some(11);
        app.handle(&egui::Context::default(), Reply::TaskCompleted(11, Ok(())));
        assert!(app.projects[0].tasks[0].archived);
        assert_eq!(app.task, None);
    }

    #[test]
    fn a_task_cannot_be_created_offline() {
        let mut app = pulled(app("task-offline", Some("tok-123")));
        app.handle(
            &egui::Context::default(),
            Reply::TaskCreated(1, Err(unreachable())),
        );
        assert_eq!(app.projects[0].tasks.len(), 1);
        assert_eq!(app.message, "Could not reach the server");
    }

    /// An app that has just sent "Hero" to the server as a new task of project 1.
    fn adding_a_task(name: &str) -> App {
        let mut app = pulled(app(name, Some("tok-123")));
        app.project = Some(1);
        app.new_task = "Hero ".into();
        app.create_task(&egui::Context::default());
        assert!(app.pending.is_some());
        app
    }

    #[test]
    fn a_task_name_stays_when_creating_the_task_fails() {
        let mut app = adding_a_task("task-name-kept");
        app.handle(
            &egui::Context::default(),
            Reply::TaskCreated(1, Err(unreachable())),
        );
        assert_eq!(app.new_task.trim(), "Hero");
        assert_eq!(app.message, "Could not reach the server");
    }

    #[test]
    fn a_created_task_empties_the_field() {
        let mut app = adding_a_task("task-name-cleared");
        app.handle(
            &egui::Context::default(),
            Reply::TaskCreated(1, Ok(task_named(13, "Hero"))),
        );
        assert_eq!(app.new_task, "");
    }

    #[test]
    fn a_name_typed_while_the_last_task_is_created_stays() {
        let mut app = adding_a_task("task-name-next");
        app.new_task = "Footer".into();
        app.handle(
            &egui::Context::default(),
            Reply::TaskCreated(1, Ok(task_named(13, "Hero"))),
        );
        assert_eq!(app.new_task, "Footer");
    }

    #[test]
    fn trying_a_task_again_clears_the_old_error() {
        let mut app = pulled(app("task-retry", Some("tok-123")));
        app.project = Some(1);
        app.new_task = "Hero".into();
        app.message = "Could not reach the server".into();
        app.create_task(&egui::Context::default());
        assert_eq!(app.message, "");
    }

    #[test]
    fn search_filters_projects_by_name_ignoring_case() {
        let mut app = app("search", Some("tok-123"));
        app.projects = vec![
            Project {
                id: 1,
                name: "INT: Bride".into(),
                archived: false,
                tasks: vec![],
            },
            Project {
                id: 2,
                name: "EXT: Wakil AI".into(),
                archived: false,
                tasks: vec![],
            },
            Project {
                id: 3,
                name: "Old bride".into(),
                archived: true,
                tasks: vec![],
            },
        ];
        app.search = "bride".into();
        let shown: Vec<_> = app.shown_projects().iter().map(|p| p.id).collect();
        assert_eq!(shown, [1]);
    }

    #[test]
    fn a_sync_records_when_it_happened() {
        let app = pulled(app("last-synced", Some("tok-123")));
        assert!(app.last_synced.is_some());
    }

    #[test]
    fn the_login_screen_draws_twice_without_hanging() {
        let mut app = app("login-draw", None);
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        // Twice: the first frame loads the logo, the second takes it from memory.
        for _ in 0..2 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.login_form(ctx, ui));
            });
        }
    }

    /// Draws one frame of the login card; the id and text of everything a screen reader sees on it.
    fn login_card(
        app: &mut App,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
    ) -> Vec<(egui::accesskit::NodeId, String)> {
        ctx.enable_accesskit();
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.login_form(ctx, ui));
        });
        let nodes = output.platform_output.accesskit_update.unwrap().nodes;
        nodes
            .iter()
            .filter_map(|(id, node)| Some((*id, node.label().or(node.value())?.to_string())))
            .collect()
    }

    #[test]
    fn the_server_link_hides_the_address_and_opens_the_field() {
        let mut app = app("server-link", None);
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let card = login_card(&mut app, &ctx, vec![]);
        let link = card
            .iter()
            .find(|(_, text)| text == "Change server")
            .expect("no server link on the login card");
        assert!(!card.iter().any(|(_, text)| text == "Server"));
        assert!(!card.iter().any(|(_, text)| text.contains("127.0.0.1")));
        let click = egui::accesskit::ActionRequest {
            action: egui::accesskit::Action::Click,
            target: link.0,
            data: None,
        };
        login_card(
            &mut app,
            &ctx,
            vec![egui::Event::AccessKitActionRequest(click)],
        );
        assert!(app.server_open);
        let card = login_card(&mut app, &ctx, vec![]);
        let texts: Vec<_> = card.iter().map(|(_, text)| text.as_str()).collect();
        assert!(texts.contains(&"Server"), "{texts:?}");
        assert!(texts.contains(&"http://127.0.0.1:9"), "{texts:?}");
        assert!(!texts.contains(&"Change server"), "{texts:?}");
    }

    #[test]
    fn a_login_goes_to_the_typed_server_and_saves_it() {
        let ctx = egui::Context::default();
        let mut app = app("server-typed", None);
        app.server = " http://localhost:9/ ".into();
        app.log_in(&ctx);
        assert!(app.pending.is_some());
        assert_eq!(app.config.server_url, "http://localhost:9");
        app.handle(&ctx, Reply::Login(Ok("tok-123".into())));
        let saved = Config::load(&app.config_path);
        assert_eq!(saved.server_url, "http://localhost:9");
        assert_eq!(saved.token.as_deref(), Some("tok-123"));
    }

    #[test]
    fn a_failed_login_does_not_save_the_typed_server() {
        let ctx = egui::Context::default();
        let mut app = app("server-failed", None);
        app.server = "http://localhost:9".into();
        app.log_in(&ctx);
        app.handle(&ctx, Reply::Login(Err(unreachable())));
        assert_eq!(app.server, "http://localhost:9");
        assert_eq!(
            Config::load(&app.config_path).server_url,
            "http://127.0.0.1:9"
        );
    }

    #[test]
    fn a_refused_server_address_sends_nothing_and_opens_the_field() {
        let mut app = app("server-refused", None);
        app.server = "https://time.example.com".into();
        app.password = "secret-pass".into();
        app.log_in(&egui::Context::default());
        assert!(app.pending.is_none());
        assert!(app.message.contains("http://"), "{}", app.message);
        assert!(app.server_open);
        // Typing the password again for a typo in the address would be a nuisance.
        assert_eq!(app.password, "secret-pass");
        assert_eq!(app.config.server_url, "http://127.0.0.1:9");
    }

    #[test]
    fn timer_buttons_are_exact_squares() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut sizes = Vec::new();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for size in [26.0, 44.0] {
                    let fill = theme::PRIMARY;
                    let button =
                        icon_button(ui, size, Icon::Play, fill, fill, theme::BG, true, "Start");
                    sizes.push(button.rect.size());
                }
            });
        });
        assert_eq!(sizes, [egui::vec2(26.0, 26.0), egui::vec2(44.0, 44.0)]);
    }

    #[test]
    fn the_window_opens_wide_enough_for_three_columns() {
        assert_eq!(
            native_options().viewport.inner_size,
            Some(egui::vec2(1280.0, 800.0))
        );
    }

    #[test]
    fn a_row_play_button_switches_the_running_task() {
        let mut app = pulled(app("row-play", Some("tok-123")));
        app.project = Some(1);
        app.projects[0].tasks.push(task_named(12, "Build"));
        app.start_task(11, 1_000);
        app.start_task(12, 1_600);
        assert_eq!(
            app.running.as_ref().map(|running| running.task_id),
            Some(12)
        );
        assert_eq!(app.task, Some(12));
        // The first entry ended when the second began; only finished entries wait for upload.
        let entries = stored(&app).unsynced().unwrap();
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.task_id)
                .collect::<Vec<_>>(),
            [11]
        );
    }

    #[test]
    fn a_task_can_be_picked_while_another_one_runs() {
        let mut app = pulled(app("pick-while-running", Some("tok-123")));
        app.project = Some(1);
        app.projects[0].tasks.push(task_named(12, "Build"));
        app.start_task(11, 1_000);
        app.pick_task(12);
        assert_eq!(app.task, Some(12));
        assert_eq!(
            app.running.as_ref().map(|running| running.task_id),
            Some(11)
        );
    }

    #[test]
    fn the_completed_tab_lists_only_completed_tasks() {
        let mut app = pulled(app("completed-tab", Some("tok-123")));
        app.project = Some(1);
        let mut done = task_named(12, "Shipped");
        done.archived = true;
        app.projects[0].tasks.push(done);
        let open: Vec<_> = app.shown_tasks().iter().map(|task| task.id).collect();
        app.show_completed = true;
        let completed: Vec<_> = app.shown_tasks().iter().map(|task| task.id).collect();
        assert_eq!(open, [11]);
        assert_eq!(completed, [12]);
    }

    /// Seconds in `from..to` at which a screenshot came due.
    fn due_seconds(worker: &mut Worker, from: i64, to: i64) -> Vec<i64> {
        (from..to)
            .filter(|&second| worker.shot_due(second))
            .collect()
    }

    #[test]
    fn a_screenshot_is_due_once_per_block_inside_its_tracked_part() {
        // Started at 1000, so only 1000..1200 of the 600 block is tracked.
        let app = tracking("shot-due");
        let mut worker = worker(&app);
        let first = due_seconds(&mut worker, 1_000, 1_200);
        assert_eq!(first.len(), 1, "{first:?}");
        assert_eq!(due_seconds(&mut worker, 1_200, 1_800).len(), 1);
    }

    #[test]
    fn no_screenshot_is_due_without_a_running_timer() {
        let app = app("shot-idle", Some("tok-123"));
        assert_eq!(
            due_seconds(&mut worker(&app), 1_000, 2_200),
            Vec::<i64>::new()
        );
    }

    /// Runs the worker's clock over `from..to` with a fake capture; the seconds a screenshot was saved at.
    fn shot_seconds(worker: &mut Worker, from: i64, to: i64, jpeg: Option<&[u8]>) -> Vec<i64> {
        let capture = || jpeg.map(|jpeg| vec![jpeg.to_vec()]);
        (from..to)
            .filter(|&second| worker.shoot(second, capture) == Ok(true))
            .collect()
    }

    #[test]
    fn the_worker_takes_a_screenshot_per_block_and_uploads_it_after_its_entry() {
        let mut app = tracking("worker-shot");
        let mut worker = worker(&app);
        assert_eq!(
            shot_seconds(&mut worker, 1_000, 1_800, Some(b"fake-jpeg")).len(),
            2
        );
        app.stop_timer(1_800);
        let seen = serving(&mut app, "201 Created");
        assert_eq!(worker.upload(), Ok(()));
        let entry_then_shots = [
            "POST /api/time-entries",
            "POST /api/screenshots",
            "POST /api/screenshots",
        ];
        assert_eq!(*seen.lock().unwrap(), entry_then_shots);
        assert_eq!(stored(&app).unsynced_screenshots(None).unwrap(), vec![]);
        let files = fs::read_dir(db_path(&app).with_file_name("screenshots")).unwrap();
        assert_eq!(files.count(), 0);
    }

    #[test]
    fn each_monitor_is_a_screenshot_of_the_same_moment() {
        let app = tracking("two-monitors");
        let mut worker = worker(&app);
        worker.next_shot = Some((600, 1_100));
        let monitors = || Some(vec![b"left".to_vec(), b"right".to_vec()]);
        assert_eq!(worker.shoot(1_100, monitors), Ok(true));
        let entry = app.store.entries().unwrap().remove(0).client_id;
        let shots = stored(&app).unsynced_screenshots(Some(&entry)).unwrap();
        let [left, right] = &shots[..] else {
            panic!("{shots:?}");
        };
        assert_eq!(left.taken_at, right.taken_at);
        assert_eq!(fs::read(&left.path).unwrap(), b"left");
        assert_eq!(fs::read(&right.path).unwrap(), b"right");
    }

    #[test]
    fn a_failed_capture_saves_nothing() {
        let mut app = tracking("shot-failed");
        let mut worker = worker(&app);
        assert_eq!(
            shot_seconds(&mut worker, 1_000, 1_800, None),
            Vec::<i64>::new()
        );
        app.stop_timer(1_800);
        let seen = serving(&mut app, "201 Created");
        assert_eq!(worker.upload(), Ok(()));
        assert_eq!(*seen.lock().unwrap(), ["POST /api/time-entries"]);
    }

    #[test]
    fn a_screenshot_waits_while_its_entry_is_refused() {
        let mut app = tracking("shot-refused-entry");
        let mut worker = worker(&app);
        shot_seconds(&mut worker, 1_000, 1_200, Some(b"fake-jpeg"));
        app.stop_timer(1_200);
        let seen = serving(&mut app, "422 Unprocessable Entity");
        assert!(worker.upload().is_err());
        assert_eq!(*seen.lock().unwrap(), ["POST /api/time-entries"]);
    }

    #[test]
    fn an_unreachable_server_keeps_the_screenshot() {
        let mut app = tracking("shot-offline");
        let mut worker = worker(&app);
        shot_seconds(&mut worker, 1_000, 1_200, Some(b"fake-jpeg"));
        app.stop_timer(1_200);
        let store = stored(&app);
        store.mark_synced(&waiting(&app)[0]).unwrap();
        assert!(worker.upload().is_err());
        let [shot] = &store.unsynced_screenshots(None).unwrap()[..] else {
            panic!("expected the screenshot to wait");
        };
        assert!(shot.path.exists());
    }

    #[test]
    fn the_worker_saves_a_heartbeat_about_once_a_minute() {
        let app = tracking("worker-beat");
        let mut worker = worker(&app);
        for (second, saved) in [(1_005, 1_005), (1_050, 1_005), (1_065, 1_065)] {
            assert_eq!(worker.beat(second), Ok(()));
            assert_eq!(stored(&app).last_beat().unwrap(), Some(saved), "{second}");
        }
    }

    #[test]
    fn a_screenshot_is_never_newer_than_the_heartbeat() {
        // An entry cut at an older heartbeat would leave it outside, and the server refuses it.
        let app = tracking("shot-beat");
        let mut worker = worker(&app);
        let taken = shot_seconds(&mut worker, 1_000, 1_200, Some(b"fake-jpeg"));
        assert_eq!(stored(&app).last_beat().unwrap(), Some(taken[0]));
    }

    #[test]
    fn the_worker_sleeps_until_the_planned_moment_at_most_15_s() {
        let mut worker = worker(&tracking("worker-wait"));
        assert_eq!(worker.wait(1_000), WORK_EVERY);
        worker.next_shot = Some((600, 1_005));
        assert_eq!(worker.wait(1_000), 5);
        // A moment that passed while the timer was stopped must not wake it every second.
        assert_eq!(worker.wait(1_010), WORK_EVERY);
    }
}
