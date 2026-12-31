//! Update notice: tells the user when a newer hivetime release is out (Q172).
//!
//! Releases are `vX.Y.Z` git tags (docs/RELEASING.md), read with `git ls-remote --tags`,
//! which GitHub serves without the API's rate limit.

use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

/// The repo the installers build from.
const REPO_URL: &str = "https://github.com/abduvaliy-engineer/hivetime.git";

/// Where the Windows setup program and the Mac disk image of each release are.
pub const RELEASES_URL: &str = "https://github.com/abduvaliy-engineer/hivetime/releases/latest";

/// How often a running app looks again.
const CHECK_EVERY: Duration = Duration::from_secs(6 * 3_600);

/// A release tag (`v1.2.3` or `1.2.3`) as numbers; None for anything else, pre-releases included.
pub fn parse(name: &str) -> Option<(u64, u64, u64)> {
    let parts: Vec<&str> = name.strip_prefix('v').unwrap_or(name).split('.').collect();
    let [major, minor, patch] = parts.as_slice() else {
        return None;
    };
    Some((number(major)?, number(minor)?, number(patch)?))
}

/// Digits only, so "+1" or "1-rc1" are not numbers.
fn number(part: &str) -> Option<u64> {
    if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    part.parse().ok()
}

/// The newest release in `tags` when it is newer than `current`, as "X.Y.Z".
pub fn newer(current: &str, tags: &[String]) -> Option<String> {
    let running = parse(current)?;
    let newest = tags.iter().filter_map(|tag| parse(tag.as_str())).max()?;
    (newest > running).then(|| format!("{}.{}.{}", newest.0, newest.1, newest.2))
}

/// Tag names in a `git-upload-pack` ref advertisement, each once, in the order given.
pub fn tags_in(advertisement: &str) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for word in advertisement.split(|c: char| c.is_whitespace() || c == '\0') {
        if let Some(tag) = word.strip_prefix("refs/tags/") {
            // An annotated tag is listed twice, the second time peeled to its commit.
            let tag = tag.trim_end_matches("^{}");
            if !tags.iter().any(|known| known == tag) {
                tags.push(tag.to_string());
            }
        }
    }
    tags
}

/// Whether the program at `exe` came from the Windows setup program, which leaves its uninstaller beside it,
/// or from the Mac disk image, whose bundle carries a marker.
pub fn from_setup(exe: &Path) -> bool {
    let marker = exe
        .parent()
        .and_then(Path::parent)
        .map(|contents| contents.join("Resources").join("from-dmg"));
    exe.with_file_name("unins000.exe").exists() || marker.is_some_and(|marker| marker.exists())
}

/// Whether this running app came from the Windows setup program (Q181) or the Mac disk image (Q182).
pub fn is_setup() -> bool {
    std::env::current_exe().is_ok_and(|exe| from_setup(&exe))
}

/// How the user updates: the next setup program, or a command in the folder they cloned hivetime into.
pub fn command(setup: bool) -> String {
    if setup {
        format!("the new version from {RELEASES_URL}")
    } else if cfg!(windows) {
        r".\hivetime.ps1 update".into()
    } else {
        "./hivetime.sh update".into()
    }
}

/// Opens the page with the new version in the browser.
#[cfg(any(windows, target_os = "macos"))]
pub fn open_releases() {
    let opener = if cfg!(windows) { "explorer" } else { "open" };
    let _ = Command::new(opener).arg(RELEASES_URL).spawn();
}

/// The text of the notice for `version`.
pub fn notice(version: &str, setup: bool) -> String {
    format!("hivetime {version} is out. Update with: {}", command(setup))
}

