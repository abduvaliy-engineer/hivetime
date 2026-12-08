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
- Q16: Phase order: core tracking, idle, activity %, screenshots.
- Q17: Plain FastAPI + SQLAlchemy + Alembic with uv, docs at `/docs`.
- Q18: Dashboard is Jinja2 + htmx served by FastAPI.
- Q20: Activity via `/dev/input` (user in `input` group), counts only. Idle via Wayland idle protocol. Screenshots via `grim`.
- Q21: Docker compose on `dev-acad-kr-s1` as `academy` (not `hbai-academy`), bound to tailnet IP `100.100.2.30:8300`. Screenshots in a volume, paths in DB.
- Q22: Name is hivetime.

## Open
- Spike before phase 1 desktop tasks: egui RAM on Hyprland; Wayland idle protocol from Rust.
