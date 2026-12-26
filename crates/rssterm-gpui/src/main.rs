//! rssterm on GPUI (plan-gpui.md). Until the cutover (G6) this sits beside the Tauri app and
//! reads the same database.

fn main() {
    gpui_platform::application()
        .with_assets(rss_ui::assets::Assets)
        .run(|cx| {
            if let Err(error) = rss_ui::run(cx) {
                eprintln!("rssterm: {error:#}");
                cx.quit();
            }
        });
}
