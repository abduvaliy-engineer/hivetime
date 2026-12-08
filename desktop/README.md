# hivetime desktop

egui (eframe 0.33, glow) app. For now it logs in to the server and keeps the token.

```sh
cargo run --release   # run the app
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

- The login screen has a Server URL field. The default is the tailnet address `http://100.100.2.30:8300`.
- After a login the server URL and the token are saved to `~/.config/hivetime/config.json` (mode 600). Log out removes the token.
- On start a stored token is checked with `GET /api/auth/me`. If the server rejects it the app asks for a login again; if the server is unreachable the token is kept.
- Plain `http` only for now, an `https` URL gives an error (see the ureq line in `Cargo.toml`).
