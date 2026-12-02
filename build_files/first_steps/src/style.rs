// The text styles of Sterenn OS's apps (the tours, Tools, Parental
// controls), so that their rows look alike: a row's title in semibold and
// its caption dimmed, as in COSMIC Settings. Also their symbols, looked up
// in the icon theme once.

use cosmic::iced::Color;
use cosmic::iced::core::text::Wrapping;
use cosmic::widget::{self, button, text};
use cosmic::{Apply, theme};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Mutex;

/// A symbol of the icon theme, looked up once per name and size (0: the
/// theme's usual size). COSMIC looks a name up again each time a page is
/// built otherwise, and a name the theme lacks (found under a shorter one,
/// or not at all) is searched for again through every folder of every
/// theme each time, after five seconds: tens of milliseconds for a page.
/// The handle finds the symbol again if the icon theme changes.
pub fn symbol_handle(name: &'static str, size: u16) -> widget::icon::Handle {
    static HANDLES: Mutex<BTreeMap<(&str, u16), widget::icon::Handle>> =
        Mutex::new(BTreeMap::new());
    let look_up = || {
        let named = widget::icon::from_name(name);
        if size == 0 { named } else { named.size(size) }.handle()
    };
    match HANDLES.lock() {
        Ok(mut handles) => handles.entry((name, size)).or_insert_with(look_up).clone(),
        Err(_) => look_up(),
    }
}

/// A symbol of the icon theme at a size (symbol_handle)
pub fn symbol(name: &'static str, size: u16) -> widget::icon::Icon {
    widget::icon(symbol_handle(name, size)).size(size)
}

/// A row's title
pub fn row_title<'a>(title: impl Into<Cow<'a, str>> + 'a) -> widget::Text<'a, cosmic::Theme> {
    text::heading(title)
}

/// A row's caption, dimmed under its title
pub fn dim_caption<'a>(caption: impl Into<Cow<'a, str>> + 'a) -> widget::Text<'a, cosmic::Theme> {
    text::caption(caption).class(theme::Text::Custom(dimmed))
}

/// A few words next to a name, at the size of the text and dimmed
pub fn dim_text<'a>(words: impl Into<Cow<'a, str>> + 'a) -> widget::Text<'a, cosmic::Theme> {
    text::body(words).class(theme::Text::Custom(dimmed))
}

fn dimmed(theme: &cosmic::Theme) -> cosmic::iced::widget::text::Style {
    let mut color = theme.cosmic().on_bg_color();
    color.alpha = 0.72;
    cosmic::iced::widget::text::Style {
        color: Some(color.into()),
        ..Default::default()
    }
}

/// A picture's name from its file, for screen readers:
/// "sterenn-shooting-star.jpg" -> "shooting star"
pub fn image_name(path: &std::path::Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy())
        .unwrap_or_default()
        .trim_start_matches("sterenn-")
        // a release wallpaper's Fedora release (sterenn-45-polaris)
        .trim_start_matches(|c: char| c.is_ascii_digit() || c == '-')
        .replace(['-', '_'], " ")
}

