//! hivetime desktop app: log in to the server, pick a task and track time on it.

mod activity;
mod api;
mod config;
mod store;
mod theme;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use activity::{IDLE_LIMIT, IdleAnswer, IdleEvent, Meter};
use api::{ApiError, Project, Task, TimeEntry, User};
use config::Config;
use eframe::egui;
use store::{Running, Store};

/// Seconds between two sync rounds.
const SYNC_EVERY: i64 = 60;

/// What a background API call sends back to the window.
enum Reply {
    Login(Result<String, ApiError>),
    Me(Result<User, ApiError>),
    Projects(Result<Vec<Project>, ApiError>),
    /// The client id of a time entry and whether the server took it.
    Uploaded(String, Result<bool, ApiError>),
    /// The project id and the task the server created in it.
    TaskCreated(i64, Result<Task, ApiError>),
    /// The id of the task the server completed.
    TaskCompleted(i64, Result<(), ApiError>),
}

struct App {
    config: Config,
    config_path: PathBuf,
    store: Store,
    email: String,
    password: String,
    message: String,
    user: Option<User>,
    projects: Vec<Project>,
    project: Option<i64>,
    task: Option<i64>,
    running: Option<Running>,
    pending: Option<Receiver<Reply>>,
    /// The time entries this sync round still has to upload.
    uploads: std::vec::IntoIter<TimeEntry>,
    /// Unix second the next sync round is due at.
    sync_at: i64,
    /// Measures input while an idle source exists; None means no activity is claimed.
    meter: Option<Meter>,
    idle_events: Option<Receiver<IdleEvent>>,
    /// An idle span of 5 minutes or more waiting for Keep or Drop (Q43).
    idle_prompt: Option<(i64, i64)>,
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
}

