//! User settings.
//!
//! Sync cadence and retention control network usage and storage. The optional
//! Dock badge is a macOS display preference and defaults to off.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::db::repo;
use crate::error::{AppError, Result};

/// Minutes between background syncs. `0` means "only when I ask".
pub const SYNC_INTERVAL_CHOICES: &[i64] = &[0, 5, 15, 30, 60, 180];

/// Days to keep a read article. `0` means "keep everything".
pub const RETENTION_CHOICES: &[i64] = &[0, 30, 90, 365];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub sync_interval_minutes: i64,
    pub retention_days: i64,
    #[serde(default)]
    pub show_dock_badge: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sync_interval_minutes: 15,
            retention_days: 90,
            show_dock_badge: false,
        }
    }
}

impl Settings {
    /// Forces both fields to a known choice.
    ///
    /// These values arrive from JSON on disk and from the webview, so neither
    /// is trustworthy. An unchecked interval of `0.0001` would hammer every
    /// feed in a hot loop; an unchecked retention of `-1` would delete
    /// everything ever read.
    fn sanitized(self) -> Self {
        let default = Settings::default();
        let pick = |value: i64, choices: &[i64], fallback: i64| {
            if choices.contains(&value) {
                value
            } else {
                fallback
            }
        };
        Self {
            sync_interval_minutes: pick(
                self.sync_interval_minutes,
                SYNC_INTERVAL_CHOICES,
                default.sync_interval_minutes,
            ),
            retention_days: pick(
                self.retention_days,
                RETENTION_CHOICES,
                default.retention_days,
            ),
            show_dock_badge: self.show_dock_badge,
        }
    }

    /// How often to sync in the background, or `None` for manual-only.
    pub fn sync_interval(&self) -> Option<std::time::Duration> {
        (self.sync_interval_minutes > 0)
            .then(|| std::time::Duration::from_secs(self.sync_interval_minutes as u64 * 60))
    }

    /// How long to keep read articles, or `None` to keep them forever.
    pub fn retention(&self) -> Option<i64> {
        (self.retention_days > 0).then_some(self.retention_days)
    }
}

/// The `ui_state` row the settings JSON blob lives in.
const KEY: &str = "settings";

/// Reads the stored settings, falling back to [`Settings::default`].
///
/// Never fails on bad data: an unset key, a blob that will not parse, and a
/// value outside the offered choices all read as the defaults. Settings are not
/// worth refusing to open the app over, and the defaults are always a working
/// answer. Only a genuine database error propagates.
pub fn load(conn: &Connection) -> Result<Settings> {
    let Some(raw) = repo::get_ui_state(conn, KEY)? else {
        return Ok(Settings::default());
    };
    // Settings that cannot be parsed must not stop the app from opening; the
    // defaults are always a working answer.
    Ok(serde_json::from_str::<Settings>(&raw)
        .map(Settings::sanitized)
        .unwrap_or_default())
}

/// Stores `settings` and returns what was actually stored after sanitizing.
pub fn save(conn: &Connection, settings: Settings) -> Result<Settings> {
    let settings = settings.sanitized();
    let raw = serde_json::to_string(&settings)
        .map_err(|e| AppError::Other(format!("could not serialize settings: {e}")))?;
    repo::set_ui_state(conn, KEY, &raw)?;
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[test]
    fn an_unset_database_reports_the_defaults() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(db.with(load).unwrap(), Settings::default());
    }

    #[test]
    fn settings_round_trip() {
        let db = Db::open_in_memory().unwrap();
        let wanted = Settings {
            sync_interval_minutes: 60,
            retention_days: 365,
            show_dock_badge: true,
        };
        assert_eq!(db.with(|conn| save(conn, wanted)).unwrap(), wanted);
        assert_eq!(db.with(load).unwrap(), wanted);
    }

    #[test]
    fn nonsense_values_fall_back_instead_of_being_stored() {
        let db = Db::open_in_memory().unwrap();
        let saved = db
            .with(|conn| {
                save(
                    conn,
                    Settings {
                        // A hot-loop interval and a delete-everything retention.
                        sync_interval_minutes: -5,
                        retention_days: -1,
                        ..Settings::default()
                    },
                )
            })
            .unwrap();
        assert_eq!(saved, Settings::default());
        assert_eq!(db.with(load).unwrap(), Settings::default());
    }

    #[test]
    fn an_unrecognised_interval_is_not_quietly_honoured() {
        let db = Db::open_in_memory().unwrap();
        let saved = db
            .with(|conn| {
                save(
                    conn,
                    Settings {
                        sync_interval_minutes: 1, // not offered; would be a lot of polling
                        retention_days: 90,
                        ..Settings::default()
                    },
                )
            })
            .unwrap();
        assert_eq!(saved.sync_interval_minutes, 15);
    }

    #[test]
    fn a_corrupt_blob_reads_as_defaults_rather_than_failing() {
        let db = Db::open_in_memory().unwrap();
        db.with(|conn| repo::set_ui_state(conn, KEY, "{not json at all"))
            .unwrap();
        assert_eq!(db.with(load).unwrap(), Settings::default());
    }

    #[test]
    fn zero_means_off_not_zero() {
        let manual = Settings {
            sync_interval_minutes: 0,
            retention_days: 0,
            ..Settings::default()
        };
        assert_eq!(
            manual.sync_interval(),
            None,
            "0 minutes is manual-only, not a 0s poll"
        );
        assert_eq!(
            manual.retention(),
            None,
            "0 days keeps forever, not deletes everything"
        );
    }

    #[test]
    fn intervals_and_retention_convert() {
        let settings = Settings {
            sync_interval_minutes: 30,
            retention_days: 365,
            ..Settings::default()
        };
        assert_eq!(settings.sync_interval().unwrap().as_secs(), 1800);
        assert_eq!(settings.retention(), Some(365));
    }
}
