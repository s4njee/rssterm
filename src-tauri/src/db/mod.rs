//! SQLite access.
//!
//! The app is single-user and local, so one connection behind a mutex is
//! plenty and keeps the repository functions plain synchronous code. Callers
//! must not hold the guard across an `.await`; `Db::with` makes that hard to do
//! by accident.

pub mod defaults;
pub mod repo;
pub mod schema;

#[cfg(test)]
mod repo_tests;

use std::path::Path;
use std::sync::Mutex;

use rusqlite::Connection;

use crate::error::Result;

pub struct Db {
    conn: Mutex<Connection>,
}

impl Db {
    /// Open (creating if needed) the database at `path` and migrate it.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| crate::error::AppError::Other(format!("creating {parent:?}: {e}")))?;
        }
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    /// In-memory database, for tests.
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        // WAL keeps reads from blocking behind the sync writer.
        conn.pragma_update(None, "journal_mode", "WAL")?;
        // NORMAL is the standard durability tradeoff under WAL: safe against
        // app crashes, and a power-loss window costs at most the newest sync.
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;

        schema::migrate(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Run `f` with the connection held. Keep the closure free of `.await`.
    pub fn with<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        // A poisoned lock means another thread panicked mid-query. The
        // connection itself is still usable, and failing every later call is
        // worse than continuing, so recover the guard.
        let guard = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        f(&guard)
    }
}
