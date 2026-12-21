//! rssterm's headless core: everything but the window.
//!
//! The SQLite store ([`db`]), feed sync ([`sync`]), OPML, settings and the
//! domain types. It knows nothing about Tauri or GPUI: sync progress goes out
//! as [`sync::SyncEvent`]s on a channel the shell drains.

pub mod db;
pub mod error;
pub mod models;
pub mod opml;
pub mod settings;
pub mod sync;
