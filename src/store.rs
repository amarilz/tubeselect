use crate::feed::Feed;
use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags, params};
use std::{fs, path::Path, time::Duration};

#[derive(serde::Serialize)]
pub struct Channel {
    pub id: String,
    pub name: String,
    pub shorts: bool,
}

#[derive(Clone, serde::Serialize)]
pub struct Video {
    pub id: String,
    pub title: String,
    pub channel: String,
}

pub struct Store(Connection);

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let store = Self::connect(path)?;
        store
            .0
            .prepare("SELECT id, name, shorts, active FROM channels LIMIT 0")
            .context("The file does not contain a valid TubeSelect database")?;
        store
            .0
            .prepare("SELECT id, channel, title, published, dismissed, file FROM videos LIMIT 0")
            .context("The file does not contain a valid TubeSelect database")?;
        Ok(store)
    }

    pub fn create(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::File::create_new(path).context("Could not create the SQLite file")?;
        let result = Self::initialize(path);
        if result.is_err() {
            let _ = fs::remove_file(path);
        }
        result
    }

    fn connect(path: &Path) -> Result<Self> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        Ok(Self(conn))
    }

    fn initialize(path: &Path) -> Result<Self> {
        let store = Self::connect(path)?;
        store.0.execute_batch(
            "
            BEGIN;
            CREATE TABLE channels (
                id TEXT PRIMARY KEY NOT NULL, name TEXT NOT NULL,
                shorts INTEGER NOT NULL, active INTEGER NOT NULL DEFAULT 1
            );
            CREATE TABLE videos (
                id TEXT PRIMARY KEY NOT NULL, channel TEXT NOT NULL REFERENCES channels(id),
                title TEXT NOT NULL, published INTEGER NOT NULL,
                dismissed INTEGER NOT NULL DEFAULT 0, file TEXT
            );
            COMMIT;
        ",
        )?;
        Ok(store)
    }

    pub fn add(&self, id: &str, name: &str, shorts: bool) -> Result<()> {
        self.0.execute(
            "
            INSERT INTO channels(id, name, shorts) VALUES(?1, ?2, ?3)
            ON CONFLICT(id) DO UPDATE SET name = excluded.name, shorts = excluded.shorts, active = 1
        ",
            params![id, name, shorts],
        )?;
        Ok(())
    }

    pub fn channels(&self) -> Result<Vec<Channel>> {
        let mut query = self.0.prepare("SELECT id, name, shorts FROM channels WHERE active = 1 ORDER BY name COLLATE NOCASE, id")?;
        let rows = query.query_map([], |row| {
            Ok(Channel {
                id: row.get(0)?,
                name: row.get(1)?,
                shorts: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        self.0
            .execute("UPDATE channels SET active = 0 WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn save_feed(&mut self, id: &str, feed: Feed) -> Result<usize> {
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let shorts: bool = tx.query_row(
            "SELECT shorts FROM channels WHERE id = ?1 AND active = 1",
            [id],
            |row| row.get(0),
        )?;
        tx.execute(
            "UPDATE channels SET name = ?1 WHERE id = ?2",
            params![feed.name, id],
        )?;
        let mut added = 0;
        for video in feed.videos {
            let excluded = video.short && !shorts;
            let changed = tx.execute("
                INSERT INTO videos(id, channel, title, published, dismissed) VALUES(?1, ?2, ?3, ?4, ?5)
                ON CONFLICT(id) DO UPDATE SET dismissed = 1
                WHERE excluded.dismissed = 1 AND videos.dismissed = 0 AND videos.file IS NULL
            ", params![video.id, id, video.title, video.published, excluded])?;
            if !excluded {
                added += changed;
            }
        }
        tx.commit()?;
        Ok(added)
    }

    pub fn pending_videos(&self) -> Result<Vec<Video>> {
        let mut query = self.0.prepare(
            "
            SELECT videos.id, videos.title, channels.name
            FROM videos JOIN channels ON channels.id = videos.channel
            WHERE channels.active = 1 AND dismissed = 0 AND file IS NULL
            ORDER BY published DESC, videos.id
        ",
        )?;
        let rows = query.query_map([], |row| {
            Ok(Video {
                id: row.get(0)?,
                title: row.get(1)?,
                channel: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn discard(&self, id: &str) -> Result<()> {
        self.0.execute(
            "UPDATE videos SET dismissed = 1 WHERE id = ?1 AND file IS NULL",
            [id],
        )?;
        Ok(())
    }

    pub fn complete_download(&self, id: &str, path: &str) -> Result<bool> {
        Ok(self.0.execute(
            "UPDATE videos SET file = ?1 WHERE id = ?2 AND dismissed = 0 AND file IS NULL",
            params![path, id],
        )? == 1)
    }
}
