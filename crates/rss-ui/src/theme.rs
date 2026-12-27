//! rssterm's look: xxplorer's Dark scheme with the Red accent and the Red background tint
//! (plan-gpui.md §6.1).

use blackbird::theme::Palette;
use blackbird::{Accent, Scheme};
use gpui::{Hsla, Rgba};
use serde::{Deserialize, Serialize};

/// xxplorer's "Red" accent preset (`settings_pane.rs` `PRESETS`).
pub const RED: [u8; 3] = [0xe5, 0x48, 0x4d];
/// The background tint's hue: red.
pub const TINT_HUE: f32 = 0.;

/// The palette rssterm paints with: Dark, Red accent, Red background.
pub fn palette() -> Palette {
    with_tint(
        Palette::new(Scheme::MkitDark, Accent::Red).with_accent(RED),
        Some(TINT_HUE),
    )
}

const APPEARANCE_KEY: &str = "gpuiAppearance";

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Background {
    Theme,
    Neutral,
    #[default]
    Red,
    Blue,
    Violet,
    Green,
    Teal,
    Brown,
}

impl Background {
    pub const OPTIONS: [(Self, &'static str); 8] = [
        (Self::Theme, "Theme’s own"),
        (Self::Neutral, "Neutral"),
        (Self::Red, "Red"),
        (Self::Blue, "Blue"),
        (Self::Violet, "Violet"),
        (Self::Green, "Green"),
        (Self::Teal, "Teal"),
        (Self::Brown, "Brown"),
    ];

    fn apply(self, palette: Palette) -> Palette {
        let hue = match self {
            Self::Theme => return palette,
            Self::Neutral => None,
            Self::Red => Some(TINT_HUE),
            Self::Blue => Some(220.),
            Self::Violet => Some(270.),
            Self::Green => Some(130.),
            Self::Teal => Some(175.),
            Self::Brown => Some(30.),
        };
        with_tint(palette, hue)
    }
}

#[derive(Deserialize, Serialize)]
struct StoredAppearance(String, [u8; 3], i64, #[serde(default)] Background);

#[derive(Clone, Copy)]
pub struct Appearance {
    pub choice: blackbird::theme::Choice,
    pub accent: [u8; 3],
    pub scale: i64,
    pub background: Background,
}

impl gpui::Global for Appearance {}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            choice: blackbird::theme::Choice::Dark,
            accent: RED,
            scale: 100,
            background: Background::default(),
        }
    }
}

impl Appearance {
    pub fn with_theme(token: &str) -> Option<Self> {
        Some(Self {
            choice: blackbird::theme::Choice::from_token(token)?,
            ..Self::default()
        })
    }

    pub fn load(conn: &rusqlite::Connection) -> rss_core::error::Result<Self> {
        let defaults = Self::default();
        Ok(rss_core::db::repo::get_ui_state(conn, APPEARANCE_KEY)?
            .and_then(|raw| serde_json::from_str::<StoredAppearance>(&raw).ok())
            .map_or(
                defaults,
                |StoredAppearance(choice, accent, scale, background)| Self {
                    choice: blackbird::theme::Choice::from_token(&choice)
                        .unwrap_or(defaults.choice),
                    accent,
                    scale: scale.clamp(80, 160),
                    background,
                },
            ))
    }

    pub fn save(self, conn: &rusqlite::Connection) -> rss_core::error::Result<()> {
        let data = serde_json::to_string(&StoredAppearance(
            self.choice.token().into(),
            self.accent,
            self.scale,
            self.background,
        ))
        .map_err(|error| rss_core::error::AppError::Other(error.to_string()))?;
        rss_core::db::repo::set_ui_state(conn, APPEARANCE_KEY, &data)
    }

    pub fn apply(self, desktop: gpui::WindowAppearance, cx: &mut gpui::App) {
        let scheme = self.choice.scheme(desktop);
        let mut palette = Palette::new(scheme, Accent::Red);
        if scheme != Scheme::HighContrast {
            palette = palette.with_accent(self.accent);
        }
        blackbird::scale::set(self.scale as f32 / 100.);
        blackbird::theme::apply(self.background.apply(palette), cx);
        cx.set_global(self);
        cx.refresh_windows();
    }
}

/// The selected row while the list has the keyboard: the accent at 14 % rather than 10 %.
pub fn focused_tint(p: &Palette) -> Rgba {
    Rgba {
        a: 0.14,
        ..p.accent
    }
}

// xxplorer's background tint. blackbird gains `Palette::with_tint` on xcalibur's `rssterm-g0`
// branch (5a70e09); until that reaches xcalibur's main, which this repo pins, here is the same
// maths. Delete this half of the file when the pin moves past it.