/// The tags of the git repo at `repo` (a URL or a path), read with `git ls-remote --tags`.
///
/// git brings its own https, so the app needs no TLS. The scripts need git, but the Windows setup program and the
/// Mac disk image do not, so an app from those uses the system's curl (Q181, Q182).
///
/// # Errors
///
/// The reason as text when git is missing, the repo cannot be reached or git fails.
pub fn fetch_tags(repo: &str) -> Result<Vec<String>, String> {
    // On a Mac without developer tools, even starting git opens a dialog about installing them.
    #[cfg(any(windows, target_os = "macos"))]
    if is_setup() {
        return fetch_tags_with_curl(repo);
    }
    let mut git = Command::new("git");
    // A stalled connection gives up after 30 s instead of ending the checks for good.
    git.args([
        "-c",
        "http.lowSpeedLimit=1000",
        "-c",
        "http.lowSpeedTime=30",
    ])
    .args(["ls-remote", "--tags", "--", repo])
    // The repo is public: never stop to ask for a login.
    .env("GIT_TERMINAL_PROMPT", "0")
    .env("GCM_INTERACTIVE", "never")
    .stdin(Stdio::null());
    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW: the app has no console, so git would flash one of its own.
        std::os::windows::process::CommandExt::creation_flags(&mut git, 0x0800_0000);
    }
    let output = git
        .output()
        .map_err(|e| format!("could not run git: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(tags_in(&String::from_utf8_lossy(&output.stdout)))
}

/// The tags of the repo at the http(s) address `repo`, read with the curl that comes with Windows 10 and macOS.
#[cfg(any(windows, target_os = "macos"))]
fn fetch_tags_with_curl(repo: &str) -> Result<Vec<String>, String> {
    let program = if cfg!(windows) {
        let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        format!(r"{system}\System32\curl.exe")
    } else {
        "/usr/bin/curl".into()
    };
    let mut curl = Command::new(program);
    curl.args(["--fail", "--silent", "--show-error", "--max-time", "30"])
        .arg(format!("{repo}/info/refs?service=git-upload-pack"))
        .stdin(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut curl, 0x0800_0000);
    let output = curl
        .output()
        .map_err(|e| format!("could not run curl: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(tags_in(&String::from_utf8_lossy(&output.stdout)))
}

/// Checks now and every CHECK_EVERY on a thread of its own; sends each newer version once.
///
/// Each new version also shows a desktop notification, and `wake` repaints the window.
pub fn watch(wake: impl Fn() + Send + 'static) -> Receiver<String> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut told: Option<String> = None;
        loop {
            // A failed check stays silent: being offline is normal for this app.
            if let Ok(tags) = fetch_tags(REPO_URL)
                && let Some(version) = newer(env!("CARGO_PKG_VERSION"), &tags)
                && told.as_ref() != Some(&version)
            {
                crate::notify::show(&notice(&version, is_setup()));
                // The window is gone, so nobody listens any more.
                if sender.send(version.clone()).is_err() {
                    return;
                }
                wake();
                told = Some(version);
            }
            thread::sleep(CHECK_EVERY);
        }
    });
    receiver
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The start of a `git-upload-pack` ref advertisement as GitHub sends it.
    const REFS: &str = "001e# service=git-upload-pack\n0000\
        0155a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2 HEAD\0multi_ack thin-pack side-band\n\
        003fa1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2 refs/heads/dev\n\
        0041a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2 refs/tags/v0.1.0\n\
        0044a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2 refs/tags/v0.1.0^{}\n\
        0041a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2 refs/tags/v0.2.0\n\
        0045a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2 refs/tags/v0.3.0-rc1\n\
        0000";

    fn tags(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn a_release_tag_reads_as_a_version() {
        assert_eq!(parse("v0.2.0"), Some((0, 2, 0)));
        assert_eq!(parse("1.10.3"), Some((1, 10, 3)));
    }

    #[test]
    fn anything_but_a_plain_release_is_no_version() {
        for name in ["v0.2", "v0.3.0-rc1", "latest", "v1.2.3.4", "vx.1.2", ""] {
            assert_eq!(parse(name), None, "{name}");
        }
    }

    #[test]
    fn the_newest_release_above_the_running_one_is_offered() {
        let all = tags(&["v0.1.0", "v0.2.0", "v0.10.0", "junk"]);
        assert_eq!(newer("0.1.0", &all), Some("0.10.0".into()));
    }

    #[test]
    fn nothing_is_offered_when_the_app_is_newest_or_ahead() {
        let all = tags(&["v0.1.0", "v0.2.0"]);
        assert_eq!(newer("0.2.0", &all), None);
        assert_eq!(newer("0.3.0", &all), None);
        assert_eq!(newer("0.2.0", &[]), None);
    }

    #[test]
    fn tags_come_out_of_the_ref_advertisement_once_each() {
        assert_eq!(tags_in(REFS), tags(&["v0.1.0", "v0.2.0", "v0.3.0-rc1"]));
    }

    #[test]
    fn the_update_command_matches_the_installer_of_this_system() {
        if cfg!(windows) {
            assert_eq!(command(false), r".\hivetime.ps1 update");
        } else {
            assert_eq!(command(false), "./hivetime.sh update");
        }
    }

    #[test]
    fn an_app_from_the_setup_program_updates_with_the_next_one() {
        assert!(command(true).contains(RELEASES_URL), "{}", command(true));
        assert!(!command(true).contains("hivetime.ps1"));
    }

    #[test]
    fn the_uninstaller_beside_the_app_tells_it_came_from_the_setup_program() {
        let dir = std::env::temp_dir().join(format!("hivetime-setup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let app = dir.join("hivetime.exe");
        assert!(!from_setup(&app));
        std::fs::write(dir.join("unins000.exe"), "").unwrap();
        assert!(from_setup(&app));
    }

    #[test]
    fn the_marker_in_the_bundle_tells_it_came_from_the_mac_image() {
        let dir = std::env::temp_dir().join(format!("hivetime-dmg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let contents = dir.join("hivetime.app").join("Contents");
        std::fs::create_dir_all(contents.join("MacOS")).unwrap();
        std::fs::create_dir_all(contents.join("Resources")).unwrap();
        let app = contents.join("MacOS").join("hivetime");
        assert!(!from_setup(&app));
        std::fs::write(contents.join("Resources").join("from-dmg"), "").unwrap();
        assert!(from_setup(&app));
    }

    /// Serves one HTTP answer on this computer and gives the address of the repo it plays.
    #[cfg(any(windows, target_os = "macos"))]
    fn serve_once(answer: String) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            let _ = stream.read(&mut request);
            let _ = stream.write_all(answer.as_bytes());
        });
        format!("http://{address}/hivetime.git")
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn without_git_the_tags_come_through_the_curl_of_the_system() {
        let size = REFS.len();
        let repo = serve_once(format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n{REFS}"
        ));
        let found = fetch_tags_with_curl(&repo).unwrap();
        assert_eq!(found, tags(&["v0.1.0", "v0.2.0", "v0.3.0-rc1"]));
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn an_error_page_through_curl_is_an_error() {
        let repo = serve_once(
            "HTTP/1.1 500 Oops\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
        );
        assert!(fetch_tags_with_curl(&repo).is_err());
    }

    #[test]
    fn the_notice_names_the_version_and_the_command() {
        for setup in [false, true] {
            let text = notice("0.2.0", setup);
            assert!(text.contains("hivetime 0.2.0"), "{text}");
            assert!(text.contains(&command(setup)), "{text}");
        }
    }

    /// A local git repo with one commit and these tags; the last one is annotated.
    fn repo_with_tags(name: &str, names: &[&str]) -> String {
        let dir =
            std::env::temp_dir().join(format!("hivetime-update-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str]| {
            let status = Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
                .args(args)
                .current_dir(&dir)
                .status()
                .unwrap();
            assert!(status.success(), "git {args:?}");
        };
        git(&["init", "-q"]);
        git(&["commit", "-q", "--allow-empty", "-m", "first"]);
        for (index, &tag) in names.iter().enumerate() {
            if index + 1 == names.len() {
                git(&["tag", "-a", tag, "-m", tag]);
            } else {
                git(&["tag", tag]);
            }
        }
        dir.to_string_lossy().into_owned()
    }

    #[test]
    fn fetch_reads_the_tags_of_a_repo_with_git() {
        let repo = repo_with_tags("tags", &["v0.1.0", "v0.2.0"]);
        assert_eq!(fetch_tags(&repo).unwrap(), tags(&["v0.1.0", "v0.2.0"]));
    }

    #[test]
    fn a_missing_repo_is_an_error_not_a_panic() {
        let missing = std::env::temp_dir().join(format!("hivetime-no-repo-{}", std::process::id()));
        assert!(fetch_tags(&missing.to_string_lossy()).is_err());
    }
}
