# Agent rules

- Read `docs/PLAN.md`, `docs/DECISIONS.md` and `GLOSSARY.md` before any task. Use the glossary's words in code.
- Test-first: one `test:` commit with failing tests (message lists why each fails), then the `feat:` commit that turns them green.
- Branches `feature/<name>` off `dev`, PR into `dev`. Commits `type: Capitalized message`.
- No em-dashes anywhere. Comments only for the why, one line.
- Python: Google-style docstrings with `Args:` / `Returns:` / `Raises:`; thin routers that call a service module.
- Rust: `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test` must pass.
- Never commit `.env` or secrets.
- UI work: load the `apple-design` skill and follow `docs/DESIGN.md` for colors and fonts.
- API docs live at `/docs`. The OpenAPI spec is the contract between `desktop/` and `server/`.
