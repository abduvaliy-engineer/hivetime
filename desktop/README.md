# hivetime desktop

egui (eframe 0.33, glow) app for Windows, macOS and Linux (Q167). It logs in to the server, lets you pick a project and task, tracks time on the task with Start and Stop, and uploads the time entries to the server.

```sh
cargo run --release   # run the app
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

- The login screen has a Server URL field. The default is the tailnet address `http://100.100.2.30:8300`.
- After a login the server URL and the token are saved to `config.json` in the user config folder: `~/.config/hivetime` on Linux (mode 600), `~/Library/Application Support/hivetime` on macOS, `%APPDATA%\hivetime` on Windows. Log out removes the token.
- On start a stored token is checked with `GET /api/auth/me`. If the server rejects it the app asks for a login again; if the server is unreachable the token is kept.
- Plain `http` only for now, an `https` URL gives an error (see the ureq line in `Cargo.toml`).

## Update notice

- At start and every 6 hours the app runs `git ls-remote --tags` on the GitHub repo (git is there already: the installers need it) and reads the release tags (`vX.Y.Z`). It has no API rate limit and needs no TLS in the app (Q172).
- When a release is newer than the running app it shows one notification per version and a line under "Last synced": "hivetime X.Y.Z is out. Update with: ./hivetime.sh update" (`.\hivetime.ps1 update` on Windows). It never updates by itself, and a failed check stays silent.

## Timer

- The projects and tasks come from `GET /api/projects` each time the server accepts the token, and are cached, so they can be picked with no network. Archived ones are not offered.
- Start saves a time entry to the local SQLite database `hivetime.db` (`~/.local/share/hivetime` on Linux, beside the config on macOS and Windows) with a new UUID as its `client_id`. Stop, Log out and closing the window end it.
- Times are Unix seconds. A stop is always at least one second after the start, because the server refuses an entry that does not stop after it starts.
- If the app dies without closing (crash, power loss), the time entry is still running at the next start and includes the time the app was down.

## Sync

- A sync round checks the token, pulls the projects and tasks, then uploads every stopped time entry the server does not have yet with `POST /api/time-entries`, oldest first, one per request.
- A round runs when the app starts, after a login, right after Stop, and otherwise once the last round is 60 seconds old. Nothing has to be pressed after the network comes back.
- The server keeps one time entry per `client_id`, so an upload whose answer was lost is sent again and still shows once. An entry is marked `synced` in the local database only after the server answered 201 or 200, and is never deleted from it.
- An entry the server refuses (404 or 422) stays on the computer, shows a message and is offered again at every round; the other entries still go up.
- A round starts when the window repaints. A window the compositor does not draw (another workspace) waits until it is shown again.
- Entries carry no user: what one user tracked and did not upload before logging out is uploaded as the next user who logs in on the same computer.
