#!/usr/bin/env bash
# End-to-end check of hivetime.sh against a throwaway HOME and a local origin clone; no network.
# No pipefail: grep -q closes the pipe early and the writer's SIGPIPE would count as a failure.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap '[ -n "${KEEP:-}" ] || rm -rf "$tmp"' EXIT

export RUSTUP_HOME=${RUSTUP_HOME:-$HOME/.rustup} CARGO_HOME=${CARGO_HOME:-$HOME/.cargo}
export HOME=$tmp/home
export XDG_DATA_HOME=$HOME/.local/share XDG_CONFIG_HOME=$HOME/.config
# Reuses the repo's build cache so the test does not compile every crate again.
export CARGO_TARGET_DIR=$root/desktop/target
export HIVETIME_REPO=$tmp/origin
# No tags: the test makes its own releases, and real ones would clash with them.
git clone -q --no-tags "$root" "$HIVETIME_REPO"
git -C "$HIVETIME_REPO" config user.email test@example.com
git -C "$HIVETIME_REPO" config user.name test

sh=$root/hivetime.sh
bin=$HOME/.local/bin/hivetime
passed=0
# Where hivetime.sh and the app keep things on this system (Q170).
if [ "$(uname -s)" = Darwin ]; then
    mac=1
    config_dir="$HOME/Library/Application Support/hivetime"
    data_dir=$config_dir
else
    mac=
    config_dir=$XDG_CONFIG_HOME/hivetime
    data_dir=$XDG_DATA_HOME/hivetime
fi
app=$HOME/Applications/hivetime.app

check() {
    if eval "$2"; then
        passed=$((passed + 1))
    else
        echo "FAIL: $1" >&2
        exit 1
    fi
}

check "status before install says not installed" '"$sh" status | grep -q "not installed"'
check "version before install says not installed" '"$sh" version | grep -q "not installed"'

"$sh" install >/dev/null
check "install with no release builds the default branch" '[ -x "$bin" ] && "$bin" --version | grep -q "^hivetime 0\.1\.0$"'
if [ -n "$mac" ]; then
    check "install adds an app bundle" '[ -x "$app/Contents/MacOS/hivetime" ] && grep -q "<string>hivetime</string>" "$app/Contents/Info.plist"'
    check "the bundle carries the icon" '[ -f "$app/Contents/Resources/logo-256.png" ]'
else
    check "install adds a desktop entry" 'grep -q "^Exec=$bin$" "$XDG_DATA_HOME/applications/hivetime.desktop"'
    check "install adds the icon" '[ -f "$XDG_DATA_HOME/icons/hicolor/256x256/apps/hivetime.png" ]'
fi
check "status shows the branch build" '"$sh" status | grep -q "installed: hivetime 0.1.0"'

git -C "$HIVETIME_REPO" tag v0.1.0
git -C "$HIVETIME_REPO" tag v0.3.0-rc1
check "update moves to the newest release" '"$sh" update >/dev/null && "$sh" status | grep -q "release: v0.1.0"'
check "update on the newest release does nothing" '"$sh" update | grep -q "already up to date"'
check "install of an unknown release fails" '! "$sh" install 9.9.9 >/dev/null 2>&1'
check "install of a malformed version fails" '! "$sh" install 1.2 >/dev/null 2>&1'
git -C "$HIVETIME_REPO" tag v0.2.0
check "a tag that disagrees with Cargo.toml is refused" '! "$sh" install v0.2.0 >/dev/null 2>&1'
check "the refused tag left the installed release alone" '"$bin" --version | grep -q "^hivetime 0\.1\.0$"'

mkdir -p "$config_dir" && echo '{}' > "$config_dir/config.json"
touch "$data_dir/hivetime.db"
# A stand-in named hivetime: another copy of the app that must not block uninstall.
cp "$(command -v sleep)" "$tmp/hivetime" && "$tmp/hivetime" 30 &
other=$!
sleep 1
check "another hivetime copy running does not block uninstall" '"$sh" uninstall >/dev/null'
kill "$other" 2>/dev/null || true
check "uninstall removes the app" '[ ! -e "$bin" ] && [ ! -e "$XDG_DATA_HOME/applications/hivetime.desktop" ] && [ ! -e "$app" ]'
check "uninstall removes the source clone" '[ ! -e "$data_dir/src" ]'
check "uninstall keeps the config and time entries" '[ -f "$config_dir/config.json" ] && [ -f "$data_dir/hivetime.db" ]'
"$sh" uninstall --purge --yes >/dev/null
check "uninstall --purge removes config and time entries" '[ ! -e "$config_dir" ] && [ ! -e "$data_dir" ]'
check "an unknown command fails with usage" '! "$sh" frobnicate >/dev/null 2>&1'

echo "ok: $passed checks passed"
