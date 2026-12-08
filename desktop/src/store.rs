//! Local SQLite store: the cached projects and the time entries the timer records.

use std::path::{Path, PathBuf};

use crate::api::Project;

/// The time entry the timer is running on.
#[derive(Debug, Clone, PartialEq)]
pub struct Running {
    pub task_id: i64,
    /// Unix seconds.
    pub started_at: i64,
}

/// A time entry as the store keeps it.
#[cfg(test)]
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub client_id: String,
    pub task_id: i64,
    pub started_at: i64,
    pub stopped_at: Option<i64>,
}

pub struct Store;

/// Where the database lives, `~/.local/share/hivetime/hivetime.db` on Linux.
pub fn path() -> PathBuf {
    unimplemented!()
}

impl Store {
    /// Opens the database at `path`, creating the file, its directory and the tables when missing.
    pub fn open(_path: &Path) -> rusqlite::Result<Self> {
        unimplemented!()
    }

    /// Replaces the cached projects and tasks with what the server sent.
    pub fn save_projects(&self, _projects: &[Project]) -> rusqlite::Result<()> {
        unimplemented!()
    }

    /// The projects and tasks as the server last sent them.
    pub fn projects(&self) -> rusqlite::Result<Vec<Project>> {
        unimplemented!()
    }

    /// Starts a time entry on the task under a new client id, stopping a running one first.
    pub fn start(&self, _task_id: i64, _now: i64) -> rusqlite::Result<Running> {
        unimplemented!()
    }

    /// Stops the running time entry, if there is one.
    pub fn stop(&self, _now: i64) -> rusqlite::Result<()> {
        unimplemented!()
    }

    /// The time entry that was started and not stopped yet.
    pub fn running(&self) -> rusqlite::Result<Option<Running>> {
        unimplemented!()
    }

    /// Every time entry, oldest first.
    #[cfg(test)]
    pub fn entries(&self) -> rusqlite::Result<Vec<Entry>> {
        unimplemented!()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::api::Task;

    /// A database path in a fresh directory of its own.
    fn db_path(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("hivetime-store-{}-{name}", std::process::id()));
        // A leftover of an older run with the same process id would not be a new store.
        let _ = fs::remove_dir_all(&dir);
        dir.join("hivetime.db")
    }

    fn sample() -> Vec<Project> {
        vec![
            Project {
                id: 1,
                name: "Website".into(),
                archived: false,
                tasks: vec![
                    Task {
                        id: 11,
                        name: "Design".into(),
                        archived: false,
                    },
                    Task {
                        id: 12,
                        name: "Old banner".into(),
                        archived: true,
                    },
                ],
            },
            Project {
                id: 2,
                name: "Retired".into(),
                archived: true,
                tasks: vec![],
            },
        ]
    }

    #[test]
    fn path_is_the_hivetime_database() {
        assert!(path().ends_with("hivetime/hivetime.db"));
    }

    #[test]
    fn open_creates_the_data_dir_and_the_database_file() {
        let path = db_path("creates");
        Store::open(&path).unwrap();
        assert!(path.is_file());
    }

    #[test]
    fn a_new_store_has_no_projects() {
        let store = Store::open(&db_path("no-projects")).unwrap();
        assert_eq!(store.projects().unwrap(), vec![]);
    }

    #[test]
    fn a_new_store_has_no_time_entries() {
        let store = Store::open(&db_path("no-entries")).unwrap();
        assert_eq!(store.running().unwrap(), None);
        assert_eq!(store.entries().unwrap(), vec![]);
    }

    #[test]
    fn saved_projects_come_back_with_their_tasks() {
        let store = Store::open(&db_path("projects")).unwrap();
        store.save_projects(&sample()).unwrap();
        assert_eq!(store.projects().unwrap(), sample());
    }

    #[test]
    fn saved_projects_replace_the_older_ones() {
        let store = Store::open(&db_path("replace")).unwrap();
        store.save_projects(&sample()).unwrap();
        store.save_projects(&sample()[1..]).unwrap();
        assert_eq!(store.projects().unwrap(), sample()[1..]);
    }

    #[test]
    fn projects_survive_a_reopen() {
        let path = db_path("projects-reopen");
        Store::open(&path)
            .unwrap()
            .save_projects(&sample())
            .unwrap();
        assert_eq!(Store::open(&path).unwrap().projects().unwrap(), sample());
    }

    #[test]
    fn start_gives_a_running_entry_on_the_task() {
        let store = Store::open(&db_path("start")).unwrap();
        let running = store.start(11, 1000).unwrap();
        assert_eq!(
            running,
            Running {
                task_id: 11,
                started_at: 1000
            }
        );
        assert_eq!(store.running().unwrap(), Some(running));
    }

