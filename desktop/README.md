# hivetime desktop

egui (eframe 0.33, glow) app. It logs in to the server, lets you pick a project and task, and tracks time on the task with Start and Stop.

```sh
cargo run --release   # run the app
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

- The login screen has a Server URL field. The default is the tailnet address `http://100.100.2.30:8300`.
- After a login the server URL and the token are saved to `~/.config/hivetime/config.json` (mode 600). Log out removes the token.
- On start a stored token is checked with `GET /api/auth/me`. If the server rejects it the app asks for a login again; if the server is unreachable the token is kept.
- Plain `http` only for now, an `https` URL gives an error (see the ureq line in `Cargo.toml`).

## Timer

- The projects and tasks come from `GET /api/projects` each time the server accepts the token, and are cached, so they can be picked with no network. Archived ones are not offered.
- Start saves a time entry to the local SQLite database `~/.local/share/hivetime/hivetime.db` with a new UUID as its `client_id`. Stop, Log out and closing the window end it. Nothing is sent to the server yet.
- Times are Unix seconds. A stop is always at least one second after the start, because the server refuses an entry that does not stop after it starts.
- If the app dies without closing (crash, power loss), the time entry is still running at the next start and includes the time the app was down.
