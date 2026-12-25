//! Update notice: tells the user when a newer hivetime release is out (Q172).
//!
//! Releases are `vX.Y.Z` git tags (docs/RELEASING.md), read with `git ls-remote --tags`,
//! which GitHub serves without the API's rate limit.

use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

/// The repo the installers build from.
const REPO_URL: &str = "https://github.com/abduvaliy-engineer/hivetime.git";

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

/// What the user types to update, in the folder they cloned hivetime into.
pub fn command() -> &'static str {
    if cfg!(windows) {
        r".\hivetime.ps1 update"
    } else {
        "./hivetime.sh update"
    }
}

/// The text of the notice for `version`.
pub fn notice(version: &str) -> String {
    format!("hivetime {version} is out. Update with: {}", command())
}

/// The tags of the git repo at `repo` (a URL or a path), read with `git ls-remote --tags`.
///
/// git is already there: both installers need it. It brings its own https, so the app needs no TLS.
///
/// # Errors
///
/// The reason as text when git is missing, the repo cannot be reached or git fails.
pub fn fetch_tags(repo: &str) -> Result<Vec<String>, String> {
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
                crate::notify::show(&notice(&version));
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
            assert_eq!(command(), r".\hivetime.ps1 update");
        } else {
            assert_eq!(command(), "./hivetime.sh update");
        }
    }

    #[test]
    fn the_notice_names_the_version_and_the_command() {
        let text = notice("0.2.0");
        assert!(text.contains("hivetime 0.2.0"), "{text}");
        assert!(text.contains(command()), "{text}");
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
