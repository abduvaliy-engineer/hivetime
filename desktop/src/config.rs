//! Server URL and login token, kept in the user config dir.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// What the app remembers between runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub server_url: String,
    pub token: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        todo!()
    }
}

impl Config {
    /// Reads the config, falling back to defaults when the file is missing or unreadable.
    pub fn load(path: &Path) -> Self {
        let _ = path;
        todo!()
    }

    /// Writes the config so only the current user can read the token.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let _ = path;
        todo!()
    }
}

/// Where the config lives, `~/.config/hivetime/config.json` on Linux.
pub fn path() -> PathBuf {
    todo!()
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
}