/// A keyboard key: its name in a small rounded box (the tour's tips, the
/// shortcuts sheet, the quick menu)
pub fn keycap<'a, M: 'a>(name: &'a str) -> cosmic::Element<'a, M> {
    use cosmic::Apply;
    text::caption(name)
        .apply(widget::container)
        .padding([1, 6])
        .class(theme::Container::custom(|theme| {
            let cosmic = theme.cosmic();
            let mut background = cosmic.on_bg_color();
            background.alpha = 0.1;
            let mut border = cosmic.on_bg_color();
            border.alpha = 0.35;
            cosmic::iced::widget::container::Style {
                background: Some(cosmic::iced::Color::from(background).into()),
                border: cosmic::iced::Border {
                    color: border.into(),
                    width: 1.0,
                    radius: 5.0.into(),
                },
                ..Default::default()
            }
        }))
        .into()
}

/// The top of a page, as in COSMIC Settings: its picture (an icon in the
/// style of the dock's buttons, or a person's picture), its title and a
/// dimmed caption, on the left, so that the page's rows come right after
pub fn page_header<'a, M: 'static>(
    picture: cosmic::Element<'a, M>,
    title: impl Into<Cow<'a, str>> + 'a,
    caption: Option<String>,
) -> cosmic::Element<'a, M> {
    use cosmic::iced::core::text::Wrapping;
    use cosmic::iced::{Alignment, Length};
    let lines = widget::column::with_capacity(2)
        .spacing(2)
        .push(text::title3(title))
        .push_maybe(caption.map(|caption| dim_caption(caption).wrapping(Wrapping::Word)))
        .width(Length::Fill);
    // Top-aligned: the picture and the title stay at the same place on
    // every page, however many lines the caption has
    widget::row::with_capacity(2)
        .spacing(theme::spacing().space_s)
        .align_y(Alignment::Start)
        .push(picture)
        .push(lines)
        .width(Length::Fill)
        .into()
}

/// A tile (the toolbox's tools, the tour's origin cards, the kinds of
/// apps): a settings-row background, an accent border when chosen, a little
/// lighter under the mouse, and with the keyboard focus the ring of
/// COSMIC's buttons around it (a custom style is told whether the button
/// has the keyboard focus, not whether it is selected)
pub fn tile_style(selected: bool) -> theme::Button {
    fn style(
        selected: bool,
        theme: &cosmic::Theme,
        hover: bool,
        focused: bool,
    ) -> cosmic::widget::button::Style {
        let cosmic = theme.cosmic();
        let component = &theme.current_container().component;
        let mut style = cosmic::widget::button::Style::new();
        style.background = Some(cosmic::iced::Background::Color(
            if hover {
                component.hover
            } else {
                component.base
            }
            .into(),
        ));
        style.border_radius = cosmic.corner_radii.radius_s.into();
        style.text_color = Some(component.on.into());
        style.icon_color = Some(if selected {
            cosmic.accent.base.into()
        } else {
            component.on.into()
        });
        if selected {
            style.border_width = 2.0;
            style.border_color = cosmic.accent.base.into();
        }
        // As libcosmic's own buttons, a little bolder for a large target:
        // an accent ring, a little outside
        if focused {
            style.outline_width = 2.0;
            style.outline_color = cosmic.accent.base.into();
            if !selected {
                style.border_width = 2.0;
                style.border_color = cosmic::iced::Color::TRANSPARENT;
            }
        }
        style
    }
    theme::Button::Custom {
        active: Box::new(move |focused, theme| style(selected, theme, false, focused)),
        disabled: Box::new(move |theme| style(selected, theme, false, false)),
        hovered: Box::new(move |focused, theme| style(selected, theme, true, focused)),
        pressed: Box::new(move |focused, theme| style(selected, theme, true, focused)),
    }
}

/// How round the corners of a person's picture are, as a share of its side:
/// the same shape at every size (9 px at 43 px, like the wallpapers'
/// thumbnails in the tour). The login and lock screens use the same share
/// (PICTURE_CORNER in build_files/greeter/user-switch.patch)
const CORNER: f32 = 0.21;

/// The corner radius of a person's picture `size` pixels wide
fn corner(size: f32) -> f32 {
    (size * CORNER).round()
}

/// A person's picture (a PNG or JPEG file) as a square with rounded corners
/// and a smooth edge, at `size` pixels a side: the image widget's own
/// rounding has a jagged edge. COSMIC Settings shows these pictures round;
/// the login and lock screens show them in this same shape. None when the
/// file cannot be read.
pub fn rounded_picture(path: &std::path::Path, size: u32) -> Option<widget::image::Handle> {
    // The format from the content: AccountsService's copies
    // (/var/lib/AccountsService/icons/<user>) have no extension
    let picture = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let mut picture = picture
        .resize_to_fill(size, size, image::imageops::FilterType::CatmullRom)
        .into_rgba8();
    for (x, y, pixel) in picture.enumerate_pixels_mut() {
        let coverage = rounded_coverage(size as f32, x as f32 + 0.5, y as f32 + 0.5);
        pixel[3] = (f32::from(pixel[3]) * coverage).round() as u8;
    }
    Some(widget::image::Handle::from_rgba(
        size,
        size,
        picture.into_raw(),
    ))
}

