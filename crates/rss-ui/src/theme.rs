//! rssterm's look: xxplorer's Dark scheme with the Red accent and the Red background tint
//! (plan-gpui.md §6.1).

use blackbird::theme::Palette;
use blackbird::{Accent, Scheme};
use gpui::{Hsla, Rgba};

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
}
