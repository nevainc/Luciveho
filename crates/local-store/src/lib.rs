use luciveho_protocol::{JobStatus, Kind};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::Path};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub struct Store(Connection);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub source: String,
    pub folder: String,
    pub volume: String,
    pub by_month: bool,
    pub state: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileEntry {
    pub item: String,
    pub index: u32,
    pub key: Option<String>,
    pub object_id: String,
    pub name: String,
    pub date: Option<String>,
    pub kind: Kind,
    pub expected: Option<u64>,
    pub state: String,
    pub temp: Option<String>,
    #[serde(default)]
    pub temp_owner: Option<String>,
    pub destination: Option<String>,
    pub length: Option<u64>,
    pub hash: Option<String>,
    pub error: Option<String>,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.pragma_update(None, "foreign_keys", "ON")?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "FULL")?;
        let version: u32 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
        match version {
            0 => db.execute_batch("
              BEGIN;
              CREATE TABLE jobs (id TEXT PRIMARY KEY, source TEXT NOT NULL, folder TEXT NOT NULL, payload TEXT NOT NULL, state TEXT NOT NULL);
              CREATE TABLE items (job TEXT REFERENCES jobs(id) ON DELETE CASCADE, id TEXT, PRIMARY KEY(job,id));
              CREATE TABLE files (job TEXT, item TEXT, idx INTEGER, source_key TEXT, state TEXT NOT NULL, payload TEXT NOT NULL,
                PRIMARY KEY(job,idx), FOREIGN KEY(job,item) REFERENCES items(job,id) ON DELETE CASCADE);
              CREATE INDEX files_repeat ON files(source_key,state);
              CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
              PRAGMA user_version=1;
              COMMIT;
            ")?,
            1 => {}
            _ => return Err("Версия журнала новее этой сборки".into()),
        }
        Ok(Self(db))
    }

    pub fn add_job(&mut self, job: &Job, files: &[FileEntry]) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute(
            "INSERT INTO jobs VALUES (?1,?2,?3,?4,?5)",
            params![
                job.id,
                job.source,
                job.folder,
                serde_json::to_string(job)?,
                job.state
            ],
        )?;
        {
            let mut add_item = tx.prepare_cached("INSERT OR IGNORE INTO items VALUES (?1,?2)")?;
            let mut add_file = tx.prepare_cached("INSERT INTO files VALUES (?1,?2,?3,?4,?5,?6)")?;
            for file in files {
                add_item.execute(params![job.id, file.item])?;
                add_file.execute(params![
                    job.id,
                    file.item,
                    file.index,
                    file.key,
                    file.state,
                    serde_json::to_string(file)?
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn set_job(&self, id: &str, state: &str) -> Result<()> {
        self.0
            .execute("UPDATE jobs SET state=?2 WHERE id=?1", params![id, state])?;
        Ok(())
    }

    pub fn put_file(&self, id: &str, file: &FileEntry) -> Result<()> {
        self.0.execute(
            "UPDATE files SET state=?3,payload=?4 WHERE job=?1 AND idx=?2",
            params![id, file.index, file.state, serde_json::to_string(file)?],
        )?;
        Ok(())
    }

    pub fn job(&self, id: &str) -> Result<Job> {
        let (payload, state): (String, String) =
            self.0
                .query_row("SELECT payload,state FROM jobs WHERE id=?1", [id], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?;
        let mut job: Job = serde_json::from_str(&payload)?;
        job.state = state;
        Ok(job)
    }

    pub fn latest(&self) -> Result<Option<Job>> {
        let id: Option<String> = self
            .0
            .query_row("SELECT id FROM jobs ORDER BY rowid DESC LIMIT 1", [], |r| {
                r.get(0)
            })
            .optional()?;
        id.map(|id| self.job(&id)).transpose()
    }

    pub fn recoverable(&self) -> Result<Option<Job>> {
        let id: Option<String> = self.0.query_row(
            "SELECT id FROM jobs WHERE state IN ('running','paused','queued','interrupted') ORDER BY rowid DESC LIMIT 1",
            [], |r| r.get(0)).optional()?;
        id.map(|id| self.job(&id)).transpose()
    }

    pub fn files(&self, job: &str) -> Result<Vec<FileEntry>> {
        let mut stmt = self
            .0
            .prepare_cached("SELECT payload FROM files WHERE job=?1 ORDER BY idx")?;
        let rows = stmt.query_map([job], |r| r.get::<_, String>(0))?;
        rows.map(|row| Ok(serde_json::from_str(&row?)?)).collect()
    }

    pub fn previous(&self, job: &Job, key: &str) -> Result<Vec<FileEntry>> {
        let mut stmt = self.0.prepare_cached(
            "SELECT f.payload FROM files f JOIN jobs j ON j.id=f.job
             WHERE j.source=?1 AND j.folder=?2 AND f.source_key=?3 AND j.id!=?4
               AND f.state IN ('committed','existing') ORDER BY j.rowid DESC",
        )?;
        let rows = stmt.query_map(params![job.source, job.folder, key, job.id], |r| {
            r.get::<_, String>(0)
        })?;
        rows.map(|row| Ok(serde_json::from_str(&row?)?)).collect()
    }

    pub fn history(&self) -> Result<Vec<JobStatus>> {
        let mut stmt = self
            .0
            .prepare("SELECT id FROM jobs ORDER BY rowid DESC LIMIT 100")?;
        let ids = stmt.query_map([], |r| r.get::<_, String>(0))?;
        ids.map(|id| self.status(&id?)).collect()
    }

    pub fn status(&self, id: &str) -> Result<JobStatus> {
        let job = self.job(id)?;
        let files = self.files(id)?;
        let mut status = JobStatus {
            id: job.id,
            state: job.state,
            path: job.folder,
            files: files.len() as u32,
            items: 0,
            complete_items: 0,
            partial_items: 0,
            copied: 0,
            existing: 0,
            unknown: 0,
            failed: 0,
            errors: vec![],
            bytes: String::new(),
        };
        let mut bytes = 0u64;
        let mut groups = HashMap::<&str, (u32, u32)>::new();
        for file in &files {
            let group = groups.entry(&file.item).or_default();
            group.0 += 1;
            match file.state.as_str() {
                "committed" => {
                    status.copied += 1;
                    status.unknown += u32::from(file.expected.is_none());
                    bytes = bytes.saturating_add(file.length.unwrap_or_default());
                    group.1 += 1;
                }
                "existing" => {
                    status.existing += 1;
                    group.1 += 1;
                }
                _ if file.state == "failed" || file.error.is_some() => status.failed += 1,
                _ => {}
            }
            if let Some(error) = &file.error {
                if status.errors.len() < 30 {
                    status.errors.push(format!("{} — {}", file.name, error));
                }
            }
        }
        status.items = groups.len() as u32;
        for (total, done) in groups.into_values() {
            if done == total {
                status.complete_items += 1;
            } else if done != 0 {
                status.partial_items += 1;
            }
        }
        status.bytes = bytes.to_string();
        Ok(status)
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .0
            .query_row("SELECT value FROM settings WHERE key=?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.0.execute("INSERT INTO settings VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key,value])?;
        Ok(())
    }

    pub fn forget_setting(&self, key: &str) -> Result<()> {
        self.0.execute("DELETE FROM settings WHERE key=?1", [key])?;
        Ok(())
    }

    pub fn clear_history(&self) -> Result<()> {
        self.0.execute("DELETE FROM jobs WHERE state='finished' AND NOT EXISTS
                         (SELECT 1 FROM files WHERE job=jobs.id AND state NOT IN ('committed','existing'))", [])?;
        Ok(())
    }
}

impl Store {
    pub fn repeat_index(
        &self,
        source: &str,
        folder: &str,
    ) -> Result<HashMap<String, Vec<FileEntry>>> {
        let mut query = self.0.prepare_cached(
            "SELECT f.source_key,f.payload FROM files f JOIN jobs j ON j.id=f.job
             WHERE j.source=?1 AND j.folder=?2 AND f.source_key IS NOT NULL AND f.state IN ('committed','existing')
             ORDER BY j.rowid DESC")?;
        let rows = query.query_map(params![source, folder], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut index: HashMap<String, Vec<FileEntry>> = HashMap::new();
        for row in rows {
            let (key, payload) = row?;
            index
                .entry(key)
                .or_default()
                .push(serde_json::from_str(&payload)?);
        }
        Ok(index)
    }
}
