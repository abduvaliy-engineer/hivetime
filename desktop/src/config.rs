//! Server URL and login token, kept in the user config dir.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// What the app remembers between runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub server_url: String,
    pub token: Option<String>,
    /// Email of the logged-in account, so time entries are uploaded only under it.
    pub account: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        // The tailnet address the server is deployed on.
        Self {
            server_url: "http://100.100.2.30:8300".into(),
            token: None,
            account: None,
        }
    }
}

impl Config {
    /// Reads the config, falling back to defaults when the file is missing or unreadable.
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Writes the config so only the current user can read the token.
    ///
    /// The text goes to a temporary file created 0600 that then replaces the old one,
    /// so a crash mid-write never leaves a half file that would lose the token.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let temp = path.with_extension("json.tmp");
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&temp)?;
        // A leftover temp file from a crash may still carry wider bits.
        #[cfg(unix)]
        file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
        file.write_all(serde_json::to_string_pretty(self)?.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temp, path)
    }
}

/// Where the config lives, `~/.config/hivetime/config.json` on Linux.
pub fn path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_default()
        .join("hivetime")
        .join("config.json")
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("hivetime-config-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample() -> Config {
        Config {
            server_url: "http://localhost:8300".into(),
            token: Some("tok-123".into()),
            account: Some("ada@example.com".into()),
        }
    }

    #[test]
    fn default_points_at_the_tailnet_server_with_no_token() {
        let config = Config::default();
        assert_eq!(config.server_url, "http://100.100.2.30:8300");
        assert_eq!(config.token, None);
    }

    #[test]
    fn load_of_a_missing_file_gives_the_default() {
        let path = temp_dir("missing").join("config.json");
        assert_eq!(Config::load(&path), Config::default());
    }

    #[test]
    fn load_of_a_corrupt_file_gives_the_default() {
        let path = temp_dir("corrupt").join("config.json");
        fs::write(&path, "{not json").unwrap();
        assert_eq!(Config::load(&path), Config::default());
    }

    #[test]
    fn save_then_load_round_trips() {
        let path = temp_dir("round-trip").join("config.json");
        sample().save(&path).unwrap();
        assert_eq!(Config::load(&path), sample());
    }

    #[test]
    fn save_creates_the_config_dir() {
        let path = temp_dir("new-dir").join("hivetime").join("config.json");
        sample().save(&path).unwrap();
        assert!(path.is_file());
    }

    #[cfg(unix)]
    #[test]
    fn saved_file_is_readable_by_its_owner_only() {
        use std::os::unix::fs::PermissionsExt;

        let path = temp_dir("mode").join("config.json");
        // An older, wider file must be narrowed too.
        fs::write(&path, "{}").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        sample().save(&path).unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn path_is_the_hivetime_config_file() {
        assert!(path().ends_with("hivetime/config.json"));
    }

    #[cfg(unix)]
    #[test]
    fn a_new_file_is_created_readable_by_its_owner_only() {
        use std::os::unix::fs::PermissionsExt;

        let path = temp_dir("mode-new").join("config.json");
        let _ = fs::remove_file(&path);
        sample().save(&path).unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn save_leaves_no_temporary_file_behind() {
        let dir = temp_dir("atomic");
        sample().save(&dir.join("config.json")).unwrap();
        let names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["config.json"]);
    }
}
