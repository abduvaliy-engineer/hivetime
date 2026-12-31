# Releasing hivetime

Versions follow [SemVer](https://semver.org): `MAJOR.MINOR.PATCH`.

- PATCH: bug fixes only (0.1.0 to 0.1.1).
- MINOR: new features that keep working with the same server (0.1.1 to 0.2.0).
- MAJOR: changes that break old desktop apps or old data. Until the web dashboard ships we stay on 0.x (Q143); 1.0.0 comes when the Dashboard, Time, Projects and Members pages have all replaced the Jinja2 pages (Q138). Each page before that is a 0.x minor release.

One version covers the whole repo: `desktop/Cargo.toml` and `server/pyproject.toml` carry the same number, and the git tag is that number with a `v` in front.

## Steps

1. On a `release/vX.Y.Z` branch off `dev`:
    - set `version = "X.Y.Z"` in `desktop/Cargo.toml` and `server/pyproject.toml`;
    - run `cargo build` in `desktop/` so `Cargo.lock` picks up the new number;
    - move the `Unreleased` notes in `CHANGELOG.md` under `## [X.Y.Z] - YYYY-MM-DD`.
2. PR it into `dev`, then a release PR `dev` into `main`.
3. After the merge, tag `main` and publish the release:

    ```sh
    git checkout main && git pull
    git tag -a vX.Y.Z -m "hivetime X.Y.Z"
    git push origin vX.Y.Z
    gh release create vX.Y.Z --title "hivetime X.Y.Z" --notes "<the CHANGELOG section>"
    ```

    The `windows-setup` and `mac-dmg` workflows then build `hivetime-setup-X.Y.Z.exe` and `hivetime-X.Y.Z.dmg` and attach them to the release (they make the release when `gh release create` was skipped).

4. On Windows people run the new setup program over the old version, and on a Mac they drag the new app over the old one. Others update with `./hivetime.sh update`. It builds the newest `vX.Y.Z` tag and refuses a tag whose `desktop/Cargo.toml` says another version, so a forgotten bump shows up at once.

Never move or delete a pushed tag: fix forward with the next PATCH release.
