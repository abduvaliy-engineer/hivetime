# hivetime desktop

egui (eframe 0.33, glow) app for Windows, macOS and Linux (Q167). It logs in to the server, lets you pick a project and task, tracks time on the task with Start and Stop, and uploads the time entries to the server.

```sh
cargo run --release   # run the app
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

- The login card has a "Change server" link under the Log in button. Click it to type the address of your own server, like `http://192.168.1.10:8300` (Q177). The default is the tailnet address `http://100.100.2.30:8300`.
- A login that works saves the server address and the token to the config file. Log out removes the token and keeps the address. The file is:
  - Linux: `~/.config/hivetime/config.json` (mode 600)
  - macOS: `~/Library/Application Support/hivetime/config.json`
  - Windows: `%APPDATA%\hivetime\config.json`
- You can change servers at any time: each time entry goes only to the server it was tracked on (Q183), see Sync.
- On start a stored token is checked with `GET /api/auth/me`. If the server rejects it the app asks for a login again; if the server is unreachable the token is kept.
- Plain `http` only for now, the login card refuses an `https` address (see the ureq line in `Cargo.toml`).

## Update notice

- At start and every 6 hours the app runs `git ls-remote --tags` on the GitHub repo (git is there already: the installers need it) and reads the release tags (`vX.Y.Z`). It has no API rate limit and needs no TLS in the app (Q172).
- When a release is newer than the running app it shows one notification per version and a line under "Last synced": "hivetime X.Y.Z is out. Update with: ./hivetime.sh update" (`.\hivetime.ps1 update` on Windows, or the new setup program with a Download button when it was installed with one). It never updates by itself, and a failed check stays silent.

## Timer

- The projects and tasks come from `GET /api/projects` each time the server accepts the token, and are cached, so they can be picked with no network. Archived ones are not offered.
- Start saves a time entry to the local SQLite database `hivetime.db` (`~/.local/share/hivetime` on Linux, beside the config on macOS and Windows) with a new UUID as its `client_id`. Stop, Log out and closing the window end it.
- Times are Unix seconds. A stop is always at least one second after the start, because the server refuses an entry that does not stop after it starts.
- While the timer runs the app saves a heartbeat about once a minute. If it dies without closing (crash, power cut), the time entry is still running at the next start, and when the last heartbeat is 5 minutes old or more the app asks what to do with the time since then: Keep, Drop and continue, or Drop and stop (Q178). No answer keeps it. A shorter gap counts as tracked time.

## Sync

- A sync round checks the token, pulls the projects and tasks, then uploads every stopped time entry the server does not have yet with `POST /api/time-entries`, oldest first, one per request.
- A round runs when the app starts, after a login, right after Stop, and otherwise once the last round is 60 seconds old. Nothing has to be pressed after the network comes back.
- The server keeps one time entry per `client_id`, so an upload whose answer was lost is sent again and still shows once. An entry is marked `synced` in the local database only after the server answered 201 or 200, and is never deleted from it.
- An entry the server refuses (404 or 422) stays on the computer, shows a message and is offered again at every round; the other entries still go up.
- A round starts when the window repaints. A window the compositor does not draw (another workspace) waits until it is shown again.
- Each entry keeps the account and the server it was tracked on, and it goes up with its activity and screenshots only when that account is logged in there. Time waiting for another server is named under "Last synced"; log in to that server again to upload it (Q183).
- Addresses are compared as text without the trailing slash, capitals in the host and port 80. A server you reach by a name and by an IP address counts as two.
- Entries from versions before this belong to the server in the config file. If that file is missing, they belong to the next server you log in to.
