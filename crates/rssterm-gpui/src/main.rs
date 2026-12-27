//! The native rssterm application.

fn main() {
    let demo = match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => false,
        [flag] if flag == "--demo" => true,
        [flag] if matches!(flag.as_str(), "-h" | "--help") => {
            println!("Usage: rssterm [--demo]");
            return;
        }
        _ => {
            eprintln!("Usage: rssterm [--demo]");
            std::process::exit(2);
        }
    };
    gpui_platform::application()
        .with_assets(rss_ui::assets::Assets)
        .run(move |cx| {
            if let Err(error) = rss_ui::run(demo, cx) {
                eprintln!("rssterm: {error:#}");
                cx.quit();
            }
        });
}
