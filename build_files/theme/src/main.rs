//! Writes the Sterenn OS default COSMIC themes (dark and light), frosted
//! glass on, to $XDG_CONFIG_HOME/cosmic. The image ships them as system
//! defaults in /usr/share/cosmic.
//!
//! COSMIC apps read the computed theme, not the builder COSMIC Settings
//! edits, so both are generated here with the same code as COSMIC Settings.
//! The colors come from the logo and the wallpaper: a blue accent, a deep
//! night blue for windows. The window hint is left unset so that it follows
//! the accent, also one the user picks later.

use cosmic_config::{ConfigSet, CosmicConfigEntry};
use cosmic_theme::palette::{Srgb, Srgba};
use cosmic_theme::{AlphaMap, BlurStrength, Theme, ThemeBuilder};

/// Dark theme accent: the middle band of the logo mark (#4f8dff).
const ACCENT_DARK: Srgb<u8> = Srgb::new(0x4f, 0x8d, 0xff);
/// Dark theme accent that accounts may still hold as a copy: only to tell
/// it from a choice of their own (main, "accent-3a9dff")
const ACCENT_DARK_3A9DFF: Srgb<u8> = Srgb::new(0x3a, 0x9d, 0xff);
/// Light theme accent: the deep blue of the logo's bottom band (#1d47c4), dark
/// enough to stay readable on light surfaces.
const ACCENT_LIGHT: Srgb<u8> = Srgb::new(0x1d, 0x47, 0xc4);

/// Links and other accent-colored text of the dark theme: a lighter accent,
/// about 6.3:1 on the frosted glass over the default wallpaper (4.2:1 for the
/// accent itself). The builder has no setting for it, so an account that
/// changes its appearance gets the accent back until it picks the
/// "Sterenn Dark" constellation again.
const ACCENT_TEXT_DARK: Srgb<u8> = Srgb::new(0x8a, 0xb4, 0xff);

/// Warnings of the dark theme: the amber of COSMIC's palette. Its own warning
/// color (#ffa37d) is nearly its error color (#ffa09a): a word or a mark in
/// one could be taken for the other, by anyone.
const WARNING_DARK: Srgb<u8> = Srgb::new(0xff, 0xad, 0x00);
/// Warnings of the light theme: a dark amber. COSMIC's (#792c00) and its
/// error color (#890418) are the same for someone who does not see green.
const WARNING_LIGHT: Srgb<u8> = Srgb::new(0x8a, 0x4b, 0x00);

/// Window background, dark theme: night blue at the lightness of COSMIC's
/// default dark gray (oklch 0.225 0.03, hue of the accent).
const BG_DARK: Srgb<u8> = Srgb::new(0x14, 0x1c, 0x2a);
/// Window background, light theme: a cool, barely blue gray at the lightness
/// of COSMIC's default light gray (oklch 0.88 0.012).
const BG_LIGHT: Srgb<u8> = Srgb::new(0xd3, 0xd8, 0xe0);
/// Tint of buttons and other controls (oklch chroma 0.03, hue of the accent,
/// COSMIC only keeps its hue and chroma).
const NEUTRAL_TINT: Srgb<u8> = Srgb::new(0x5a, 0x64, 0x75);

fn colors(builder: ThemeBuilder, accent: Srgb<u8>, bg: Srgb<u8>) -> ThemeBuilder {
    let bg: Srgb = bg.into_format();
    builder
        .accent(accent.into_format())
        .bg_color(Srgba::new(bg.red, bg.green, bg.blue, 1.0))
        .neutral_tint(NEUTRAL_TINT.into_format())
}

/// The same switches as "Frosted glass" in COSMIC's first-run assistant.
fn frosted(mut builder: ThemeBuilder) -> ThemeBuilder {
    builder.frosted_windows = true;
    builder.frosted_system_interface = true;
    builder.frosted_panel = true;
    builder.frosted_applets = true;
    builder
}

/// Frosted glass settings of COSMIC Settings (Appearance > Frosted glass).
///
/// With COSMIC's defaults (Thickness Medium, Glass opacity 0.5) the blur
/// erases the thin arcs of the default wallpaper and the surface looks
/// plain, not like glass. So:
/// - "Thickness" Low: the arcs stay visible as soft lines behind windows,
///   the panel and the dock.
/// - "Glass opacity" 0.2 in the dark theme (surfaces about 45 % opaque),
///   1.0 in the light theme (about 91 %, the most COSMIC allows): thinner,
///   it turns mid-blue over the wallpaper and colored text falls below 4.5:1.
///
/// The panel and the dock use the theme's background: the same glass.
const THICKNESS: BlurStrength = BlurStrength::Low;
const GLASS_OPACITY_DARK: f32 = 0.2;
const GLASS_OPACITY_LIGHT: f32 = 1.0;

