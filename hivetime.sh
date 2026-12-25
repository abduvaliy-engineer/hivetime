#!/usr/bin/env bash
# hivetime installer: builds the desktop app from source with cargo and installs it for this user.
set -euo pipefail

REPO_URL=${HIVETIME_REPO:-https://github.com/abduvaliy-engineer/hivetime.git}
OS=$(uname -s)
DATA_HOME=${XDG_DATA_HOME:-$HOME/.local/share}
if [ "$OS" = Darwin ]; then
    # Where the app keeps its login and time entries on macOS (the dirs crate's config and data dir).
    CONFIG_DIR="$HOME/Library/Application Support/hivetime"
    DATA_DIR=$CONFIG_DIR
else
    CONFIG_DIR=${XDG_CONFIG_HOME:-$HOME/.config}/hivetime
    DATA_DIR=$DATA_HOME/hivetime
fi
SRC_DIR=$DATA_DIR/src
STAMP=$DATA_DIR/installed
BIN=$HOME/.local/bin/hivetime
DESKTOP_FILE=$DATA_HOME/applications/hivetime.desktop
ICON=$DATA_HOME/icons/hicolor/256x256/apps/hivetime.png
APP=$HOME/Applications/hivetime.app

usage() {
    cat <<EOF
Usage: $(basename "$0") <command> [options]

Commands:
  install [VERSION]          Build and install a release (e.g. 0.1.0 or v0.1.0).
                             Without VERSION: the newest release, or the default
                             branch when there is no release yet.
  update                     Install the newest release if it is newer.
  uninstall [--purge] [--yes]
                             Remove the app. --purge also deletes the login and
                             the time entries kept on this computer.
  status                     Show what is installed and what is available.
  version                    Print the installed version.

Needs git and cargo (https://rustup.rs). Installs to ~/.local/bin (and
~/Applications/hivetime.app on macOS), no sudo. Windows: use hivetime.ps1.
EOF
}

say() { printf '%s\n' "$*"; }
die() {
    printf 'hivetime.sh: %s\n' "$*" >&2
    exit 1
}

need() {
    command -v "$1" >/dev/null 2>&1 || die "$1 is not installed. $2"
}

# The executable a process runs: /proc on Linux, ps on macOS (which has no /proc).
exe_of() {
    if [ "$OS" = Darwin ]; then
        ps -o comm= -p "$1" 2>/dev/null
    else
        readlink "/proc/$1/exe" 2>/dev/null
    fi
}

# True when this user runs the installed binary; another copy (a dev build, a second install) does not count.
app_running() {
    local pid exe
    for pid in $(pgrep -x -u "$(id -u)" hivetime); do
        exe=$(exe_of "$pid") || continue
        # A replaced binary reads "<path> (deleted)".
        exe=${exe% (deleted)}
        [ "$exe" = "$BIN" ] || [ "$exe" = "$APP/Contents/MacOS/hivetime" ] && return 0
    done
    return 1
}

# Copies a file into place with a mode; the rename replaces it, so a running copy keeps working.
# macOS's install has no -D, so this stands in for `install -Dm<mode>` on both systems.
put() {
    local mode=$1 from=$2 to=$3
    mkdir -p "$(dirname "$to")"
    cp "$from" "$to.new"
    chmod "$mode" "$to.new"
    mv -f "$to.new" "$to"
}

# Read from the install record: a build older than --version would open its window instead.
installed_version() {
    [ -f "$STAMP" ] && printf 'hivetime %s\n' "$(cut -d' ' -f3 "$STAMP")" || true
}

# Clones the source once, then only fetches, so updates do not download everything again.
sync_source() {
    need git "Install it with your package manager."
    if [ -d "$SRC_DIR/.git" ]; then
        git -C "$SRC_DIR" fetch --quiet --tags --force --prune origin
    else
        mkdir -p "$DATA_DIR"
        git clone --quiet "$REPO_URL" "$SRC_DIR"
    fi
}

newest_release() {
    git -C "$SRC_DIR" tag --list 'v[0-9]*.[0-9]*.[0-9]*' --sort=-v:refname |
        { grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' || true; } | sed -n 1p
}

# Prints the git ref to build: a vX.Y.Z tag, or the default branch when nothing is released.
resolve_ref() {
    local wanted=${1:-}
    if [ -n "$wanted" ]; then
        [[ $wanted =~ ^v?[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "'$wanted' is not a version like 1.2.3"
        wanted=v${wanted#v}
        git -C "$SRC_DIR" rev-parse --quiet --verify "refs/tags/$wanted" >/dev/null ||
            die "release $wanted does not exist. Releases: $(git -C "$SRC_DIR" tag --list 'v*' | tr '\n' ' ')"
        printf '%s\n' "$wanted"
        return
    fi
    local newest
    newest=$(newest_release)
    if [ -n "$newest" ]; then
        printf '%s\n' "$newest"
    else
        printf '%s\n' origin/HEAD
    fi
}

cargo_version() {
    sed -n 's/^version = "\(.*\)"$/\1/p' "$SRC_DIR/desktop/Cargo.toml" | head -n 1
}

# A minimal app bundle so hivetime shows in Launchpad and Spotlight on macOS.
write_app_bundle() {
    local binary=$1
    put 755 "$binary" "$APP/Contents/MacOS/hivetime"
    put 644 "$SRC_DIR/desktop/assets/logo-256.png" "$APP/Contents/Resources/logo-256.png"
    cat >"$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>hivetime</string>
    <key>CFBundleDisplayName</key><string>hivetime</string>
    <key>CFBundleIdentifier</key><string>com.github.abduvaliy-engineer.hivetime</string>
    <key>CFBundleExecutable</key><string>hivetime</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$(cargo_version)</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>LSAppNapIsDisabled</key><true/>
</dict>
</plist>
EOF
    # Signs the bundle as one app, so macOS lists hivetime by its own name under Screen Recording.
    codesign --force --sign - --identifier com.github.abduvaliy-engineer.hivetime "$APP"
}

write_desktop_entry() {
    mkdir -p "$(dirname "$DESKTOP_FILE")"
    cat >"$DESKTOP_FILE" <<EOF
[Desktop Entry]
Type=Application
Name=hivetime
Comment=Track time on project tasks
Exec=$BIN
Icon=hivetime
Terminal=false
Categories=Office;ProjectManagement;
StartupWMClass=hivetime
EOF
    command -v update-desktop-database >/dev/null 2>&1 &&
        update-desktop-database --quiet "$(dirname "$DESKTOP_FILE")" || true
}

install_ref() {
    local ref=$1
    need cargo "Install Rust from https://rustup.rs and open a new terminal."
    git -C "$SRC_DIR" checkout --quiet --detach "$ref"
    if [[ $ref == v* ]] && [ "v$(cargo_version)" != "$ref" ]; then
        die "release $ref says version $(cargo_version) in desktop/Cargo.toml; refusing a mislabeled build"
    fi
    say "Building hivetime $(cargo_version) from $ref (the first build takes a few minutes)..."
    local target=${CARGO_TARGET_DIR:-$SRC_DIR/desktop/target}
    CARGO_TARGET_DIR=$target cargo build --quiet --release --locked --manifest-path "$SRC_DIR/desktop/Cargo.toml"
    # install replaces the file instead of writing into it, so a running copy keeps working.
    put 755 "$target/release/hivetime" "$BIN"
    if [ "$OS" = Darwin ]; then
        write_app_bundle "$target/release/hivetime"
    else
        put 644 "$SRC_DIR/desktop/assets/logo-256.png" "$ICON"
        write_desktop_entry
    fi
    printf '%s %s %s\n' "$ref" "$(git -C "$SRC_DIR" rev-parse --short HEAD)" "$(cargo_version)" >"$STAMP"
    say "Installed $(installed_version) to $BIN"
    app_running && say "hivetime is running: restart it to use the new version."
    case ":$PATH:" in
        *":$HOME/.local/bin:"*) ;;
        *) say "Note: ~/.local/bin is not on your PATH; start hivetime from the app launcher or add it." ;;
    esac
}

cmd_install() {
    [ $# -le 1 ] || die "install takes at most one version"
    sync_source
    install_ref "$(resolve_ref "${1:-}")"
}

cmd_update() {
    [ -x "$BIN" ] || die "hivetime is not installed. Run: $0 install"
    sync_source
    local ref commit current
    ref=$(resolve_ref "")
    commit=$(git -C "$SRC_DIR" rev-parse --short "$ref^{commit}")
    current=$(cut -d' ' -f1,2 "$STAMP" 2>/dev/null || true)
    if [ "$current" = "$ref $commit" ]; then
        say "already up to date: $(installed_version) ($ref)"
        return
    fi
    if [[ $ref == v* ]] && [[ ${current%% *} == v* ]]; then
        # Never downgrade: a release older than the installed one is skipped.
        local older
        older=$(printf '%s\n%s\n' "${current%% *}" "$ref" | sort -V | head -n 1)
        if [ "$older" = "$ref" ]; then
            say "already up to date: $(installed_version) (${current%% *})"
            return
        fi
    fi
    install_ref "$ref"
}

# Counts time entries the server has not received yet, if sqlite3 can tell.
unsynced_entries() {
    local db=$DATA_DIR/hivetime.db
    [ -s "$db" ] && command -v sqlite3 >/dev/null 2>&1 &&
        sqlite3 "$db" 'SELECT COUNT(*) FROM time_entries WHERE synced = 0' 2>/dev/null || echo 0
}

cmd_uninstall() {
    local purge=0 yes=0
    for arg in "$@"; do
        case $arg in
            --purge) purge=1 ;;
            --yes) yes=1 ;;
            *) die "uninstall does not know '$arg'" ;;
        esac
    done
    # A running app holds an open time entry; closing it stops the timer cleanly first.
    app_running && die "hivetime is running. Close it first so the running timer is stopped and saved."
    rm -f "$BIN" "$DESKTOP_FILE" "$ICON" "$STAMP"
    rm -rf "$SRC_DIR" "$APP"
    say "Removed the hivetime app."
    if [ "$purge" = 1 ]; then
        if [ "$yes" != 1 ]; then
            local waiting
            waiting=$(unsynced_entries)
            [ "$waiting" != 0 ] && say "Warning: $waiting time entries were never uploaded and will be lost."
            read -r -p "Delete your login and the time entries on this computer? [y/N] " answer
            [[ $answer =~ ^[Yy]$ ]] || {
                say "Kept $CONFIG_DIR and $DATA_DIR."
                return
            }
        fi
        rm -rf "$CONFIG_DIR" "$DATA_DIR"
        say "Deleted $CONFIG_DIR and $DATA_DIR."
    else
        say "Kept your login ($CONFIG_DIR) and time entries ($DATA_DIR). Use --purge to delete them."
    fi
}

cmd_status() {
    if [ -x "$BIN" ]; then
        say "installed: $(installed_version) at $BIN"
        if [ -f "$STAMP" ]; then
            local ref commit _
            read -r ref commit _ <"$STAMP"
            if [[ $ref == v* ]]; then
                say "release: $ref (commit $commit)"
            else
                say "release: none, built from the default branch (commit $commit)"
            fi
        fi
        app_running && say "running: yes" || say "running: no"
    else
        say "hivetime is not installed"
    fi
    if [ -d "$SRC_DIR/.git" ]; then
        local newest
        newest=$(newest_release)
        say "newest release here: ${newest:-none yet} (run update to fetch newer ones)"
    fi
    [ -f "$CONFIG_DIR/config.json" ] && say "login saved: $CONFIG_DIR/config.json"
    [ -f "$DATA_DIR/hivetime.db" ] && say "time entries: $DATA_DIR/hivetime.db"
    return 0
}

cmd_version() {
    if [ -x "$BIN" ]; then
        installed_version
    else
        say "hivetime is not installed"
    fi
}

main() {
    local command=${1:-}
    [ $# -gt 0 ] && shift
    case $command in
        install) cmd_install "$@" ;;
        update) cmd_update "$@" ;;
        uninstall) cmd_uninstall "$@" ;;
        status) cmd_status "$@" ;;
        version | --version) cmd_version "$@" ;;
        help | -h | --help) usage ;;
        *)
            usage >&2
            exit 1
            ;;
    esac
}

main "$@"
