use gpui::{App, Bounds, Pixels, WindowBounds, point, px, size};
use rss_core::db::repo;

const KEY: &str = "gpuiWindowBounds";

pub(crate) fn load(conn: &rusqlite::Connection, cx: &App) -> Option<WindowBounds> {
    let raw = repo::get_ui_state(conn, KEY).ok()??;
    let ([x, y, width, height], mode) = serde_json::from_str::<([f32; 4], u8)>(&raw).ok()?;
    if ![x, y, width, height].into_iter().all(f32::is_finite) || width < 700. || height < 600. {
        return None;
    }
    let saved = Bounds::new(point(px(x), px(y)), size(px(width), px(height)));
    // Wayland can report no screens until the first window, and a previously
    // saved screen can disappear. Keep the size in either case.
    let bounds = if cx
        .displays()
        .iter()
        .any(|display| display.bounds().intersects(&saved))
    {
        saved
    } else {
        Bounds::centered(None, saved.size, cx)
    };
    Some(match mode {
        1 => WindowBounds::Maximized(bounds),
        2 => WindowBounds::Fullscreen(bounds),
        _ => WindowBounds::Windowed(bounds),
    })
}

pub(crate) fn save(
    conn: &rusqlite::Connection,
    bounds: WindowBounds,
) -> rss_core::error::Result<()> {
    let mode = match bounds {
        WindowBounds::Windowed(_) => 0,
        WindowBounds::Maximized(_) => 1,
        WindowBounds::Fullscreen(_) => 2,
    };
    let Bounds { origin, size }: Bounds<Pixels> = bounds.get_bounds();
    let values: [f32; 4] = [
        origin.x.into(),
        origin.y.into(),
        size.width.into(),
        size.height.into(),
    ];
    let data = serde_json::to_string(&(values, mode))
        .map_err(|e| rss_core::error::AppError::Other(e.to_string()))?;
    repo::set_ui_state(conn, KEY, &data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn keeps_the_saved_size_when_the_screen_is_gone(cx: &mut gpui::TestAppContext) {
        let db = rss_core::db::Db::open_in_memory().unwrap();
        let saved = Bounds::new(point(px(-100_000.), px(0.)), size(px(760.), px(860.)));
        db.with(|conn| save(conn, WindowBounds::Windowed(saved)))
            .unwrap();
        cx.update(|cx| {
            let restored = db
                .with(|conn| Ok(load(conn, cx)))
                .unwrap()
                .unwrap()
                .get_bounds();
            assert_eq!(restored.size, saved.size);
            assert_ne!(restored.origin, saved.origin);
        });
    }
}
