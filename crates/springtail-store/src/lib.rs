//! springtail-store: traffic history in SQLite (S6, spec 006).
//!
//! Every [`Sample`] is added to three rollups at once: per minute, per hour and per day.
//! [`HistoryStore::prune`] drops rows past each rollup's retention. Buckets are UTC.

mod recorder;
mod writer;

pub use recorder::Recorder;
pub use writer::{Batcher, FLUSH_EVERY_MS, HistoryTee, PRUNE_EVERY_MS, record_history};

use rusqlite::{Connection, OptionalExtension, params};
use springtail_core::model::Timestamp;
use std::path::Path;

/// Bump with a new step in [`migrate`]; old files are upgraded in place.
pub const SCHEMA_VERSION: u32 = 1;

const MINUTE_MS: u64 = 60_000;
const HOUR_MS: u64 = 60 * MINUTE_MS;
const DAY_MS: u64 = 24 * HOUR_MS;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("history database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("history database has schema {found}, newer than this Springtail ({supported})")]
    NewerSchema { found: u32, supported: u32 },
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// What a total is kept for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dimension {
    App = 0,
    Host = 1,
    Country = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Resolution {
    Minute,
    Hour,
    Day,
}

impl Resolution {
    pub const ALL: [Resolution; 3] = [Resolution::Minute, Resolution::Hour, Resolution::Day];

    pub fn bucket_ms(self) -> u64 {
        match self {
            Resolution::Minute => MINUTE_MS,
            Resolution::Hour => HOUR_MS,
            Resolution::Day => DAY_MS,
        }
    }

    /// How long rows of this rollup are kept (R-HIS-01).
    pub fn retention_ms(self) -> u64 {
        match self {
            Resolution::Minute => 7 * DAY_MS,
            Resolution::Hour => 90 * DAY_MS,
            Resolution::Day => 365 * DAY_MS,
        }
    }

    pub fn bucket(self, at: Timestamp) -> Timestamp {
        Timestamp(at.0 - at.0 % self.bucket_ms())
    }

    fn table(self) -> &'static str {
        match self {
            Resolution::Minute => "rollup_minute",
            Resolution::Hour => "rollup_hour",
            Resolution::Day => "rollup_day",
        }
    }
}

/// Bytes moved for one key, at one time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sample {
    pub at: Timestamp,
    pub dim: Dimension,
    pub key: String,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

/// Total of one bucket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub bucket: Timestamp,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

/// Total of one key over a range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ranked {
    pub key: String,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

pub struct HistoryStore {
    conn: Connection,
}

fn sql_ts(t: Timestamp) -> i64 {
    i64::try_from(t.0).unwrap_or(i64::MAX)
}

fn sql_u64(v: u64) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}

fn from_sql(v: i64) -> u64 {
    u64::try_from(v).unwrap_or(0)
}

impl HistoryStore {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self> {
        migrate(&mut conn)?;
        Ok(Self { conn })
    }

