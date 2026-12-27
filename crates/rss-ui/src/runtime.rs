//! The sync engine's home: one tokio runtime on side threads, owned here, used only by sync
//! (plan-gpui.md §4). GPUI's executors never block on it; events come back over a channel.

use std::sync::Arc;

use async_channel::Receiver;
use rss_core::db::Db;
use rss_core::models::SyncEvent;
use rss_core::sync::{self, SyncEvents, SyncGuard};

/// A handle to start syncs. Cheap to share.
pub struct Syncer {
    db: Arc<Db>,
    guard: Arc<SyncGuard>,
    events: SyncEvents,
    runtime: tokio::runtime::Handle,
}

impl Syncer {
    pub(crate) fn runtime(&self) -> &tokio::runtime::Handle {
        &self.runtime
    }

    /// Starts the runtime and the interval scheduler. The receiver gets every [`SyncEvent`],
    /// from the scheduler and from [`Syncer::refresh_all`] alike.
    pub fn start(db: Arc<Db>) -> anyhow::Result<(Arc<Self>, Receiver<SyncEvent>)> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("rss-sync")
            .enable_all()
            .build()?;
        let handle = runtime.handle().clone();
        // The runtime lives as long as the process: parked on a thread of its own.
        std::thread::Builder::new()
            .name("rss-sync-runtime".into())
            .spawn(move || runtime.block_on(std::future::pending::<()>()))?;

        let (events, receiver) = async_channel::unbounded();
        let syncer = Arc::new(Self {
            db,
            guard: Arc::new(SyncGuard::default()),
            events,
            runtime: handle,
        });
        syncer.runtime.spawn(sync::run_scheduler(
            syncer.events.clone(),
            syncer.db.clone(),
            syncer.guard.clone(),
        ));
        Ok((syncer, receiver))
    }

    /// Syncs every feed now, as `r` does: feeds in backoff too. A second call while one runs
    /// does nothing.
    pub fn refresh_all(&self) {
        self.runtime.spawn(sync::refresh_all(
            self.events.clone(),
            self.db.clone(),
            self.guard.clone(),
            true,
        ));
    }

    pub(crate) fn refresh_feed(&self, id: i64) {
        self.runtime
            .spawn(sync::refresh_feed(self.events.clone(), self.db.clone(), id));
    }

    pub(crate) async fn prepare_feed(
        &self,
        input: String,
    ) -> rss_core::error::Result<sync::PreparedFeed> {
        let db = self.db.clone();
        self.runtime
            .spawn(async move { sync::prepare_feed(&db, &input).await })
            .await
            .map_err(|e| rss_core::error::AppError::Other(e.to_string()))?
    }
}