/// Frosted glass of earlier images: (thickness, glass opacity)
const GLASS_0_8: (BlurStrength, f32) = (BlurStrength::High, 0.8);
const GLASS_0_65: (BlurStrength, f32) = (BlurStrength::High, 0.65);

/// The alpha map COSMIC Settings writes for a "Glass opacity" value (same
/// formula as cosmic-settings 1.11.0 and 1.12.0, appearance/mod.rs,
/// Message::Glass).
fn glass_alpha_map(glass: f32) -> AlphaMap {
    let alpha_map = AlphaMap::default();
    let offset = (glass - 0.5) / 0.5
        * if glass < 0.5 {
            alpha_map.extremely_high_2
        } else {
            1.0 - alpha_map.extremely_low
        };
    alpha_map.offset(offset)
}

fn frosted_glass(mut builder: ThemeBuilder, thickness: BlurStrength, glass: f32) -> ThemeBuilder {
    builder.frosted = thickness;
    builder.alpha_map = glass_alpha_map(glass);
    builder
}

/// The Sterenn OS dark and light themes with the given dark accent and
/// frosted glass (thickness, glass opacity of the dark theme, of the light
/// theme).
fn sterenn(
    accent_dark: Srgb<u8>,
    thickness: BlurStrength,
    glass_dark: f32,
    glass_light: f32,
) -> [ThemeBuilder; 2] {
    [
        frosted_glass(
            colors(frosted(ThemeBuilder::dark()), accent_dark, BG_DARK),
            thickness,
            glass_dark,
        )
        .icon_theme(ICON_THEME),
        frosted_glass(
            colors(frosted(ThemeBuilder::light()), ACCENT_LIGHT, BG_LIGHT),
            thickness,
            glass_light,
        )
        .icon_theme(ICON_THEME),
    ]
}

/// The Sterenn OS themes of this image, dark then light
fn current() -> [ThemeBuilder; 2] {
    let [dark, light] = salmon_warnings();
    [
        dark.warning(WARNING_DARK.into_format()),
        light.warning(WARNING_LIGHT.into_format()),
    ]
}

/// The same with the warnings in COSMIC's own colors, as in earlier images
fn salmon_warnings() -> [ThemeBuilder; 2] {
    let [dark, light] = sterenn(
        ACCENT_DARK,
        THICKNESS,
        GLASS_OPACITY_DARK,
        GLASS_OPACITY_LIGHT,
    );
    [named(dark, NAME_DARK), named(light, NAME_LIGHT)]
}

/// The computed theme of a Sterenn OS builder, with the dark theme's link
/// color
fn computed(builder: &ThemeBuilder) -> Theme {
    let mut theme = builder.clone().build();
    if theme.is_dark {
        let text: Srgb = ACCENT_TEXT_DARK.into_format();
        theme.accent_text = Some(Srgba::new(text.red, text.green, text.blue, 1.0));
    }
    theme
}

/// The icon theme, part of the theme since COSMIC 1.12 (libcosmic 4c853eb,
/// COSMIC 1.11 read it from com.system76.CosmicTk, still shipped in
/// system_files for older accounts).
const ICON_THEME: &str = "sterenn";

/// The names COSMIC Settings shows for the default themes (Appearance), and
/// the constellations (theme bundles) that hold them. The same in every
/// language.
const NAME_DARK: &str = "Sterenn Dark";
const NAME_LIGHT: &str = "Sterenn Light";
const SLUG_DARK: &str = "sterenn-dark";
const SLUG_LIGHT: &str = "sterenn-light";

fn named(mut builder: ThemeBuilder, name: &str) -> ThemeBuilder {
    builder.palette.as_mut().name = name.to_owned();
    builder
}

/// The constellations (COSMIC theme bundles) "Sterenn Dark" and "Sterenn
/// Light", in the form that COSMIC Settings lists as the system's own
/// themes (the same as System76's, pop-os/cosmic-theme-bundles): a preset
/// ("base") of the theme and of its builder, and a package id. Their
/// wallpaper (the Background part) is a copy of our per-theme default,
/// added by build_files/10-system-files.sh.
///
/// They hold exactly the default themes: COSMIC Settings compares the live
/// theme with them, and would otherwise save the default as an extra theme.
/// The frosted glass settings are not part of a constellation: COSMIC keeps
/// them when another one is picked.
fn bundles(dark: &ThemeBuilder, light: &ThemeBuilder) {
    for (slug, builder) in [(SLUG_DARK, dark), (SLUG_LIGHT, light)] {
        let id = format!("com.system76.CosmicThemeBundle.{slug}");
        let config = |part: &str, version| {
            cosmic_config::Config::new(&format!("{id}.{part}"), version).expect("bundle config")
        };
        config("Theme", Theme::VERSION)
            .set("base", computed(builder))
            .expect("write bundle theme");
        config("Builder", ThemeBuilder::VERSION)
            .set("base", builder)
            .expect("write bundle builder");
        let package = config("Package", 1);
        package
            .set("package_id", &id)
            .expect("write bundle package id");
        package
            .set("version", "1.0.0")
            .expect("write bundle package version");
    }
}

