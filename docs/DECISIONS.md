# Decisions

- Q1: Own project, public repo `abduvaliy-engineer/hivetime`.
- Q2: Built from scratch. solidtime (used by HBAI `int-stack-timetracker`) and Hubstaff are references only.
- Q3: Full Hubstaff scope (timer, idle, activity %, screenshots), built in phases.
- Q4: Multi-user organization with Owner and Member roles.
- Q5: Linux (Hyprland/Wayland) first, Windows later.
- Q6: Overturned. Desktop is Rust, not Electron (memory use).
- Q7: Desktop keeps working offline (local SQLite) and syncs later.
- Q8: Opus plans and reviews; Fable `claude-fable-5-2` on provider `claude-personal` codes each kanban task; Abduvaliy approves merges.
- Q9: Desktop UI is egui.
- Q10: Backend is Python.
- Q11: SQLite on server and in the app; Postgres later if needed.
- Q12/Q19: One repo, `desktop/` (Cargo) and `server/` (uv). OpenAPI is the contract.
- Q13: Only the dashboard (Owner) creates projects and tasks.
- Q14: Dashboard may edit or delete entries; no manual adding in v1.
- Q15: Email + password login, app keeps a token.
- Q23: Login is plain email + password only, password stored hashed (argon2id). No OAuth, email verification or password reset for now.
- Q16: Phase order: core tracking, idle, activity %, screenshots.
- Q17: Plain FastAPI + SQLAlchemy + Alembic with uv, docs at `/docs`.
- Q18: Dashboard is Jinja2 + htmx served by FastAPI.
- Q20: Activity via `/dev/input` (user in `input` group), counts only. Idle via Wayland idle protocol. Screenshots via `grim`.
- Q21: Docker compose on `dev-acad-kr-s1` as `academy` (not `hbai-academy`), bound to tailnet IP `100.100.2.30:8300`. Screenshots in a volume, paths in DB.
- Q22: Name is hivetime.
- Q24: Members may edit their own time, but only with a reason, like Hubstaff (details in Open).
- Q25: Tokens do not expire. Offboarding = remove the user, which kills their token at once (token lookup joins users; already true in PR #2).
- Q25b/Q29: No open sign-up. Invites are on hold: for now only the first Owner (Abduvaliy's email), created by a server command, can log in.
- Q26: Moot once sign-up is removed.
- Q27: No. Q31: PRs 1-5 merged as they were; review fixes plus Q24/Q28/Q30 go in one follow-up PR.
- Q28: Member edits/deletes own time with a required reason; Owner sees the change history; no approval step for now.
- Q30: Removing a person kills their login and token but keeps their past hours, shown as "<name> (removed)".
- Q32: PRs #6 and #7 merged as they were; fixes in follow-up PRs.
- Q33: Review fixes written by Opus (not Fable) to save the user's Fable usage: #9 server, #10 desktop.
- Q34: Merged #9, #8, #10 in that order.
- Q35/Q36: Logo made with the ElevenLabs image API (gpt-image-2); option 1, a honeycomb cell with a clock face, in honey yellow on #111. Window icon and dashboard favicon/header.
- Q62: `hivetime.sh` at the repo root installs the desktop app per user by building it from source with cargo (`~/.local/bin`, a desktop entry and icon). No sudo, no prebuilt binaries.
- Q63: Releases follow SemVer as git tags `vX.Y.Z` matching `desktop/Cargo.toml`. 0.x releases until the web dashboard ships, then 1.0.0. Steps in `docs/RELEASING.md`.
- Q64: `hivetime.sh` commands: install [version], uninstall [--purge], update, status, version. Uninstall keeps the config and the local time entries unless `--purge`.
- Design: HumbleBee AI website colors and fonts, see docs/DESIGN.md.

## Spike results
- egui 0.33 (glow) on Hyprland: 29 MB RssAnon, 72 MB PSS, 125 MB RSS (RSS is mostly shared Mesa/GL libs). Release binary 16 MB.
- Hyprland offers `ext_idle_notifier_v1`; binding it from Rust (wayland-client 0.31) works. An idle event was not observed in a 6 s test (user likely active); recheck in phase 2.

## Open
- Phase 2: confirm idle/resume events fire with hands off the keyboard.