impl App {
    fn new(config_path: PathBuf, store_path: PathBuf) -> rusqlite::Result<Self> {
        let mut store = Store::open(&store_path)?;
        let config = Config::load(&config_path);
        store.set_account(config.account.as_deref());
        // shortcut: an entry left running by a crash goes on and counts the time the app was down; sleep is covered by the idle prompt.
        let running = store.running()?;
        let timer_on = Arc::new(AtomicBool::new(running.is_some()));
        Ok(Self {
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
            uploads: Vec::new().into_iter(),
            sync_at: 0,
            meter: None,
            idle_events: None,
            idle_prompt: None,
            flush_at: 0,
            timer_on,
            search: String::new(),
            new_task: String::new(),
            last_synced: None,
        })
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
                        self.idle_prompt = Some((since, back));
                    }
                }
            }
        }
    }

    /// Keeps or drops the idle span the user was asked about.
    fn answer_idle(&mut self, answer: IdleAnswer, now: i64) {
        let Some((since, back)) = self.idle_prompt.take() else {
            return;
        };
        let task = self.running.as_ref().map(|running| running.task_id);
        let result = match (answer, task) {
            (IdleAnswer::Keep, _) | (_, None) => Ok(()),
            (IdleAnswer::DropAndContinue, Some(task)) => self.store.stop(since).and_then(|()| {
                self.running = Some(self.store.start(task, back)?);
                Ok(())
            }),
            (IdleAnswer::DropAndStop, Some(_)) => self.store.stop(since).map(|()| {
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
        self.sync_at = 0;
    }

    /// Starts a time entry on the picked task.
    fn start_timer(&mut self, now: i64) {
        let Some(task_id) = self.task else {
            return;
        };
        // Input so far belongs to the entry that was running, if any.
        self.flush_activity(now);
        match self.store.start(task_id, now) {
            Ok(running) => self.running = Some(running),
            Err(e) => self.message = format!("Could not save the time entry: {e}"),
        }
        self.timer_on
            .store(self.running.is_some(), Ordering::Relaxed);
    }

    /// Stops the running time entry.
    fn stop_timer(&mut self, now: i64) {
        self.flush_activity(now);
        self.timer_on.store(false, Ordering::Relaxed);
        match self.store.stop(now) {
            Ok(()) => {
                self.running = None;
                // The stopped entry is uploaded now, not at the next round.
                self.sync_at = 0;
            }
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
        self.new_task.clear();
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

    /// Starts a sync round when one is due: check the token, pull the projects, upload the time entries.
    fn sync_when_due(&mut self, ctx: &egui::Context, now: i64) {
        if self.pending.is_none() && self.config.token.is_some() && now >= self.sync_at {
            self.sync_at = now + SYNC_EVERY;
            self.check_token(ctx);
        }
    }

    /// Uploads the next time entry of this sync round, one call at a time.
    fn upload_next(&mut self, ctx: &egui::Context) {
        let Some(entry) = self.uploads.next() else {
            return;
        };
        self.request_as_user(ctx, move |url, token| {
            let taken = api::upload_entry(url, token, &entry);
            Reply::Uploaded(entry.client_id, taken)
        });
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
                match self.store.unsynced() {
                    Ok(entries) => self.uploads = entries.into_iter(),
                    Err(e) => self.message = format!("Could not read the time entries: {e}"),
                }
                self.upload_next(ctx);
            }
            Reply::Uploaded(client_id, Ok(true)) => {
                if let Err(e) = self.store.mark_synced(&client_id) {
                    self.message = format!("Could not save the time entry: {e}");
                }
                self.upload_next(ctx);
            }
            Reply::Uploaded(_, Ok(false)) => {
                // The entry is not lost: it is offered to the server again at every round.
                self.message = "The server refused a time entry, it stays on this computer".into();
                self.upload_next(ctx);
            }
            Reply::TaskCreated(project_id, Ok(task)) => {
                let task_id = task.id;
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
            | Reply::Uploaded(_, Err(ApiError::Unauthorized))
            | Reply::TaskCreated(_, Err(ApiError::Unauthorized))
            | Reply::TaskCompleted(_, Err(ApiError::Unauthorized)) => {
                self.log_out();
                self.message = "The server no longer accepts this login, log in again".into();
            }
            // The token is kept when the server is unreachable, the app must keep working offline.
            Reply::Login(Err(ApiError::Other(e)))
            | Reply::Me(Err(ApiError::Other(e)))
            | Reply::Projects(Err(ApiError::Other(e)))
            | Reply::Uploaded(_, Err(ApiError::Other(e)))
            | Reply::TaskCreated(_, Err(ApiError::Other(e)))
            | Reply::TaskCompleted(_, Err(ApiError::Other(e))) => self.message = e,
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

    /// Hubstaff's layout (Q59): timer, today and projects on the left, the picked project's tasks on the right.
    fn signed_in(&mut self, ctx: &egui::Context) {
        let today = self.store.today_by_task(now()).unwrap_or_default();
        egui::SidePanel::left("projects")
            .exact_width(320.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(theme::BG_DEEP).inner_margin(16))
            .show(ctx, |ui| {
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    self.account_footer(ui);
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        self.idle_question(ui);
                        self.timer(ui, &today);
                        ui.add_space(8.0);
                        self.project_list(ui, &today);
                    });
                });
            });
        self.task_detail(ctx);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG).inner_margin(20))
            .show(ctx, |ui| self.task_pane(ctx, ui));
    }

    /// "Last synced", who is logged in, and Log out, pinned to the bottom of the left column.
    fn account_footer(&mut self, ui: &mut egui::Ui) {
        if ui.button("Log out").clicked() {
            self.log_out();
        }
        match &self.user {
            Some(user) => ui.weak(format!("{} · {:?}", user.email, user.role)),
            None => ui.weak(&self.config.server_url),
        };
        let synced = self.last_synced.map_or("Not synced yet".into(), |at| {
            format!("Last synced at {}", local_time(at))
        });
        ui.horizontal(|ui| {
            ui.weak(synced);
            if self.pending.is_some() {
                ui.spinner();
            }
        });
        ui.separator();
    }

    /// The idle question of Q43, shown above the timer until answered.
    fn idle_question(&mut self, ui: &mut egui::Ui) {
        let Some((since, back)) = self.idle_prompt else {
            return;
        };
        egui::Frame::new()
            .fill(theme::CARD)
            .stroke(egui::Stroke::new(1.0_f32, theme::PRIMARY))
            .corner_radius(12)
            .inner_margin(12)
            .show(ui, |ui| {
                let text = format!(
                    "You were idle {} min ({} to {}).",
                    (back - since) / 60,
                    local_time(since),
                    local_time(back)
                );
                ui.label(egui::RichText::new(text).strong());
                ui.horizontal_wrapped(|ui| {
                    let keep = egui::RichText::new("Keep")
                        .strong()
                        .color(theme::PRIMARY_FG);
                    if ui
                        .add(egui::Button::new(keep).fill(theme::PRIMARY))
                        .clicked()
                    {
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
        ui.add_space(12.0);
    }

    /// The clock pill with the round start/stop button, what it tracks, and today's total.
    fn timer(&mut self, ui: &mut egui::Ui, today: &HashMap<i64, i64>) {
        let running = self
            .running
            .as_ref()
            .map(|running| (running.task_id, now() - running.started_at));
        let (seconds, color, stroke) = match running {
            Some((_, seconds)) => (seconds, theme::PRIMARY, theme::PRIMARY),
            None => (0, theme::MUTED, theme::BORDER_STRONG),
        };
        egui::Frame::new()
            .fill(theme::CARD)
            .stroke(egui::Stroke::new(1.0_f32, stroke))
            .corner_radius(28)
            .inner_margin(egui::Margin::symmetric(18, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(clock(seconds))
                            .monospace()
                            .size(30.0)
                            .color(color),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Round like Hubstaff's play button; the label says what it does for screen readers too.
                        let (icon, enabled) = if running.is_some() {
                            ("■", true)
                        } else {
                            ("▶", self.task.is_some())
                        };
                        let button = egui::Button::new(
                            egui::RichText::new(icon)
                                .size(18.0)
                                .color(theme::PRIMARY_FG),
                        )
                        .fill(theme::PRIMARY)
                        .corner_radius(22)
                        .min_size(egui::vec2(44.0, 44.0));
                        let clicked = ui
                            .add_enabled(enabled, button)
                            .on_hover_text(if running.is_some() { "Stop" } else { "Start" })
                            .clicked();
                        if clicked && running.is_some() {
                            self.stop_timer(now());
                        } else if clicked {
                            self.start_timer(now());
                        }
                    });
                });
            });
        if running.is_some() {
            // The clock on screen moves once a second.
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
        let tracking = match (running, self.task) {
            (Some((task_id, _)), _) | (None, Some(task_id)) => self.task_label(task_id),
            (None, None) => "Pick a project and a task".into(),
        };
        ui.add_space(4.0);
        ui.label(egui::RichText::new(tracking).strong());
        ui.weak(format!("Today: {}", hours(today.values().sum())));
    }

    /// Search, the organization name, and every project with the time tracked on it today.
    fn project_list(&mut self, ui: &mut egui::Ui, today: &HashMap<i64, i64>) {
        let search = ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text(egui::RichText::new("Search projects").color(theme::MUTED))
                .desired_width(f32::INFINITY),
        );
        theme::focus_ring(ui, &search);
        ui.add_space(4.0);
        if let Some(user) = &self.user {
            ui.label(
                egui::RichText::new(&user.organization.name)
                    .small()
                    .color(theme::MUTED),
            );
        }
        let rows: Vec<_> = self
            .shown_projects()
            .into_iter()
            .map(|project| {
                (
                    project.id,
                    project.name.clone(),
                    project
                        .tasks
                        .iter()
                        .filter_map(|task| today.get(&task.id))
                        .sum::<i64>(),
                )
            })
            .collect();
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for (id, name, seconds) in rows {
                    let picked = self.project == Some(id);
                    let row = ui.add_sized(
                        [ui.available_width(), 32.0],
                        egui::Button::selectable(picked, "").frame_when_inactive(false),
                    );
                    // The name sits left and today's time right, over the full-width row.
                    let painter = ui.painter_at(row.rect);
                    let color = if picked { theme::PRIMARY } else { theme::FG };
                    let font = egui::FontId::proportional(14.0);
                    painter.text(
                        row.rect.left_center() + egui::vec2(10.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        &name,
                        font.clone(),
                        color,
                    );
                    painter.text(
                        row.rect.right_center() - egui::vec2(10.0, 0.0),
                        egui::Align2::RIGHT_CENTER,
                        hours(seconds),
                        egui::FontId::monospace(13.0),
                        theme::MUTED,
                    );
                    row.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            true,
                            picked,
                            &name,
                        )
                    });
                    if row.clicked() && !picked {
                        self.project = Some(id);
                        self.task = None;
                    }
                }
            });
    }

    /// The picked task's details with Complete, docked at the bottom of the task pane.
    ///
    /// Resizable by dragging its top edge: 180 px by default, never below 120.
    fn task_detail(&mut self, ctx: &egui::Context) {
        let picked = self
            .projects
            .iter()
            .filter(|p| Some(p.id) == self.project)
            .flat_map(|p| &p.tasks);
        let Some(task) = picked
            .into_iter()
            .find(|task| Some(task.id) == self.task && !task.archived)
            .cloned()
        else {
            return;
        };
        let busy = self.pending.is_some();
        egui::TopBottomPanel::bottom("task_detail")
            .resizable(true)
            .default_height(180.0)
            .min_height(120.0)
            .frame(egui::Frame::new().fill(theme::CARD).inner_margin(20))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&task.name).size(18.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // A running task is stopped first, so its time entry does not point at a completed task mid-way.
                        let can = !busy
                            && self
                                .running
                                .as_ref()
                                .is_none_or(|running| running.task_id != task.id);
                        if ui.add_enabled(can, egui::Button::new("Complete")).clicked() {
                            self.complete_task(ctx, task.id);
                        }
                    });
                });
                ui.weak(format!("Updated {}", day(&task.updated_at)));
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        ui.label(task.description.as_deref().unwrap_or("No description"));
                    });
            });
    }

    /// The picked project's tasks: create, pick, see the details, complete.
    fn task_pane(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let Some(project) = self
            .projects
            .iter()
            .find(|p| Some(p.id) == self.project)
            .cloned()
        else {
            ui.heading("Tasks");
            ui.weak("Pick a project on the left.");
            ui.colored_label(theme::WARN, &self.message);
            return;
        };
        ui.heading(format!("Tasks · {}", project.name));
        ui.add_space(8.0);
        let busy = self.pending.is_some();
        ui.horizontal(|ui| {
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.new_task)
                    .hint_text(egui::RichText::new("Create a task").color(theme::MUTED))
                    .desired_width(ui.available_width() - 52.0),
            );
            theme::focus_ring(ui, &field);
            let enter = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            let add = ui
                .add_enabled(
                    !busy && !self.new_task.trim().is_empty(),
                    egui::Button::new("+").min_size(egui::vec2(40.0, 28.0)),
                )
                .on_hover_text("Create the task");
            if (add.clicked() || enter) && !busy {
                self.create_task(ctx);
            }
        });
        ui.add_space(8.0);
        let tasks: Vec<_> = project.tasks.iter().filter(|task| !task.archived).collect();
        // Fixed date columns at the right; the name takes the rest, as in Hubstaff's table.
        let date_x = |width: f32| [width - 230.0, width - 115.0];
        let header = ui.allocate_space(egui::vec2(ui.available_width(), 22.0)).1;
        let small = egui::FontId::proportional(11.0);
        for (x, title) in [
            (10.0, "TASK"),
            (date_x(header.width())[0], "CREATED"),
            (date_x(header.width())[1], "UPDATED"),
        ] {
            let at = header.left_center() + egui::vec2(x, 0.0);
            ui.painter().text(
                at,
                egui::Align2::LEFT_CENTER,
                title,
                small.clone(),
                theme::MUTED,
            );
        }
        // The list scrolls on its own, so many tasks never push the detail panel out of sight.
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .max_height(ui.available_height() - 40.0)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .show(ui, |ui| {
                for task in &tasks {
                    let picked = self.task == Some(task.id);
                    let row = egui::Button::selectable(picked, "").frame_when_inactive(false);
                    let row = ui.add_sized([ui.available_width(), 30.0], row);
                    row.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            true,
                            picked,
                            &task.name,
                        )
                    });
                    let painter = ui.painter_at(row.rect);
                    let color = if picked { theme::PRIMARY_FG } else { theme::FG };
                    let font = egui::FontId::proportional(14.0);
                    let name_at = row.rect.left_center() + egui::vec2(10.0, 0.0);
                    painter.text(name_at, egui::Align2::LEFT_CENTER, &task.name, font, color);
                    let [created_x, updated_x] = date_x(row.rect.width());
                    for (x, stamp) in [(created_x, &task.created_at), (updated_x, &task.updated_at)]
                    {
                        let at = row.rect.left_center() + egui::vec2(x, 0.0);
                        let dim = if picked {
                            theme::PRIMARY_FG
                        } else {
                            theme::MUTED
                        };
                        painter.text(
                            at,
                            egui::Align2::LEFT_CENTER,
                            day(stamp),
                            egui::FontId::proportional(13.0),
                            dim,
                        );
                    }
                    if row.clicked() && self.running.is_none() {
                        self.task = Some(task.id);
                    }
                }
            });
        ui.add_space(8.0);
        ui.weak(format!("Showing {} tasks", tasks.len()));
        ui.colored_label(theme::WARN, &self.message);
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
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
        self.sync_when_due(ctx, now());
        // shortcut: a round starts only when the window repaints, and a compositor may not repaint a hidden window; sync from a thread of its own if entries must go up while the app is out of sight.
        ctx.request_repaint_after(Duration::from_secs(SYNC_EVERY as u64));
        if self.config.token.is_some() {
            self.signed_in(ctx);
            return;
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.set_max_width(360.0);
                ui.heading("hivetime");
                ui.add_space(8.0);
                self.login_form(ctx, ui);
                ui.colored_label(ui.visuals().warn_fg_color, &self.message);
            });
        });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // A closed app tracks nothing, so the time entry ends here.
        self.stop_timer(now());
    }
}