/// Writes a dark and a light theme (builder and computed theme).
fn write(dark: ThemeBuilder, light: ThemeBuilder) {
    let themes = [dark.clone().build(), light.clone().build()];
    write_themes(&dark, &light, themes);
}

fn write_themes(dark: &ThemeBuilder, light: &ThemeBuilder, [dark_theme, light_theme]: [Theme; 2]) {
    dark.write_entry(&ThemeBuilder::dark_config().expect("dark builder config"))
        .expect("write dark builder");
    dark_theme
        .write_entry(&Theme::dark_config().expect("dark theme config"))
        .expect("write dark theme");

    light
        .write_entry(&ThemeBuilder::light_config().expect("light builder config"))
        .expect("write light builder");
    light_theme
        .write_entry(&Theme::light_config().expect("light theme config"))
        .expect("write light theme");
}

/// Without an argument: the Sterenn OS themes. With "stock", "frosted",
/// "glass-0.8", "glass-0.65", "accent-3a9dff" or "warning-ffa37d": themes
/// from earlier images, which accounts may still hold as a copy (COSMIC's own
/// default, written by the first-run assistant, the same with frosted glass,
/// the default before the blue colors, the blue themes with earlier frosted
/// glass settings, the short-lived cyan accent, and COSMIC's color for the
/// warnings). They go into
/// /usr/share/sterenn/previous-defaults.list, so that
/// sterenn-migrate-defaults can tell them from a user's own choice.
fn main() {
    match std::env::args().nth(1).as_deref() {
        None => {
            let [dark, light] = current();
            write_themes(&dark, &light, [computed(&dark), computed(&light)]);
            bundles(&dark, &light);
        }
        Some("warning-ffa37d") => {
            let [dark, light] = salmon_warnings();
            write_themes(&dark, &light, [computed(&dark), computed(&light)]);
        }
        Some("accent-3a9dff") => write_pair(sterenn(
            ACCENT_DARK_3A9DFF,
            THICKNESS,
            GLASS_OPACITY_DARK,
            GLASS_OPACITY_LIGHT,
        )),
        Some("glass-0.8") => {
            write_pair(sterenn(ACCENT_DARK, GLASS_0_8.0, GLASS_0_8.1, GLASS_0_8.1))
        }
        Some("glass-0.65") => write_pair(sterenn(
            ACCENT_DARK,
            GLASS_0_65.0,
            GLASS_0_65.1,
            GLASS_0_65.1,
        )),
        Some("stock") => write(ThemeBuilder::dark(), ThemeBuilder::light()),
        Some("frosted") => write(
            frosted(ThemeBuilder::dark()),
            frosted(ThemeBuilder::light()),
        ),
        Some(other) => panic!("unknown theme variant {other}"),
    }
}

