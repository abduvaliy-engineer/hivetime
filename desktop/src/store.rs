//! Local SQLite store: the cached projects and the time entries the timer records.

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension};
use uuid::Uuid;

use crate::activity::BLOCK;
use crate::api::{ActivityBlock, Project, Screenshot, TimeEntry};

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

pub struct Store {
    conn: Connection,
    /// Email of the logged-in account: new entries are stamped with it and only its entries are uploaded.
    account: Option<String>,
    /// Address of the server in use: task ids mean nothing on another one, so entries and projects keep theirs (Q183).
    server: Option<String>,
    /// Whether an idle source measures input, so new entries carry activity data.
    tracks_activity: bool,
    /// Where screenshots wait for upload, beside the database.
    shots_dir: PathBuf,
}

/// Where the database lives, `~/.local/share/hivetime/hivetime.db` on Linux.
pub fn path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_default()
        .join("hivetime")
        .join("hivetime.db")
}

impl Store {
    /// Opens the database at `path`, creating the file, its directory and the tables when missing.
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(dir) = path.parent() {
            // A directory that cannot be made shows up as the open error on the next line.
            let _ = fs::create_dir_all(dir);
        }
        let conn = Connection::open(path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // Same as the config: the times and task names are the user's own.
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
        }
        // shortcut: the projects are kept as the server's JSON in one row, use tables once a query has to join them.
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS projects_cache (
                 id INTEGER PRIMARY KEY CHECK (id = 1),
                 json TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS time_entries (
                 client_id TEXT PRIMARY KEY,
                 task_id INTEGER NOT NULL,
                 started_at INTEGER NOT NULL,
                 stopped_at INTEGER
             );",
        )?;
        // A database made before sync has no record of what the server has.
        if conn.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))? == 0 {
            conn.execute_batch(
                "BEGIN;
                 ALTER TABLE time_entries ADD COLUMN synced INTEGER NOT NULL DEFAULT 0;
                 PRAGMA user_version = 1;
                 COMMIT;",
            )?;
        }
        // Entries made before accounts were recorded keep a NULL account and go to whoever logs in next.
        if conn.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))? == 1 {
            conn.execute_batch(
                "BEGIN;
                 ALTER TABLE time_entries ADD COLUMN account TEXT;
                 PRAGMA user_version = 2;
                 COMMIT;",
            )?;
        }
        if conn.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))? == 2 {
            conn.execute_batch(
                "BEGIN;
                 ALTER TABLE time_entries ADD COLUMN activity_known INTEGER NOT NULL DEFAULT 0;
                 CREATE TABLE activity_blocks (
                     client_id TEXT NOT NULL,
                     block_start INTEGER NOT NULL,
                     active_seconds INTEGER NOT NULL,
                     PRIMARY KEY (client_id, block_start)
                 );
                 PRAGMA user_version = 3;
                 COMMIT;",
            )?;
        }
        if conn.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))? == 3 {
            conn.execute_batch(
                "BEGIN;
                 CREATE TABLE screenshots (
                     client_id TEXT PRIMARY KEY,
                     entry_client_id TEXT NOT NULL,
                     taken_at INTEGER NOT NULL
                 );
                 PRAGMA user_version = 4;
                 COMMIT;",
            )?;
        }
        // An entry already running then has no heartbeat, so its next start has nothing to ask about.
        if conn.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))? == 4 {
            conn.execute_batch(
                "BEGIN;
                 ALTER TABLE time_entries ADD COLUMN heartbeat_at INTEGER;
                 PRAGMA user_version = 5;
                 COMMIT;",
            )?;
        }
        // Rows from before stay without a server until `adopt` names it.
        if conn.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))? == 5 {
            conn.execute_batch(
                "BEGIN;
                 ALTER TABLE time_entries ADD COLUMN server TEXT;
                 ALTER TABLE projects_cache ADD COLUMN server TEXT;
                 PRAGMA user_version = 6;
                 COMMIT;",
            )?;
        }
        Ok(Self {
            conn,
            account: None,
            server: None,
            tracks_activity: false,
            shots_dir: path.with_file_name("screenshots"),
        })
    }

    /// Records that the app was alive at `now` on the running entry; nothing when none runs (Q178).
    pub fn beat(&self, now: i64) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE time_entries SET heartbeat_at = max(coalesce(heartbeat_at, 0), ?1)
             WHERE stopped_at IS NULL",
            [now],
        )?;
        Ok(())
    }

    /// When the app was last known to be alive on the running entry; None when nothing was saved.
    pub fn last_beat(&self) -> rusqlite::Result<Option<i64>> {
        self.conn
            .query_row(
                "SELECT heartbeat_at FROM time_entries WHERE stopped_at IS NULL",
                [],
                |row| row.get(0),
            )
            .optional()
            .map(Option::flatten)
    }

    /// Marks new entries as measured by an idle source, or not.
    pub fn set_tracks_activity(&mut self, tracks: bool) {
        self.tracks_activity = tracks;
    }

    /// Adds seconds with input to a 10-minute block of the running entry; nothing when none runs.
    pub fn add_active(&self, block_start: i64, seconds: i64) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO activity_blocks (client_id, block_start, active_seconds)
             SELECT client_id, ?1, ?2 FROM time_entries WHERE stopped_at IS NULL
             ON CONFLICT (client_id, block_start) DO UPDATE
             SET active_seconds = active_seconds + excluded.active_seconds",
            (block_start, seconds),
        )?;
        Ok(())
    }

    /// The activity blocks that overlap a stopped entry, oldest first.
    fn activity(&self, client_id: &str) -> rusqlite::Result<Vec<ActivityBlock>> {
        // The server refuses the whole entry for one block outside it, so it would never sync.
        self.conn
            .prepare(
                "SELECT strftime('%Y-%m-%dT%H:%M:%SZ', b.block_start, 'unixepoch'), b.active_seconds
                 FROM activity_blocks b JOIN time_entries e ON e.client_id = b.client_id
                 WHERE b.client_id = ?1
                   AND b.block_start < e.stopped_at AND b.block_start + ?2 > e.started_at
                 ORDER BY b.block_start",
            )?
            .query_map((client_id, BLOCK), |row| {
                Ok(ActivityBlock {
                    block_start: row.get(0)?,
                    active_seconds: row.get(1)?,
                })
            })?
            .collect()
    }

    /// Sets the account new entries belong to and whose entries are uploaded.
    pub fn set_account(&mut self, account: Option<&str>) {
        self.account = account.map(Into::into);
    }

    /// Sets the server new entries belong to and whose entries are uploaded, as `Config::server` writes it.
    pub fn set_server(&mut self, server: Option<&str>) {
        self.server = server.map(Into::into);
    }

    /// Gives the rows from before servers were recorded to the current one (Q183).
    pub fn adopt(&self) -> rusqlite::Result<()> {
        for table in ["time_entries", "projects_cache"] {
            self.conn.execute(
                &format!("UPDATE {table} SET server = ?1 WHERE server IS NULL"),
                [&self.server],
            )?;
        }
        Ok(())
    }

    /// Whether the running entry belongs to a server other than the current one.
    pub fn runs_elsewhere(&self) -> rusqlite::Result<bool> {
        self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM time_entries WHERE stopped_at IS NULL AND server <> ?1)",
            [&self.server],
            |row| row.get(0),
        )
    }

    /// Other servers with the number of stopped entries they do not have yet, or not all screenshots of.
    pub fn waiting_elsewhere(&self) -> rusqlite::Result<Vec<(String, i64)>> {
        // Of every account, because nobody else would say that this time is still here.
        self.conn
            .prepare(
                "SELECT server, COUNT(*) FROM time_entries e
                 WHERE stopped_at IS NOT NULL AND server <> ?1
                   AND (synced = 0
                        OR EXISTS (SELECT 1 FROM screenshots s WHERE s.entry_client_id = e.client_id))
                 GROUP BY server ORDER BY server",
            )?
            .query_map([&self.server], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect()
    }

    /// Forgets the cached projects, which belong to the account that logged out.
    pub fn clear_projects(&self) -> rusqlite::Result<()> {
        self.conn.execute("DELETE FROM projects_cache", [])?;
        Ok(())
    }

    /// The Unix second the local day of `now` began, as the system clock's timezone says.
    pub fn local_midnight(&self, now: i64) -> rusqlite::Result<i64> {
        self.conn.query_row(
            "SELECT CAST(strftime('%s', ?1, 'unixepoch', 'localtime', 'start of day', 'utc') AS INTEGER)",
            [now],
            |row| row.get(0),
        )
    }

    /// Seconds tracked today per task by the current account, the running entry counted up to `now`.
    pub fn today_by_task(&self, now: i64) -> rusqlite::Result<std::collections::HashMap<i64, i64>> {
        self.seconds_by_task(self.local_midnight(now)?, now)
    }

    /// Seconds per task tracked between `since` and `now` by the current account on this computer.
    pub fn seconds_by_task(
        &self,
        since: i64,
        now: i64,
    ) -> rusqlite::Result<std::collections::HashMap<i64, i64>> {
        let midnight = since;
        self.conn
            .prepare(
                "SELECT task_id, SUM(MIN(COALESCE(stopped_at, ?2), ?2) - MAX(started_at, ?1))
                 FROM time_entries
                 WHERE COALESCE(stopped_at, ?2) > ?1 AND (account IS NULL OR account = ?3)
                   AND (server IS NULL OR server = ?4)
                 GROUP BY task_id",
            )?
            .query_map((midnight, now, &self.account, &self.server), |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?
            .collect()
    }

    /// Replaces the cached projects and tasks with what the server sent.
    pub fn save_projects(&self, projects: &[Project]) -> rusqlite::Result<()> {
        let json = serde_json::to_string(projects)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
        self.conn.execute(
            "INSERT OR REPLACE INTO projects_cache (id, json, server) VALUES (1, ?1, ?2)",
            (json, &self.server),
        )?;
        Ok(())
    }

    /// The projects and tasks as the current server last sent them.
    pub fn projects(&self) -> rusqlite::Result<Vec<Project>> {
        let json: Option<String> = self
            .conn
            .query_row(
                "SELECT json FROM projects_cache WHERE server IS NULL OR server = ?1",
                [&self.server],
                |row| row.get(0),
            )
            .optional()?;
        // A cache written by another version of the app counts as empty until the server is asked again.
        Ok(json
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default())
    }

    /// Starts a time entry on the task under a new client id, stopping a running one first.
    pub fn start(&self, task_id: i64, now: i64) -> rusqlite::Result<Running> {
        self.stop(now)?;
        self.insert(task_id, now, &self.account, &self.server)
    }

    /// Cuts `since` to `back` out of the running entry; the part after it keeps the server and account of the first.
    pub fn split(&self, since: i64, back: i64) -> rusqlite::Result<Option<Running>> {
        type Owner = (i64, Option<String>, Option<String>);
        let owner: Option<Owner> = self
            .conn
            .query_row(
                "SELECT task_id, account, server FROM time_entries WHERE stopped_at IS NULL",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        self.stop(since)?;
        owner
            .map(|(task_id, account, server)| self.insert(task_id, back, &account, &server))
            .transpose()
    }

    /// Adds a running entry under a new client id.
    fn insert(
        &self,
        task_id: i64,
        now: i64,
        account: &Option<String>,
        server: &Option<String>,
    ) -> rusqlite::Result<Running> {
        self.conn.execute(
            "INSERT INTO time_entries
                 (client_id, task_id, started_at, account, activity_known, heartbeat_at, server)
             VALUES (?1, ?2, ?3, ?4, ?5, ?3, ?6)",
            (
                Uuid::new_v4().to_string(),
                task_id,
                now,
                account,
                self.tracks_activity,
                server,
            ),
        )?;
        Ok(Running {
            task_id,
            started_at: now,
        })
    }

    /// Stops the running time entry, if there is one.
    pub fn stop(&self, now: i64) -> rusqlite::Result<()> {
        // The server refuses an entry that does not stop after it starts.
        self.conn.execute(
            "UPDATE time_entries SET stopped_at = max(?1, started_at + 1) WHERE stopped_at IS NULL",
            [now],
        )?;
        Ok(())
    }

    /// The time entry that was started and not stopped yet.
    pub fn running(&self) -> rusqlite::Result<Option<Running>> {
        self.conn
            .query_row(
                "SELECT task_id, started_at FROM time_entries WHERE stopped_at IS NULL",
                [],
                |row| {
                    Ok(Running {
                        task_id: row.get(0)?,
                        started_at: row.get(1)?,
                    })
                },
            )
            .optional()
    }

    /// The stopped time entries of the current account and server the server does not have yet, oldest first.
    pub fn unsynced(&self) -> rusqlite::Result<Vec<TimeEntry>> {
        let rows: Vec<(TimeEntry, bool)> = self
            .conn
            .prepare(
                "SELECT client_id, task_id,
                        strftime('%Y-%m-%dT%H:%M:%SZ', started_at, 'unixepoch'),
                        strftime('%Y-%m-%dT%H:%M:%SZ', stopped_at, 'unixepoch'),
                        activity_known
                 FROM time_entries
                 WHERE stopped_at IS NOT NULL AND synced = 0
                   AND (account IS NULL OR account = ?1)
                   AND (server IS NULL OR server = ?2)
                 ORDER BY started_at",
            )?
            .query_map((&self.account, &self.server), |row| {
                let entry = TimeEntry {
                    client_id: row.get(0)?,
                    task_id: row.get(1)?,
                    started_at: row.get(2)?,
                    stopped_at: row.get(3)?,
                    activity: None,
                };
                Ok((entry, row.get(4)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        rows.into_iter()
            .map(|(mut entry, known)| {
                if known {
                    entry.activity = Some(self.activity(&entry.client_id)?);
                }
                Ok(entry)
            })
            .collect()
    }

    /// Records that the server has the time entry, so it is not uploaded again.
    pub fn mark_synced(&self, client_id: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE time_entries SET synced = 1 WHERE client_id = ?1",
            [client_id],
        )?;
        Ok(())
    }

    fn shot_path(&self, client_id: &str) -> PathBuf {
        self.shots_dir.join(format!("{client_id}.jpg"))
    }

    /// Saves a screenshot for the entry that ran at `taken_at`; false (and no file) when none did.
    pub fn add_screenshot(&self, taken_at: i64, jpeg: &[u8]) -> rusqlite::Result<bool> {
        let client_id = Uuid::new_v4().to_string();
        let file = self.shot_path(&client_id);
        let saved = fs::create_dir_all(&self.shots_dir).and_then(|()| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                // Screenshots show whatever was on screen: only the user may read them.
                fs::set_permissions(&self.shots_dir, fs::Permissions::from_mode(0o700))?;
            }
            fs::write(&file, jpeg)
        });
        saved.map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
        // The timer may have stopped while grim was capturing, then no entry takes the screenshot.
        let added = self.conn.execute(
            "INSERT INTO screenshots (client_id, entry_client_id, taken_at)
             SELECT ?1, client_id, ?2 FROM time_entries
             WHERE started_at <= ?2 AND (stopped_at IS NULL OR stopped_at >= ?2)
             ORDER BY started_at DESC LIMIT 1",
            (&client_id, taken_at),
        );
        if !matches!(added, Ok(1)) {
            let _ = fs::remove_file(&file);
        }
        Ok(added? == 1)
    }

    /// The screenshots of the current account and server whose time entry the server has, oldest first (Q106).
    pub fn unsynced_screenshots(&self) -> rusqlite::Result<Vec<Screenshot>> {
        self.conn
            .prepare(
                "SELECT s.client_id, s.entry_client_id,
                        strftime('%Y-%m-%dT%H:%M:%SZ', s.taken_at, 'unixepoch')
                 FROM screenshots s JOIN time_entries e ON e.client_id = s.entry_client_id
                 WHERE e.synced = 1 AND (e.account IS NULL OR e.account = ?1)
                   AND (e.server IS NULL OR e.server = ?2)
                 ORDER BY s.taken_at",
            )?
            .query_map((&self.account, &self.server), |row| {
                let client_id: String = row.get(0)?;
                Ok(Screenshot {
                    path: self.shot_path(&client_id),
                    client_id,
                    entry_client_id: row.get(1)?,
                    taken_at: row.get(2)?,
                })
            })?
            .collect()
    }

    /// Deletes a screenshot and its file once the server has it or will never take it.
    pub fn forget_screenshot(&self, client_id: &str) -> rusqlite::Result<()> {
        self.conn
            .execute("DELETE FROM screenshots WHERE client_id = ?1", [client_id])?;
        let _ = fs::remove_file(self.shot_path(client_id));
        Ok(())
    }

    /// Every time entry, oldest first.
    #[cfg(test)]
    pub fn entries(&self) -> rusqlite::Result<Vec<Entry>> {
        self.conn
            .prepare(
                "SELECT client_id, task_id, started_at, stopped_at FROM time_entries ORDER BY started_at",
            )?
            .query_map([], |row| {
                Ok(Entry {
                    client_id: row.get(0)?,
                    task_id: row.get(1)?,
                    started_at: row.get(2)?,
                    stopped_at: row.get(3)?,
                })
            })?
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::api::{ActivityBlock, Task};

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
                        ..Default::default()
                    },
                    Task {
                        id: 12,
                        name: "Old banner".into(),
                        archived: true,
                        ..Default::default()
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

    /// A store with one stopped entry per start second, each 60 seconds long.
    fn tracked(name: &str, starts: &[i64]) -> Store {
        let store = Store::open(&db_path(name)).unwrap();
        for &start in starts {
            store.start(11, start).unwrap();
            store.stop(start + 60).unwrap();
        }
        store
    }

    #[test]
    fn a_stopped_entry_waits_for_upload_with_utc_times() {
        let store = tracked("unsynced", &[1_796_727_600]);
        let client_id = store.entries().unwrap().remove(0).client_id;
        assert_eq!(
            store.unsynced().unwrap(),
            vec![TimeEntry {
                client_id,
                task_id: 11,
                started_at: "2026-12-08T11:00:00Z".into(),
                stopped_at: "2026-12-08T11:01:00Z".into(),
                activity: None,
            }]
        );
    }

    #[test]
    fn a_running_entry_does_not_wait_for_upload() {
        let store = tracked("unsynced-running", &[]);
        store.start(11, 1000).unwrap();
        assert_eq!(store.unsynced().unwrap(), vec![]);
    }

    #[test]
    fn unsynced_entries_are_listed_oldest_first() {
        let store = tracked("unsynced-order", &[2000, 1000]);
        let starts: Vec<_> = store
            .unsynced()
            .unwrap()
            .into_iter()
            .map(|entry| entry.started_at)
            .collect();
        assert_eq!(starts, ["1970-01-01T00:16:40Z", "1970-01-01T00:33:20Z"]);
    }

    #[test]
    fn a_synced_entry_no_longer_waits_for_upload() {
        let store = tracked("synced", &[1000]);
        let client_id = store.unsynced().unwrap().remove(0).client_id;
        store.mark_synced(&client_id).unwrap();
        assert_eq!(store.unsynced().unwrap(), vec![]);
    }

    #[test]
    fn a_synced_entry_stays_in_the_store() {
        let store = tracked("synced-kept", &[1000]);
        let before = store.entries().unwrap();
        store.mark_synced(&before[0].client_id).unwrap();
        assert_eq!(store.entries().unwrap(), before);
    }

    #[test]
    fn mark_synced_leaves_the_other_entries_waiting() {
        let store = tracked("synced-one", &[1000, 2000]);
        let mut waiting = store.unsynced().unwrap();
        store.mark_synced(&waiting.remove(0).client_id).unwrap();
        assert_eq!(store.unsynced().unwrap(), waiting);
    }

    #[test]
    fn what_is_synced_survives_a_reopen() {
        let path = db_path("synced-reopen");
        let store = Store::open(&path).unwrap();
        for start in [1000, 2000] {
            store.start(11, start).unwrap();
            store.stop(start + 60).unwrap();
        }
        let mut waiting = store.unsynced().unwrap();
        store.mark_synced(&waiting.remove(0).client_id).unwrap();
        drop(store);
        assert_eq!(Store::open(&path).unwrap().unsynced().unwrap(), waiting);
    }

    #[test]
    fn entries_of_a_database_from_before_sync_wait_for_upload() {
        let path = db_path("before-sync");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        // The table as the timer PR made it, with no record of what is synced.
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                "CREATE TABLE time_entries (
                     client_id TEXT PRIMARY KEY,
                     task_id INTEGER NOT NULL,
                     started_at INTEGER NOT NULL,
                     stopped_at INTEGER
                 );
                 INSERT INTO time_entries VALUES ('3e75626a-9aaa-4395-ad52-07bf974bb1e5', 11, 1000, 1060);",
            )
            .unwrap();
        let waiting = Store::open(&path).unwrap().unsynced().unwrap();
        assert_eq!(waiting.len(), 1);
        assert_eq!(waiting[0].client_id, "3e75626a-9aaa-4395-ad52-07bf974bb1e5");
    }

    #[test]
    fn an_entry_belongs_to_the_account_it_was_started_under() {
        let mut store = Store::open(&db_path("account")).unwrap();
        store.set_account(Some("ada@example.com"));
        store.start(11, 1000).unwrap();
        store.stop(1060).unwrap();
        assert_eq!(store.unsynced().unwrap().len(), 1);
        store.set_account(Some("bob@example.com"));
        assert_eq!(store.unsynced().unwrap(), vec![]);
    }

    #[test]
    fn entries_from_before_accounts_go_to_whoever_logs_in() {
        let path = db_path("account-legacy");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        // The table as the sync PR left it: user_version 1, no account column.
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                "CREATE TABLE time_entries (
                     client_id TEXT PRIMARY KEY,
                     task_id INTEGER NOT NULL,
                     started_at INTEGER NOT NULL,
                     stopped_at INTEGER,
                     synced INTEGER NOT NULL DEFAULT 0
                 );
                 INSERT INTO time_entries VALUES ('3e75626a-9aaa-4395-ad52-07bf974bb1e5', 11, 1000, 1060, 0);
                 PRAGMA user_version = 1;",
            )
            .unwrap();
        let mut store = Store::open(&path).unwrap();
        store.set_account(Some("ada@example.com"));
        assert_eq!(store.unsynced().unwrap().len(), 1);
    }

    #[test]
    fn clear_projects_empties_the_cache() {
        let store = Store::open(&db_path("clear")).unwrap();
        store.save_projects(&sample()).unwrap();
        store.clear_projects().unwrap();
        assert_eq!(store.projects().unwrap(), vec![]);
    }

    #[cfg(unix)]
    #[test]
    fn the_database_is_readable_by_its_owner_only() {
        use std::os::unix::fs::PermissionsExt;

        let path = db_path("mode");
        Store::open(&path).unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn active_seconds_add_up_per_block_on_the_running_entry() {
        let mut store = Store::open(&db_path("active")).unwrap();
        store.set_tracks_activity(true);
        store.start(11, 1_200).unwrap();
        store.add_active(1_200, 100).unwrap();
        store.add_active(1_200, 50).unwrap();
        store.add_active(1_800, 30).unwrap();
        store.stop(1_900).unwrap();
        let entry = store.unsynced().unwrap().remove(0);
        assert_eq!(
            entry.activity,
            Some(vec![
                ActivityBlock {
                    block_start: "1970-01-01T00:20:00Z".into(),
                    active_seconds: 150
                },
                ActivityBlock {
                    block_start: "1970-01-01T00:30:00Z".into(),
                    active_seconds: 30
                },
            ])
        );
    }

    #[test]
    fn blocks_that_do_not_overlap_their_entry_are_not_uploaded() {
        let mut store = Store::open(&db_path("active-outside")).unwrap();
        store.set_tracks_activity(true);
        store.start(11, 1_200).unwrap();
        // The 600 block ends as the entry starts and the 1800 block starts as it stops: the server refuses both.
        for block in [600, 1_200, 1_800] {
            store.add_active(block, 30).unwrap();
        }
        store.stop(1_800).unwrap();
        assert_eq!(
            store.unsynced().unwrap()[0].activity,
            Some(vec![ActivityBlock {
                block_start: "1970-01-01T00:20:00Z".into(),
                active_seconds: 30
            }])
        );
    }

    #[test]
    fn an_entry_starts_with_a_heartbeat_and_later_ones_only_move_it_forward() {
        let store = Store::open(&db_path("beat")).unwrap();
        store.start(11, 1_000).unwrap();
        assert_eq!(store.last_beat().unwrap(), Some(1_000));
        store.beat(1_060).unwrap();
        // The window may hand in an older moment than the worker already saved.
        store.beat(1_030).unwrap();
        assert_eq!(store.last_beat().unwrap(), Some(1_060));
    }

    #[test]
    fn there_is_no_heartbeat_without_a_running_entry() {
        let store = tracked("beat-stopped", &[1_000]);
        store.beat(2_000).unwrap();
        assert_eq!(store.last_beat().unwrap(), None);
    }

    #[test]
    fn a_database_from_before_heartbeats_keeps_its_running_entry() {
        let path = db_path("before-heartbeats");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        // The table as the screenshots release left it: user_version 4, no heartbeat column.
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                "CREATE TABLE time_entries (
                     client_id TEXT PRIMARY KEY,
                     task_id INTEGER NOT NULL,
                     started_at INTEGER NOT NULL,
                     stopped_at INTEGER,
                     synced INTEGER NOT NULL DEFAULT 0,
                     account TEXT,
                     activity_known INTEGER NOT NULL DEFAULT 0
                 );
                 INSERT INTO time_entries (client_id, task_id, started_at) VALUES ('a', 11, 1000);
                 PRAGMA user_version = 4;",
            )
            .unwrap();
        let store = Store::open(&path).unwrap();
        assert_eq!(store.running().unwrap().map(|r| r.started_at), Some(1_000));
        assert_eq!(store.last_beat().unwrap(), None);
        store.beat(2_000).unwrap();
        assert_eq!(store.last_beat().unwrap(), Some(2_000));
    }

    const A: &str = "http://a:8300";
    const B: &str = "http://b:8300";

    #[test]
    fn a_database_from_before_servers_gives_its_rows_to_the_adopting_one() {
        let path = db_path("before-servers");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        // The tables as the heartbeat fix left them: user_version 5, no server columns.
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                "CREATE TABLE projects_cache (
                     id INTEGER PRIMARY KEY CHECK (id = 1),
                     json TEXT NOT NULL
                 );
                 CREATE TABLE time_entries (
                     client_id TEXT PRIMARY KEY,
                     task_id INTEGER NOT NULL,
                     started_at INTEGER NOT NULL,
                     stopped_at INTEGER,
                     synced INTEGER NOT NULL DEFAULT 0,
                     account TEXT,
                     activity_known INTEGER NOT NULL DEFAULT 0,
                     heartbeat_at INTEGER
                 );
                 CREATE TABLE screenshots (
                     client_id TEXT PRIMARY KEY,
                     entry_client_id TEXT NOT NULL,
                     taken_at INTEGER NOT NULL
                 );
                 INSERT INTO projects_cache VALUES (1, '[]');
                 INSERT INTO time_entries (client_id, task_id, started_at, stopped_at)
                 VALUES ('a', 11, 1000, 1060);
                 PRAGMA user_version = 5;",
            )
            .unwrap();
        let mut store = Store::open(&path).unwrap();
        store.set_server(Some(A));
        store.adopt().unwrap();
        assert_eq!(store.unsynced().unwrap().len(), 1);
        store.set_server(Some(B));
        // A second server finds nothing left to adopt.
        store.adopt().unwrap();
        assert_eq!(store.unsynced().unwrap(), vec![]);
        assert_eq!(store.waiting_elsewhere().unwrap(), [(A.to_string(), 1)]);
    }

    #[test]
    fn time_on_another_server_does_not_count_for_the_same_task_id() {
        let mut store = Store::open(&db_path("server-totals")).unwrap();
        store.set_server(Some(A));
        store.start(11, 1_000).unwrap();
        store.stop(1_060).unwrap();
        store.set_server(Some(B));
        assert_eq!(store.seconds_by_task(0, 2_000).unwrap().get(&11), None);
        store.set_server(Some(A));
        assert_eq!(store.seconds_by_task(0, 2_000).unwrap()[&11], 60);
    }

    #[test]
    fn cached_projects_belong_to_the_server_they_came_from() {
        let mut store = Store::open(&db_path("server-projects")).unwrap();
        store.set_server(Some(A));
        store.save_projects(&sample()).unwrap();
        store.set_server(Some(B));
        assert_eq!(store.projects().unwrap(), vec![]);
        store.set_server(Some(A));
        assert_eq!(store.projects().unwrap(), sample());
    }

    #[test]
    fn a_split_entry_keeps_its_server_and_account() {
        let mut store = Store::open(&db_path("server-split")).unwrap();
        store.set_server(Some(A));
        store.set_account(Some("ada@example.com"));
        store.start(11, 1_000).unwrap();
        store.set_server(Some(B));
        store.set_account(Some("bob@example.com"));
        let running = store.split(1_100, 1_400).unwrap();
        assert_eq!(
            running.map(|r| (r.task_id, r.started_at)),
            Some((11, 1_400))
        );
        store.stop(1_500).unwrap();
        assert_eq!(store.waiting_elsewhere().unwrap(), [(A.to_string(), 2)]);
        store.set_server(Some(A));
        store.set_account(Some("ada@example.com"));
        assert_eq!(store.unsynced().unwrap().len(), 2);
    }

    #[test]
    fn an_entry_tracked_without_an_idle_source_has_no_activity_data() {
        let store = tracked("no-activity", &[1_000]);
        // Nothing marked this store as having an idle source.
        assert_eq!(store.unsynced().unwrap()[0].activity, None);
    }

    #[test]
    fn active_seconds_with_nothing_running_go_nowhere() {
        let mut store = Store::open(&db_path("active-idle")).unwrap();
        store.set_tracks_activity(true);
        store.add_active(1_200, 100).unwrap();
        store.start(11, 1_200).unwrap();
        store.stop(1_300).unwrap();
        assert_eq!(store.unsynced().unwrap()[0].activity, Some(vec![]));
    }

    #[test]
    fn an_entry_with_an_idle_source_and_no_input_has_empty_activity() {
        let mut store = Store::open(&db_path("no-input")).unwrap();
        store.set_tracks_activity(true);
        store.start(11, 1_000).unwrap();
        store.stop(1_060).unwrap();
        assert_eq!(store.unsynced().unwrap()[0].activity, Some(vec![]));
    }

    #[test]
    fn today_adds_up_the_seconds_per_task_since_local_midnight() {
        let store = Store::open(&db_path("today")).unwrap();
        let now = store.local_midnight(1_796_740_000).unwrap() + 3_600;
        // Yesterday's entry does not count; one stopped and one running entry today do.
        store.start(11, now - 2 * 86_400).unwrap();
        store.stop(now - 2 * 86_400 + 600).unwrap();
        store.start(11, now - 1_800).unwrap();
        store.stop(now - 1_200).unwrap();
        store.start(12, now - 300).unwrap();
        let today = store.today_by_task(now).unwrap();
        assert_eq!(today.get(&11), Some(&600));
        assert_eq!(today.get(&12), Some(&300));
    }

    #[test]
    fn tracked_counts_every_day_on_this_computer() {
        let store = Store::open(&db_path("tracked-all")).unwrap();
        let now = store.local_midnight(1_796_740_000).unwrap() + 3_600;
        store.start(11, now - 2 * 86_400).unwrap();
        store.stop(now - 2 * 86_400 + 600).unwrap();
        store.start(11, now - 300).unwrap();
        assert_eq!(store.seconds_by_task(0, now).unwrap().get(&11), Some(&900));
    }

    #[test]
    fn an_entry_that_began_before_midnight_counts_from_midnight() {
        let store = Store::open(&db_path("today-midnight")).unwrap();
        let midnight = store.local_midnight(1_796_740_000).unwrap();
        store.start(11, midnight - 600).unwrap();
        store.stop(midnight + 900).unwrap();
        assert_eq!(
            store.today_by_task(midnight + 1_000).unwrap().get(&11),
            Some(&900)
        );
    }

    const JPEG: &[u8] = b"fake-jpeg";

    #[test]
    fn a_screenshot_is_saved_as_a_file_of_the_entry_it_was_taken_in() {
        let store = Store::open(&db_path("shot")).unwrap();
        store.start(11, 1_000).unwrap();
        assert!(store.add_screenshot(1_100, JPEG).unwrap());
        store.stop(1_200).unwrap();
        let entry = store.unsynced().unwrap().remove(0).client_id;
        store.mark_synced(&entry).unwrap();
        let [shot] = &store.unsynced_screenshots().unwrap()[..] else {
            panic!("expected one screenshot");
        };
        assert_eq!(shot.entry_client_id, entry);
        assert_eq!(shot.taken_at, "1970-01-01T00:18:20Z");
        assert_eq!(fs::read(&shot.path).unwrap(), JPEG);
    }

    #[test]
    fn a_screenshot_with_no_entry_at_its_moment_is_dropped() {
        let path = db_path("shot-no-entry");
        let store = Store::open(&path).unwrap();
        store.start(11, 1_000).unwrap();
        store.stop(1_050).unwrap();
        // The timer stopped while grim was still capturing.
        assert!(!store.add_screenshot(1_100, JPEG).unwrap());
        let files = fs::read_dir(path.parent().unwrap().join("screenshots"));
        assert_eq!(files.map_or(0, Iterator::count), 0);
    }

    #[test]
    fn a_screenshot_waits_for_upload_only_once_its_entry_is_on_the_server() {
        let store = Store::open(&db_path("shot-waits")).unwrap();
        store.start(11, 1_000).unwrap();
        store.add_screenshot(1_100, JPEG).unwrap();
        assert_eq!(store.unsynced_screenshots().unwrap(), vec![]);
        store.stop(1_200).unwrap();
        assert_eq!(store.unsynced_screenshots().unwrap(), vec![]);
        let entry = store.unsynced().unwrap().remove(0).client_id;
        store.mark_synced(&entry).unwrap();
        assert_eq!(store.unsynced_screenshots().unwrap().len(), 1);
    }

    #[test]
    fn a_forgotten_screenshot_leaves_the_disk() {
        let store = Store::open(&db_path("shot-forget")).unwrap();
        store.start(11, 1_000).unwrap();
        store.add_screenshot(1_100, JPEG).unwrap();
        store.stop(1_200).unwrap();
        store
            .mark_synced(&store.unsynced().unwrap()[0].client_id)
            .unwrap();
        let shot = store.unsynced_screenshots().unwrap().remove(0);
        store.forget_screenshot(&shot.client_id).unwrap();
        assert_eq!(store.unsynced_screenshots().unwrap(), vec![]);
        assert!(!shot.path.exists());
    }
}
