//! Server URL and login token, kept in the user config dir.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ureq::http::Uri;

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
        Self::saved(path).unwrap_or_default()
    }

    /// The config in the file, None when it is missing or unreadable.
    pub fn saved(path: &Path) -> Option<Self> {
        let text = fs::read_to_string(path).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// The server address in the one form entries and projects are kept under (Q183).
    pub fn server(&self) -> String {
        // A hand-written address the app cannot use still needs a stable name.
        server_address(&self.server_url)
            .unwrap_or_else(|_| self.server_url.trim().trim_end_matches('/').into())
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

/// The typed server address in one form per server, or why it cannot be used (Q177).
///
/// Spaces around it, slashes at its end, capitals in the host and the default port are dropped.
pub fn server_address(typed: &str) -> Result<String, String> {
    const EXAMPLE: &str = "http://192.168.1.10:8300";
    let address = typed.trim().trim_end_matches('/');
    let uri = address.parse::<Uri>().unwrap_or_default();
    match (uri.scheme_str(), uri.authority()) {
        // ureq is built without TLS, see Cargo.toml.
        (Some("https"), _) => Err(format!(
            "This app cannot use https yet. Enter an http:// address, like {EXAMPLE}"
        )),
        // API paths are added to the end, so a query or fragment would swallow them.
        (Some("http"), Some(authority))
            if !address.contains(['?', '#']) && !authority.host().is_empty() =>
        {
            let authority = authority.as_str();
            // A user name and password before the host keep their capitals.
            let (login, host) = authority.split_at(authority.rfind('@').map_or(0, |at| at + 1));
            let host = host.to_lowercase();
            let host = host.strip_suffix(":80").unwrap_or(&host);
            let path = uri.path().trim_end_matches('/');
            Ok(format!("http://{login}{host}{path}"))
        }
        _ => Err(format!("The server address must look like {EXAMPLE}")),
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
    fn a_server_address_loses_spaces_and_trailing_slashes() {
        for typed in [
            "http://192.168.1.10:8300",
            "  http://192.168.1.10:8300 ",
            "http://192.168.1.10:8300/",
            " http://192.168.1.10:8300// ",
        ] {
            assert_eq!(
                server_address(typed).as_deref(),
                Ok("http://192.168.1.10:8300"),
                "{typed:?}"
            );
        }
    }

    #[test]
    fn one_server_typed_in_two_ways_is_one_address() {
        for typed in ["HTTP://Office.LAN/hive", "http://office.lan:80/hive/"] {
            assert_eq!(
                server_address(typed).as_deref(),
                Ok("http://office.lan/hive"),
                "{typed:?}"
            );
        }
    }

    #[test]
    fn the_server_of_a_hand_written_config_is_normalized_too() {
        let mut config = sample();
        config.server_url = " http://localhost:8300/ ".into();
        assert_eq!(config.server(), "http://localhost:8300");
        // Never usable, but its entries still need one name.
        config.server_url = "https://time.example.com/".into();
        assert_eq!(config.server(), "https://time.example.com");
    }

    #[test]
    fn a_missing_or_corrupt_file_is_not_a_saved_config() {
        let path = temp_dir("not-saved").join("config.json");
        let _ = fs::remove_file(&path);
        assert_eq!(Config::saved(&path), None);
        fs::write(&path, "{not json").unwrap();
        assert_eq!(Config::saved(&path), None);
        sample().save(&path).unwrap();
        assert_eq!(Config::saved(&path), Some(sample()));
    }

    #[test]
    fn a_server_address_may_have_a_host_name_and_a_path() {
        for typed in ["http://localhost", "http://office.lan/hivetime"] {
            assert_eq!(server_address(typed).as_deref(), Ok(typed));
        }
    }

    #[test]
    fn an_https_address_is_refused_because_the_app_has_no_tls() {
        let error = server_address("https://time.example.com").unwrap_err();
        assert!(error.contains("https"), "{error}");
        assert!(error.contains("http://"), "{error}");
    }

    #[test]
    fn anything_but_an_http_address_is_refused() {
        for typed in [
            "",
            "   ",
            "192.168.1.10:8300",
            "localhost",
            "ftp://192.168.1.10",
            "http://",
            "http:///",
            "http://:8300",
            "http://my server",
            "http://192.168.1.10:8300/?a=1",
            "http://192.168.1.10:8300/#top",
        ] {
            let error = server_address(typed).expect_err(typed);
            assert!(error.contains("http://"), "{typed:?}: {error}");
        }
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