/// How dark a tinted background goes: this share of the theme's own brightness.
const TINT_DEPTH: f32 = 0.45;
/// How far a tint leans toward its hue: the leading channel at most this share above grey...
const TINT_SHARE: f32 = 0.25;
/// ...and never more than 2 levels of 255, so it is barely there even on a border.
const TINT_MOST: f32 = 2. / 255.;

/// `colour` at `depth` of its brightness, as plain grey (`hue` None) or leaned toward `hue`
/// degrees by a hair.
fn tinted(colour: Rgba, hue: Option<f32>, depth: f32) -> Rgba {
    let grey = (colour.r + colour.g + colour.b) / 3. * depth;
    let Some(hue) = hue else {
        return Rgba {
            r: grey,
            g: grey,
            b: grey,
            a: colour.a,
        };
    };
    let pure = Rgba::from(Hsla {
        h: hue / 360.,
        s: 1.,
        l: 0.5,
        a: 1.,
    });
    let mean = (pure.r + pure.g + pure.b) / 3.;
    // A pure primary sits 2/3 above the mean: scaled so that one reaches the amount.
    let amount = (TINT_SHARE * grey).min(TINT_MOST) * 1.5;
    let lean = |part: f32| (grey + amount * (part - mean)).clamp(0., 1.);
    Rgba {
        r: lean(pure.r),
        g: lean(pure.g),
        b: lean(pure.b),
        a: colour.a,
    }
}

/// The dark themes' backgrounds darker and leaning toward `hue`, and their borders leaning
/// with it. Light and high-contrast themes, text, the accent and the selected fill keep theirs.
pub fn with_tint(mut p: Palette, hue: Option<f32>) -> Palette {
    if !p.dark || p.scheme == Scheme::HighContrast {
        return p;
    }
    for colour in [
        &mut p.bg_canvas,
        &mut p.bg_app,
        &mut p.bg_row_alt,
        &mut p.bg_panel,
        &mut p.bg_chrome,
        &mut p.bg_elevated,
        &mut p.bg_control,
        &mut p.bg_control_active,
        &mut p.bg_track,
        &mut p.bg_track_dim,
        &mut p.bg_sidebar,
        &mut p.bg_toolbar,
    ] {
        *colour = tinted(*colour, hue, TINT_DEPTH);
    }
    for colour in [
        &mut p.border_default,
        &mut p.border_control,
        &mut p.border_subtle,
        &mut p.border_row,
        &mut p.border_row_dim,
        &mut p.border_window,
    ] {
        *colour = tinted(*colour, hue, 1.);
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn byte(c: Rgba) -> [u8; 3] {
        [c.r, c.g, c.b].map(|part| (part * 255.).round() as u8)
    }

    #[test]
    fn dark_with_red_matches_the_mockup() {
        let p = palette();
        // design/rssterm-dark.html's CSS variables.
        assert_eq!(byte(p.bg_sidebar), [5, 3, 3]);
        assert_eq!(byte(p.bg_canvas), [5, 3, 3]);
        assert_eq!(byte(p.bg_panel), [12, 9, 9]);
        assert_eq!(byte(p.bg_control), [18, 15, 15]);
        assert_eq!(byte(p.bg_control_active), [23, 20, 20]);
        assert_eq!(byte(p.border_default), [47, 44, 44]);
        assert_eq!(byte(p.border_subtle), [43, 40, 40]);
        assert_eq!(byte(p.accent), RED);
        assert_eq!(byte(p.text_primary), [0xfa, 0xfa, 0xfa]);
        // Not tinted.
        assert_eq!(byte(p.bg_control_selected), [0x3a, 0x3a, 0x3a]);
    }

    #[test]
    fn light_themes_ignore_the_tint() {
        let light = Palette::new(Scheme::MkitLight, Accent::Red);
        assert_eq!(with_tint(light, Some(TINT_HUE)), light);
    }

    #[test]
    fn restores_appearance_saved_before_background_choices() {
        let db = rss_core::db::Db::open_in_memory().unwrap();
        db.with(|conn| {
            rss_core::db::repo::set_ui_state(
                conn,
                APPEARANCE_KEY,
                r#"["macos-dark",[1,2,3],125]"#,
            )?;
            let restored = Appearance::load(conn)?;
            assert_eq!(restored.choice, blackbird::theme::Choice::MacDark);
            assert_eq!(restored.accent, [1, 2, 3]);
            assert_eq!(restored.scale, 125);
            assert_eq!(restored.background, Background::Red);

            Appearance {
                background: Background::Violet,
                ..restored
            }
            .save(conn)?;
            let restored = Appearance::load(conn)?;
            assert_eq!(restored.accent, [1, 2, 3]);
            assert_eq!(restored.background, Background::Violet);
            Ok(())
        })
        .unwrap();
    }
}