/// How much of the pixel centred on (x, y) lies inside a rounded square
/// `size` pixels wide (0 to 1): its signed distance to the edge, so that
/// the edge is smooth
fn rounded_coverage(size: f32, x: f32, y: f32) -> f32 {
    let half = size / 2.0;
    let radius = corner(size);
    let qx = (x - half).abs() - (half - radius);
    let qy = (y - half).abs() - (half - radius);
    let outside = qx.max(0.0).hypot(qy.max(0.0));
    let distance = outside + qx.max(qy).min(0.0) - radius;
    (0.5 - distance).clamp(0.0, 1.0)
}

/// A button for a person's picture, `size` pixels wide: the selected (or
/// focused) one outlined in the accent color, a fainter outline on hover,
/// drawn over the picture's edge in its rounded shape, as the image buttons
/// of the wallpapers
pub fn picture_button<'a, M: Clone + 'a>(
    handle: widget::image::Handle,
    size: u16,
    selected: bool,
    on_press: M,
) -> widget::Button<'a, M> {
    let ring = move |width: f32, alpha: f32, theme: &cosmic::Theme| {
        let mut style = widget::button::Style::new();
        style.border_radius = corner(f32::from(size)).into();
        style.border_width = width;
        let mut color: cosmic::iced::Color = theme.cosmic().accent.base.into();
        color.a = alpha;
        style.border_color = color;
        style
    };
    widget::button::custom(widget::image(handle).width(size).height(size))
        .class(theme::Button::Custom {
            active: Box::new(move |focused, theme| {
                ring(if selected || focused { 2.0 } else { 0.0 }, 1.0, theme)
            }),
            disabled: Box::new(move |theme| ring(0.0, 1.0, theme)),
            hovered: Box::new(move |_, theme| ring(2.0, if selected { 1.0 } else { 0.5 }, theme)),
            pressed: Box::new(move |_, theme| ring(2.0, 1.0, theme)),
        })
        .padding(0)
        .on_press(on_press)
}