    pub fn schema_version(&self) -> Result<u32> {
        Ok(self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    /// Adds every sample to all three rollups, in one transaction.
    pub fn record(&mut self, samples: &[Sample]) -> Result<()> {
        if samples.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        {
            let mut find = tx.prepare_cached("SELECT id FROM keys WHERE dim = ?1 AND name = ?2")?;
            let mut insert_key =
                tx.prepare_cached("INSERT INTO keys (dim, name) VALUES (?1, ?2)")?;
            let mut upserts = Resolution::ALL
                .iter()
                .map(|res| {
                    tx.prepare_cached(&format!(
                        "INSERT INTO {} (bucket, dim, key, bytes_in, bytes_out) VALUES (?1, ?2, ?3, ?4, ?5)
                         ON CONFLICT (bucket, dim, key) DO UPDATE SET
                           bytes_in = bytes_in + excluded.bytes_in,
                           bytes_out = bytes_out + excluded.bytes_out",
                        res.table()
                    ))
                })
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for s in samples {
                if s.bytes_in == 0 && s.bytes_out == 0 {
                    continue;
                }
                let dim = s.dim as i64;
                let key: i64 = match find
                    .query_row(params![dim, s.key], |r| r.get(0))
                    .optional()?
                {
                    Some(id) => id,
                    None => {
                        insert_key.execute(params![dim, s.key])?;
                        tx.last_insert_rowid()
                    }
                };
                for (res, stmt) in Resolution::ALL.iter().zip(upserts.iter_mut()) {
                    stmt.execute(params![
                        sql_ts(res.bucket(s.at)),
                        dim,
                        key,
                        sql_u64(s.bytes_in),
                        sql_u64(s.bytes_out)
                    ])?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Drops rows past their rollup's retention, then keys no row uses.
    pub fn prune(&mut self, now: Timestamp) -> Result<()> {
        let tx = self.conn.transaction()?;
        for res in Resolution::ALL {
            let cutoff = now.0.saturating_sub(res.retention_ms());
            tx.execute(
                &format!("DELETE FROM {} WHERE bucket < ?1", res.table()),
                params![sql_ts(Timestamp(cutoff))],
            )?;
        }
        tx.execute(
            "DELETE FROM keys WHERE id NOT IN (
               SELECT key FROM rollup_day UNION SELECT key FROM rollup_hour
               UNION SELECT key FROM rollup_minute)",
            [],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Totals per bucket in `[from, to)`, for all keys of `dim` or for one key.
    pub fn series(
        &self,
        res: Resolution,
        dim: Dimension,
        key: Option<&str>,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<Vec<Point>> {
        let sql = format!(
            "SELECT r.bucket, SUM(r.bytes_in), SUM(r.bytes_out) FROM {} r
             JOIN keys k ON k.id = r.key
             WHERE r.dim = ?1 AND r.bucket >= ?2 AND r.bucket < ?3
               AND (?4 IS NULL OR k.name = ?4)
             GROUP BY r.bucket ORDER BY r.bucket",
            res.table()
        );
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let rows = stmt.query_map(params![dim as i64, sql_ts(from), sql_ts(to), key], |r| {
            Ok(Point {
                bucket: Timestamp(from_sql(r.get(0)?)),
                bytes_in: from_sql(r.get(1)?),
                bytes_out: from_sql(r.get(2)?),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The `limit` keys of `dim` that moved the most bytes in `[from, to)`.
    pub fn top(
        &self,
        res: Resolution,
        dim: Dimension,
        from: Timestamp,
        to: Timestamp,
        limit: usize,
    ) -> Result<Vec<Ranked>> {
        let sql = format!(
            "SELECT k.name, SUM(r.bytes_in) AS i, SUM(r.bytes_out) AS o FROM {} r
             JOIN keys k ON k.id = r.key
             WHERE r.dim = ?1 AND r.bucket >= ?2 AND r.bucket < ?3
             GROUP BY r.key ORDER BY i + o DESC, k.name LIMIT ?4",
            res.table()
        );
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let rows = stmt.query_map(
            params![
                dim as i64,
                sql_ts(from),
                sql_ts(to),
                i64::try_from(limit).unwrap_or(i64::MAX)
            ],
            |r| {
                Ok(Ranked {
                    key: r.get(0)?,
                    bytes_in: from_sql(r.get(1)?),
                    bytes_out: from_sql(r.get(2)?),
                })
            },
        )?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Number of distinct keys stored.
    pub fn key_count(&self) -> Result<u64> {
        let n: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM keys", [], |r| r.get(0))?;
        Ok(from_sql(n))
    }

    /// Bytes the database uses (pages in use; excludes the WAL).
    pub fn size_bytes(&self) -> Result<u64> {
        let pages: i64 = self
            .conn
            .pragma_query_value(None, "page_count", |r| r.get(0))?;
        let free: i64 = self
            .conn
            .pragma_query_value(None, "freelist_count", |r| r.get(0))?;
        let size: i64 = self
            .conn
            .pragma_query_value(None, "page_size", |r| r.get(0))?;
        Ok(from_sql((pages - free) * size))
    }
}

fn migrate(conn: &mut Connection) -> Result<()> {
    let found: u32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if found > SCHEMA_VERSION {
        return Err(StoreError::NewerSchema {
            found,
            supported: SCHEMA_VERSION,
        });
    }
    let tx = conn.transaction()?;
    if found < 1 {
        let mut sql = String::from(
            "CREATE TABLE keys (
               id INTEGER PRIMARY KEY,
               dim INTEGER NOT NULL,
               name TEXT NOT NULL,
               UNIQUE (dim, name));",
        );
        for res in Resolution::ALL {
            sql.push_str(&format!(
                "CREATE TABLE {} (
                   bucket INTEGER NOT NULL,
                   dim INTEGER NOT NULL,
                   key INTEGER NOT NULL,
                   bytes_in INTEGER NOT NULL,
                   bytes_out INTEGER NOT NULL,
                   PRIMARY KEY (bucket, dim, key)) WITHOUT ROWID;",
                res.table()
            ));
        }
        tx.execute_batch(&sql)?;
    }
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    tx.commit()?;
    Ok(())
}
