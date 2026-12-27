//! Headless checks for the GPUI shell (macOS: GPUI's offscreen capture is Metal only).
//!
//! - `headless seed DIR N`: a synthetic database of N articles in DIR (24 feeds, 4 folders).
//! - `headless shot DIR OUT.png [ROW]`: the window at 1420 × 900 over DIR's database, with
//!   row ROW open.
//! - `headless demo-shot OUT.png [WIDTH] [THEME]`: the in-memory demo library.
//! - `headless perf DIR`: frame times while moving through the whole list with `j`, and
//!   jumping with `G` / `gg`.
//!
//! Point DIR at a copy of a real database, or at one `seed` made; never at the app's own.

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("headless: GPUI's offscreen capture needs macOS");
}

#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    mac::main()
}

#[cfg(target_os = "macos")]
mod mac {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use anyhow::{Context as _, bail};
    use gpui::{AnyWindowHandle, AppContext as _, Entity, VisualTestAppContext, size};
    use rss_core::db::{Db, repo};
    use rss_ui::model::AppModel;
    use rss_ui::theme::Appearance;
    use rss_ui::workspace::{self, Workspace};

    pub fn main() -> anyhow::Result<()> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let arg = |i: usize| args.get(i).map(String::as_str);
        match (arg(0), arg(1)) {
            (Some("seed"), Some(dir)) => seed(Path::new(dir), arg(2).unwrap_or("10000").parse()?),
            (Some("shot"), Some(dir)) => shot(
                Path::new(dir),
                &PathBuf::from(arg(2).context("output png")?),
                arg(3).map(str::parse).transpose()?,
            ),
            (Some("demo-shot"), Some(out)) => {
                let width = arg(2).map(str::parse).transpose()?.unwrap_or(1420.);
                let appearance = arg(3)
                    .map(|token| {
                        Appearance::with_theme(token)
                            .with_context(|| format!("unknown theme {token}"))
                    })
                    .transpose()?;
                let h = Headless::with_db(rss_ui::demo::database()?, width, appearance)?;
                capture(h, Path::new(out), Some(0))
            }
            (Some("perf"), Some(dir)) => perf(Path::new(dir)),
            _ => bail!(
                "usage: headless seed DIR [N] | shot DIR OUT.png [ROW] | demo-shot OUT.png [WIDTH] [THEME] | perf DIR"
            ),
        }
    }

    fn seed(dir: &Path, n: usize) -> anyhow::Result<()> {
        let db = Db::open(&dir.join("rssterm.db"))?;
        let words = [
            "async",
            "kernel",
            "SQLite",
            "Rust",
            "layout",
            "compiler",
            "GPU",
            "cache",
            "network",
            "font",
            "parser",
            "scheduler",
            "allocator",
            "protocol",
            "design",
            "browser",
        ];
        let start = Instant::now();
        db.with(|c| {
            let tx = c.unchecked_transaction()?;
            let mut feeds = Vec::new();
            for (f, folder) in ["dev", "design", "news", "long reads"].iter().enumerate() {
                let folder = repo::create_folder(&tx, folder)?;
                for i in 0..6 {
                    let id = repo::insert_feed(
                        &tx,
                        &format!("Feed {}{}", (b'A' + f as u8) as char, i + 1),
                        &format!("https://feeds.example/{f}/{i}.xml"),
                        None,
                        Some(folder),
                    )?;
                    feeds.push(id);
                }
            }
            let now = repo::now();
            for a in 0..n {
                let feed = feeds[a % feeds.len()];
                let title = format!(
                    "{} {} notes: what {} taught us about {} ({a})",
                    words[a % words.len()],
                    words[(a / 3) % words.len()],
                    words[(a / 7) % words.len()],
                    words[(a / 11) % words.len()],
                );
                repo::upsert_article(
                    &tx,
                    feed,
                    &repo::IncomingArticle {
                        guid: format!("seed-{a}"),
                        title,
                        url: Some(format!("https://example.com/{a}")),
                        author: Some("someone".into()),
                        published_at: Some(now - (a as i64) * 900),
                        content_html: None,
                        summary: None,
                    },
                )?;
            }
            // A third read.
            tx.execute("UPDATE articles SET is_read = 1 WHERE id % 3 = 0", [])?;
            tx.commit()?;
            Ok(())
        })?;
        println!("seeded {n} articles in {:?}", start.elapsed());
        Ok(())
    }

    /// Fields drop in order: the view before the app, or GPUI reports a leaked handle.
    struct Headless {
        model: Entity<AppModel>,
        window: AnyWindowHandle,
        cx: VisualTestAppContext,
    }

    impl Headless {
        fn open(dir: &Path) -> anyhow::Result<Self> {
            Self::with_db(Arc::new(Db::open(&dir.join("rssterm.db"))?), 1420., None)
        }

        fn with_db(
            db: Arc<Db>,
            width: f32,
            appearance: Option<Appearance>,
        ) -> anyhow::Result<Self> {
            let mut cx = VisualTestAppContext::with_asset_source(
                gpui_platform::current_platform(false),
                Arc::new(rss_ui::assets::Assets),
            );
            cx.update(|cx| {
                rss_ui::init(cx);
                if let Some(appearance) = appearance {
                    appearance.apply(cx.window_appearance(), cx);
                }
            });
            workspace::draw_stand_ins(true);
            let model = cx.update(|cx| cx.new(|cx| AppModel::new(db, None, None, cx)));
            let model_for_view = model.clone();
            let window = cx
                .open_offscreen_window(size(gpui::px(width), gpui::px(900.)), |window, cx| {
                    cx.new(|cx| Workspace::new(model_for_view, window, cx))
                })?;
            let mut this = Self {
                cx,
                window: window.into(),
                model,
            };
            // The first load, then the selection's article.
            for _ in 0..3 {
                this.settle();
            }
            Ok(this)
        }

        fn settle(&mut self) {
            self.cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(30));
            self.cx.run_until_parked();
            self.frame();
        }

        /// Draws one frame; returns how long layout, prepaint and paint took.
        fn frame(&mut self) -> Duration {
            let start = Instant::now();
            let _ = self.cx.update_window(self.window, |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            start.elapsed()
        }

        fn rows(&mut self) -> usize {
            let model = self.model.clone();
            self.cx.update(|cx| model.read(cx).rows.len())
        }

        fn wait_for_rows(&mut self, wanted: usize) -> anyhow::Result<()> {
            let deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < deadline {
                self.cx.run_until_parked();
                if self.rows() == wanted {
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            bail!("expected {wanted} article rows, found {}", self.rows());
        }
    }

    fn shot(dir: &Path, out: &Path, row: Option<usize>) -> anyhow::Result<()> {
        capture(Headless::open(dir)?, out, row)
    }

    fn capture(mut h: Headless, out: &Path, row: Option<usize>) -> anyhow::Result<()> {
        if let Some(row) = row {
            let model = h.model.clone();
            h.cx.update(|cx| model.update(cx, |m, cx| m.select(row, cx)));
            h.settle();
            h.settle();
        }
        let image = h.cx.capture_screenshot(h.window)?;
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        image.save(out)?;
        println!(
            "wrote {} ({}×{})",
            out.display(),
            image.width(),
            image.height()
        );
        Ok(())
    }

    fn perf(dir: &Path) -> anyhow::Result<()> {
        let mut h = Headless::open(dir)?;
        let rows = h.rows();
        anyhow::ensure!(rows > 0, "the benchmark needs at least one article");
        println!("{rows} articles");
        let model = h.model.clone();
        let mut times = Vec::new();
        // j through the first 600 rows: each moves, marks read, scrolls and repaints.
        for _ in 0..600.min(rows) {
            h.cx.update(|cx| model.update(cx, |m, cx| m.move_by(1, cx)));
            h.cx.run_until_parked();
            times.push(h.frame());
        }
        report("j, one row per frame", &mut times);
        for _ in 0..40 {
            h.cx.update(|cx| model.update(cx, |m, cx| m.select_last(cx)));
            h.cx.run_until_parked();
            times.push(h.frame());
            h.cx.update(|cx| model.update(cx, |m, cx| m.select_first(cx)));
            h.cx.run_until_parked();
            times.push(h.frame());
        }
        report("G and gg, alternating", &mut times);
        h.cx.update(|cx| {
            model.update(cx, |m, cx| {
                m.set_search(format!("rssterm benchmark marker {}", repo::now()), cx)
            });
        });
        h.wait_for_rows(0)?;
        let start = Instant::now();
        h.cx.update(|cx| model.update(cx, |m, cx| m.set_search(String::new(), cx)));
        h.wait_for_rows(rows)?;
        println!(
            "reload of the whole list (background, then applied): {:?}",
            start.elapsed()
        );
        Ok(())
    }

    fn report(what: &str, times: &mut Vec<Duration>) {
        times.sort();
        let at = |q: f64| times[((times.len() as f64 - 1.) * q) as usize];
        println!(
            "{what}: {} frames, median {:.2} ms, p99 {:.2} ms, worst {:.2} ms (budget at 144 Hz: 6.94 ms)",
            times.len(),
            at(0.5).as_secs_f64() * 1e3,
            at(0.99).as_secs_f64() * 1e3,
            times.last().unwrap().as_secs_f64() * 1e3,
        );
        times.clear();
    }
}
