//! Numbers and times as the list and status bar show them. Same rules as the Tauri app's
//! `src/lib/time.ts`, so the two agree while both exist.

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
const WEEK: i64 = 7 * DAY;
const MONTH: i64 = 30 * DAY;
const YEAR: i64 = 365 * DAY;

/// Compact relative time: `now`, `18m`, `2h`, `1d`, `3w`, `5mo`, `2y`; `—` when unknown.
///
/// Times in the future (clock skew, scheduled posts) read as `now`.
pub fn relative(unix: Option<i64>, now: i64) -> String {
    let Some(unix) = unix else {
        return "—".into();
    };
    let diff = now - unix;
    match diff {
        d if d < MINUTE => "now".into(),
        d if d < HOUR => format!("{}m", d / MINUTE),
        d if d < DAY => format!("{}h", d / HOUR),
        d if d < WEEK => format!("{}d", d / DAY),
        d if d < MONTH => format!("{}w", d / WEEK),
        d if d < YEAR => format!("{}mo", d / MONTH),
        d => format!("{}y", d / YEAR),
    }
}

/// `synced 4m ago`, `synced just now`, `never synced`.
pub fn synced(unix: Option<i64>, now: i64) -> String {
    match unix {
        None => "never synced".into(),
        Some(_) => match relative(unix, now).as_str() {
            "now" => "synced just now".into(),
            rel => format!("synced {rel} ago"),
        },
    }
}

/// `1,747`.
pub fn count(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if n < 0 {
        out.push('-');
    }
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub fn now() -> i64 {
    rss_core::db::repo::now()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_times_match_the_tauri_app() {
        let now = 1_000_000_000;
        let cases = [
            (None, "—"),
            (Some(now + 300), "now"),
            (Some(now - 59), "now"),
            (Some(now - 60), "1m"),
            (Some(now - 18 * MINUTE), "18m"),
            (Some(now - 2 * HOUR), "2h"),
            (Some(now - DAY), "1d"),
            (Some(now - 2 * WEEK), "2w"),
            (Some(now - 5 * MONTH), "5mo"),
            (Some(now - 2 * YEAR), "2y"),
        ];
        for (at, want) in cases {
            assert_eq!(relative(at, now), want, "{at:?}");
        }
        assert_eq!(synced(None, now), "never synced");
        assert_eq!(synced(Some(now - 5), now), "synced just now");
        assert_eq!(synced(Some(now - 120), now), "synced 2m ago");
    }

    #[test]
    fn counts_get_thousands_separators() {
        for (n, want) in [
            (0, "0"),
            (999, "999"),
            (1747, "1,747"),
            (1_000_000, "1,000,000"),
        ] {
            assert_eq!(count(n), want);
        }
    }
}