fn write_pair([dark, light]: [ThemeBuilder; 2]) {
    write(dark, light);
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic_theme::palette::{Clamp, FromColor, LinSrgb, Oklab, Srgba};

    /// WCAG 2.1 contrast ratio of two colors (their alpha left out)
    fn contrast(a: Srgba, b: Srgba) -> f32 {
        let luminance = |c: Srgba| {
            let linear = |v: f32| {
                if v <= 0.040_45 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(c.red) + 0.7152 * linear(c.green) + 0.0722 * linear(c.blue)
        };
        let (l1, l2) = (luminance(a), luminance(b));
        (l1.max(l2) + 0.05) / (l1.min(l2) + 0.05)
    }

    fn rgb(c: Srgba) -> Srgb<u8> {
        Srgb::new(c.red, c.green, c.blue).into_format()
    }

    fn themes() -> [Theme; 2] {
        current().map(|builder| computed(&builder))
    }

    /// How far apart two colors look (Oklab): 0.02 is just seen side by side
    fn apart(a: Srgba, b: Srgba) -> f32 {
        let [a, b] = [a, b].map(|c| Oklab::from_color(c.color));
        ((a.l - b.l).powi(2) + (a.a - b.a).powi(2) + (a.b - b.b).powi(2)).sqrt()
    }

    /// The color as someone who does not see green sees it (deuteranopia,
    /// Machado, Oliveira and Fernandes 2009, on linear light)
    fn without_green(color: Srgba) -> Srgba {
        let linear = color.color.into_linear();
        let (r, g, b) = (linear.red, linear.green, linear.blue);
        let seen = LinSrgb::new(
            0.367_322 * r + 0.860_646 * g - 0.227_968 * b,
            0.280_085 * r + 0.672_501 * g + 0.047_413 * b,
            -0.011_820 * r + 0.042_940 * g + 0.968_881 * b,
        );
        Srgba::from(Srgb::from_linear(seen.clamp()))
    }

    /// What asks for something, what failed and what went well are told
    /// apart by their color too (their marks and words say it as well)
    #[test]
    fn states_look_different() {
        for (theme, least) in themes().iter().zip([0.1, 0.1]) {
            let colors = [
                theme.warning_color(),
                theme.destructive_color(),
                theme.success_color(),
            ];
            for (a, b) in [(0, 1), (0, 2), (1, 2)] {
                let far = apart(colors[a], colors[b]);
                assert!(far >= least, "{}: {a} and {b}: {far:.3}", theme.name);
            }
            // (what failed and what went well have marks that differ)
            let [warning, error, _] = colors.map(without_green);
            let far = apart(warning, error);
            assert!(far >= 0.07, "{}, without green: {far:.3}", theme.name);
        }
    }

    #[test]
    fn glass_opacity_like_cosmic_settings() {
        // COSMIC Settings' default glass opacity (0.5) changes nothing
        assert_eq!(glass_alpha_map(0.5), AlphaMap::default());
        // More glass opacity, more opaque surfaces: thinner than COSMIC's
        // default in the dark theme, thicker in the light one
        let alpha = |glass| glass_alpha_map(glass).blurred_alpha(THICKNESS);
        assert!(alpha(GLASS_OPACITY_DARK) > 0.0);
        assert!(alpha(GLASS_OPACITY_DARK) < alpha(0.5));
        assert!(alpha(GLASS_OPACITY_LIGHT) > alpha(0.5));
        assert!(alpha(GLASS_OPACITY_LIGHT) < 1.0);
    }

    #[test]
    fn the_sterenn_themes() {
        let [dark, light] = themes();
        assert!(dark.is_dark && !light.is_dark);
        assert_eq!(
            (dark.name.as_str(), light.name.as_str()),
            (NAME_DARK, NAME_LIGHT)
        );
        assert_eq!(rgb(dark.accent_color()), ACCENT_DARK);
        assert_eq!(rgb(light.accent_color()), ACCENT_LIGHT);
        // Only the dark theme's links are lighter, the light theme keeps
        // what COSMIC derives
        assert_eq!(rgb(dark.accent_text_color()), ACCENT_TEXT_DARK);
        assert_eq!(rgb(dark.warning_color()), WARNING_DARK);
        assert_eq!(rgb(light.warning_color()), WARNING_LIGHT);
        let [_, light_builder] = current();
        assert_eq!(light.accent_text, light_builder.build().accent_text);
        for theme in [&dark, &light] {
            assert_eq!(theme.icon_theme, ICON_THEME);
            assert_eq!(theme.frosted, THICKNESS);
            assert!(theme.frosted_windows && theme.frosted_panel);
            // The window hint follows the accent
            assert_eq!(theme.window_hint, None);
        }
    }

    /// Text stays readable on the themes' surfaces (WCAG AA: 4.5 for text,
    /// 3 for the accent color used as text, as COSMIC does for links and
    /// selected items)
    #[test]
    fn readable_text() {
        for theme in themes() {
            let name = &theme.name;
            // Captions: the text's color at 80 % (style::dim_caption)
            let dimmed = |text: Srgba, surface: Srgba| {
                let mixed = |text: f32, surface: f32| 0.8 * text + 0.2 * surface;
                Srgba::new(
                    mixed(text.red, surface.red),
                    mixed(text.green, surface.green),
                    mixed(text.blue, surface.blue),
                    1.0,
                )
            };
            let card = theme.primary(false).base;
            for (what, text, surface, minimum) in [
                (
                    "captions on windows",
                    dimmed(theme.on_bg_color(), theme.bg_color()),
                    theme.bg_color(),
                    4.5,
                ),
                (
                    "captions on cards",
                    dimmed(theme.on_bg_color(), card),
                    card,
                    4.5,
                ),
                (
                    "text on windows",
                    theme.on_bg_color(),
                    theme.bg_color(),
                    4.5,
                ),
                (
                    "text on cards",
                    theme.primary(false).on,
                    theme.primary(false).base,
                    4.5,
                ),
                (
                    "text on accent buttons",
                    theme.on_accent_color(),
                    theme.accent_color(),
                    4.5,
                ),
                (
                    "warnings on windows",
                    theme.warning_text_color(),
                    theme.bg_color(),
                    4.5,
                ),
                (
                    "accent text on windows",
                    theme.accent_text_color(),
                    theme.bg_color(),
                    3.0,
                ),
            ] {
                let ratio = contrast(text, surface);
                assert!(ratio >= minimum, "{name}: {what}: {ratio:.2} < {minimum}");
            }
        }
    }
}