/// A Unix second as the local `HH:MM` the user sees on their clock.
fn local_time(seconds: i64) -> String {
    // shortcut: no timezone crate; `date` turns the second into local time, fine for a prompt shown at a human pace.
    std::process::Command::new("date")
        .args(["-d", &format!("@{seconds}"), "+%H:%M"])
        .output()
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|text| text.trim().to_string())
        .unwrap_or_else(|| clock(seconds % 86_400)[..5].to_string())
}

/// Seconds as `H:MM`, Hubstaff's form for today's totals.
fn hours(seconds: i64) -> String {
    format!("{}:{:02}", seconds / 3600, seconds / 60 % 60)
}

/// The date part of a server timestamp.
fn day(stamp: &Option<String>) -> String {
    // shortcut: shows the UTC date; switch to local time if people near midnight find it confusing.
    stamp
        .as_deref()
        .and_then(|stamp| stamp.get(..10))
        .unwrap_or("-")
        .to_string()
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
            .with_inner_size([960.0, 640.0])
            .with_min_inner_size([720.0, 480.0]),
        vsync: false,
        ..Default::default()
    }
}

fn main() -> eframe::Result {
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
                            let _ = std::process::Command::new("notify-send")
                                .args(["hivetime", &text])
                                .spawn();
                        }
                    }
                }
            });
            if let Some(events) = events {
                app.idle_events = Some(events);
                app.enable_activity(now());
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use std::fs;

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
        Store::open(&db_path(app)).unwrap()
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
    fn pulled_projects_start_the_upload_of_waiting_entries() {
        let mut app = tracked("upload-starts", &[1000]);
        app.handle(&egui::Context::default(), Reply::Projects(Ok(projects())));
        assert!(app.pending.is_some());
    }

    #[test]
    fn a_running_entry_is_not_uploaded() {
        let mut app = tracking("upload-running");
        app.handle(&egui::Context::default(), Reply::Projects(Ok(projects())));
        assert!(app.pending.is_none());
    }

    #[test]
    fn an_uploaded_entry_no_longer_waits() {
        let mut app = pulled(tracked("uploaded", &[1000]));
        let id = waiting(&app).remove(0);
        app.handle(&egui::Context::default(), Reply::Uploaded(id, Ok(true)));
        assert_eq!(waiting(&app), Vec::<String>::new());
        assert!(app.pending.is_none());
    }

    #[test]
    fn an_uploaded_entry_is_followed_by_the_next_one() {
        let mut app = pulled(tracked("upload-next", &[1000, 2000]));
        let ids = waiting(&app);
        app.handle(
            &egui::Context::default(),
            Reply::Uploaded(ids[0].clone(), Ok(true)),
        );
        assert_eq!(waiting(&app), ids[1..]);
        assert!(app.pending.is_some());
    }

    #[test]
    fn a_refused_entry_keeps_waiting_and_the_next_one_is_uploaded() {
        let mut app = pulled(tracked("upload-refused", &[1000, 2000]));
        let ids = waiting(&app);
        app.handle(
            &egui::Context::default(),
            Reply::Uploaded(ids[0].clone(), Ok(false)),
        );
        assert_eq!(waiting(&app), ids);
        assert!(app.pending.is_some());
        assert!(!app.message.is_empty());
    }

    #[test]
    fn an_unreachable_server_ends_the_upload_and_the_entries_keep_waiting() {
        let mut app = pulled(tracked("upload-offline", &[1000, 2000]));
        let ids = waiting(&app);
        app.handle(
            &egui::Context::default(),
            Reply::Uploaded(ids[0].clone(), Err(unreachable())),
        );
        assert_eq!(waiting(&app), ids);
        assert!(app.pending.is_none());
        assert_eq!(app.message, "Could not reach the server");
        assert_eq!(app.config.token.as_deref(), Some("tok-123"));
    }

    #[test]
    fn a_token_rejected_on_an_upload_is_forgotten_on_disk() {
        let mut app = pulled(tracked("upload-rejected", &[1000]));
        let ids = waiting(&app);
        app.handle(
            &egui::Context::default(),
            Reply::Uploaded(ids[0].clone(), Err(ApiError::Unauthorized)),
        );
        assert_eq!(Config::load(&app.config_path).token, None);
        assert_eq!(waiting(&app), ids);
        assert!(!app.message.is_empty());
    }

    #[test]
    fn waiting_entries_are_uploaded_after_a_restart() {
        let mut app = restarted(tracked("upload-restart", &[1000]));
        app.handle(&egui::Context::default(), Reply::Projects(Ok(projects())));
        assert!(app.pending.is_some());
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
    fn stop_makes_a_sync_due() {
        let mut app = tracking("sync-stop");
        let ctx = egui::Context::default();
        app.sync_when_due(&ctx, 1000);
        app.pending = None;
        app.stop_timer(1010);
        app.sync_when_due(&ctx, 1011);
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
        app.handle(&ctx, Reply::Projects(Ok(projects())));
        assert!(app.pending.is_none(), "an upload started for Bob");
        assert_eq!(stored(&app).entries().unwrap().len(), 1);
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
        app.handle(&ctx, Reply::Projects(Ok(projects())));
        assert!(app.pending.is_some());
    }

    #[test]
    fn the_window_uses_the_humblebee_theme() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let visuals = ctx.style().visuals.clone();
        assert!(visuals.dark_mode);
        assert_eq!(
            visuals.panel_fill,
            egui::Color32::from_rgb(0x11, 0x11, 0x11)
        );
        assert_eq!(visuals.selection.bg_fill, theme::PRIMARY);
        assert_eq!(theme::PRIMARY, egui::Color32::from_rgb(0xff, 0xb9, 0x02));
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
        assert_eq!(app.idle_prompt, Some((1_100, 1_400)));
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
    fn the_window_opens_wide_enough_for_three_columns() {
        assert_eq!(native_options().viewport.inner_size, Some(egui::vec2(1280.0, 800.0)));
    }

    #[test]
    fn a_row_play_button_switches_the_running_task() {
        let mut app = pulled(app("row-play", Some("tok-123")));
        app.project = Some(1);
        app.projects[0].tasks.push(task_named(12, "Build"));
        app.start_task(11, 1_000);
        app.start_task(12, 1_600);
        assert_eq!(app.running.as_ref().map(|running| running.task_id), Some(12));
        assert_eq!(app.task, Some(12));
        // The first entry ended when the second began; only finished entries wait for upload.
        let entries = stored(&app).unsynced().unwrap();
        assert_eq!(entries.iter().map(|entry| entry.task_id).collect::<Vec<_>>(), [11]);
    }

    #[test]
    fn a_task_can_be_picked_while_another_one_runs() {
        let mut app = pulled(app("pick-while-running", Some("tok-123")));
        app.project = Some(1);
        app.projects[0].tasks.push(task_named(12, "Build"));
        app.start_task(11, 1_000);
        app.pick_task(12);
        assert_eq!(app.task, Some(12));
        assert_eq!(app.running.as_ref().map(|running| running.task_id), Some(11));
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
}