    #[test]
    fn start_saves_an_entry_that_is_not_stopped() {
        let store = Store::open(&db_path("start-saves")).unwrap();
        store.start(11, 1000).unwrap();
        let entries = store.entries().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(
            (
                entries[0].task_id,
                entries[0].started_at,
                entries[0].stopped_at
            ),
            (11, 1000, None)
        );
    }

    #[test]
    fn start_makes_up_a_uuid_as_client_id() {
        let store = Store::open(&db_path("uuid")).unwrap();
        store.start(11, 1000).unwrap();
        let id = store.entries().unwrap().remove(0).client_id;
        let groups: Vec<usize> = id.split('-').map(str::len).collect();
        assert_eq!(groups, [8, 4, 4, 4, 12], "{id}");
        assert!(
            id.chars()
                .all(|c| c == '-' || c.is_ascii_digit() || ('a'..='f').contains(&c)),
            "{id}"
        );
        // A random (version 4) UUID.
        assert_eq!(id.as_bytes()[14], b'4', "{id}");
    }

    #[test]
    fn every_entry_gets_its_own_client_id() {
        let store = Store::open(&db_path("own-id")).unwrap();
        store.start(11, 1000).unwrap();
        store.stop(1060).unwrap();
        store.start(11, 2000).unwrap();
        let entries = store.entries().unwrap();
        assert_ne!(entries[0].client_id, entries[1].client_id);
    }

    #[test]
    fn stop_ends_the_running_entry() {
        let store = Store::open(&db_path("stop")).unwrap();
        store.start(11, 1000).unwrap();
        store.stop(1060).unwrap();
        assert_eq!(store.running().unwrap(), None);
        assert_eq!(store.entries().unwrap()[0].stopped_at, Some(1060));
    }

    #[test]
    fn stop_keeps_the_client_id_of_the_entry() {
        let store = Store::open(&db_path("stop-id")).unwrap();
        store.start(11, 1000).unwrap();
        let id = store.entries().unwrap().remove(0).client_id;
        store.stop(1060).unwrap();
        assert_eq!(store.entries().unwrap()[0].client_id, id);
    }

    #[test]
    fn an_entry_always_stops_after_it_starts() {
        // The server refuses an entry whose stop is not after its start.
        let store = Store::open(&db_path("same-second")).unwrap();
        store.start(11, 1000).unwrap();
        store.stop(1000).unwrap();
        store.start(11, 2000).unwrap();
        // The system clock was set back while the timer ran.
        store.stop(1500).unwrap();
        let stops: Vec<_> = store
            .entries()
            .unwrap()
            .iter()
            .map(|entry| entry.stopped_at)
            .collect();
        assert_eq!(stops, [Some(1001), Some(2001)]);
    }

    #[test]
    fn stop_with_nothing_running_changes_nothing() {
        let store = Store::open(&db_path("stop-idle")).unwrap();
        store.start(11, 1000).unwrap();
        store.stop(1060).unwrap();
        store.stop(1090).unwrap();
        assert_eq!(store.entries().unwrap()[0].stopped_at, Some(1060));
    }

    #[test]
    fn start_stops_the_entry_that_was_running() {
        let store = Store::open(&db_path("switch")).unwrap();
        store.start(11, 1000).unwrap();
        store.start(12, 1060).unwrap();
        let entries = store.entries().unwrap();
        assert_eq!(entries[0].stopped_at, Some(1060));
        assert_eq!(
            store.running().unwrap(),
            Some(Running {
                task_id: 12,
                started_at: 1060
            })
        );
    }

    #[test]
    fn entries_are_listed_oldest_first() {
        let store = Store::open(&db_path("order")).unwrap();
        store.start(11, 1000).unwrap();
        store.stop(1060).unwrap();
        store.start(12, 2000).unwrap();
        store.stop(2060).unwrap();
        let tasks: Vec<_> = store
            .entries()
            .unwrap()
            .iter()
            .map(|entry| entry.task_id)
            .collect();
        assert_eq!(tasks, [11, 12]);
    }

    #[test]
    fn stopped_entries_survive_a_reopen() {
        let path = db_path("entries-reopen");
        let store = Store::open(&path).unwrap();
        store.start(11, 1000).unwrap();
        store.stop(1060).unwrap();
        let before = store.entries().unwrap();
        drop(store);
        assert_eq!(Store::open(&path).unwrap().entries().unwrap(), before);
        assert_eq!(before[0].stopped_at, Some(1060));
    }

    #[test]
    fn a_running_entry_survives_a_reopen() {
        let path = db_path("running-reopen");
        Store::open(&path).unwrap().start(11, 1000).unwrap();
        assert_eq!(
            Store::open(&path).unwrap().running().unwrap(),
            Some(Running {
                task_id: 11,
                started_at: 1000
            })
        );
    }
}