/// One of two choices, as two joined buttons ("Normal | Large"): the one
/// picked in the accent color. `second` says which is, `pick` what a press
/// on each sends.
pub fn choice<'a, M: Clone + 'static>(
    labels: [&'a str; 2],
    second: bool,
    pick: impl Fn(bool) -> M,
) -> cosmic::Element<'a, M> {
    fn style(picked: bool, theme: &cosmic::Theme, hover: bool, focused: bool) -> button::Style {
        let cosmic = theme.cosmic();
        let component = &theme.current_container().component;
        let mut style = button::Style::new();
        style.border_radius = cosmic.corner_radii.radius_xl.into();
        if picked {
            style.background = Some(Color::from(cosmic.accent_color()).into());
            style.text_color = Some(cosmic.accent.on.into());
        } else {
            style.background = hover.then(|| Color::from(component.pressed).into());
            style.text_color = Some(component.on.into());
        }
        if focused {
            style.outline_width = 2.0;
            style.outline_color = cosmic.accent.base.into();
        }
        style
    }
    let cosmic::cosmic_theme::Spacing {
        space_xxs, space_s, ..
    } = theme::spacing();
    let side = |label: &'a str, value: bool| {
        let picked = second == value;
        widget::button::custom(text::body(label).wrapping(Wrapping::None))
            .name(label)
            .selected(picked)
            .padding([space_xxs, space_s])
            .class(theme::Button::Custom {
                active: Box::new(move |focused, theme| style(picked, theme, false, focused)),
                disabled: Box::new(move |theme| style(picked, theme, false, false)),
                hovered: Box::new(move |focused, theme| style(picked, theme, true, focused)),
                pressed: Box::new(move |focused, theme| style(picked, theme, true, focused)),
            })
            .on_press(pick(value))
    };
    widget::row::with_capacity(2)
        .push(side(labels[0], false))
        .push(side(labels[1], true))
        .apply(widget::container)
        // The two on one ground, a little lighter than the row's
        .class(theme::Container::custom(|theme| {
            cosmic::iced::widget::container::Style {
                background: Some(Color::from(theme.current_container().component.hover).into()),
                border: cosmic::iced::Border {
                    radius: theme.cosmic().corner_radii.radius_xl.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        }))
        .into()
}

/// The desktop's two layouts drawn small, to pick one (the tour's and
/// Tools' "Layout"), as COSMIC Settings shows its choices of style: a card
/// for each, the chosen one outlined and ticked, its name under it. The
/// cards are `width` pixels wide, 16:9 like a screen.
pub fn layout_cards<'a, M: Clone + 'static>(
    bottom_bar: bool,
    on_press: impl Fn(bool) -> M,
    width: u16,
) -> cosmic::Element<'a, M> {
    const PANEL_AND_DOCK: &[u8] = include_bytes!("../res/layout-panel-and-dock.svg");
    const BOTTOM_BAR: &[u8] = include_bytes!("../res/layout-bottom-bar.svg");
    let space_s = theme::spacing().space_s;
    let space_xxs = theme::spacing().space_xxs;
    [
        (false, "Panel and dock", PANEL_AND_DOCK),
        (true, "Bar at the bottom", BOTTOM_BAR),
    ]
    .into_iter()
    .fold(
        widget::row::with_capacity(2).spacing(space_s),
        |row, (bottom, label, drawing)| {
            let card = widget::button::custom_image_button(
                widget::svg(widget::svg::Handle::from_memory(drawing))
                    .width(width)
                    .height(width * 9 / 16),
                None,
            )
            .selected(bottom_bar == bottom)
            .class(theme::Button::Image)
            .padding(0)
            // For screen readers: the card's name, shown under it
            .name(crate::i18n::tr(label))
            .on_press(on_press(bottom));
            row.push(
                widget::column::with_capacity(2)
                    .spacing(space_xxs)
                    .align_x(cosmic::iced::Alignment::Center)
                    .push(card)
                    .push(text::body(crate::i18n::tr(label))),
            )
        },
    )
    .into()
}

#[cfg(test)]
mod tests {
    use super::{rounded_coverage, rounded_picture};

    #[test]
    fn picture_without_extension() {
        // As AccountsService keeps a person's picture: a PNG named after
        // the user, without extension
        let path = std::env::temp_dir().join(format!("sterenn-face-{}", std::process::id()));
        image::RgbaImage::from_pixel(4, 4, image::Rgba([79, 141, 255, 255]))
            .save_with_format(&path, image::ImageFormat::Png)
            .unwrap();
        let picture = rounded_picture(&path, 8);
        std::fs::remove_file(&path).unwrap();
        assert!(picture.is_some());
    }

    #[test]
    fn rounded_square_edges() {
        // The middle and the middle of each side are covered
        assert_eq!(rounded_coverage(43.0, 21.5, 21.5), 1.0);
        assert_eq!(rounded_coverage(43.0, 0.5, 21.5), 1.0);
        assert_eq!(rounded_coverage(43.0, 21.5, 42.5), 1.0);
        // The corner pixel is outside, the rounding is symmetric
        assert_eq!(rounded_coverage(43.0, 0.5, 0.5), 0.0);
        assert_eq!(
            rounded_coverage(43.0, 2.5, 4.5),
            rounded_coverage(43.0, 40.5, 38.5)
        );
        // The edge of the rounding is partly covered (smooth)
        let edge = rounded_coverage(43.0, 1.5, 4.5);
        assert!(edge > 0.0 && edge < 1.0, "{edge}");
    }
}
