// The account pictures of Sterenn OS's apps (style.rs): a person's picture
// read as a disc with a smooth edge, in the background for a whole folder,
// and the buttons and rows to pick one (the one pointed at shows bigger:
// picture_preview.rs).

use cosmic::Apply;
use cosmic::theme;
use cosmic::widget;
use std::path::{Path, PathBuf};

/// What a picture of ours may take once decoded: an account picture or a
/// site's icon is small, a bigger one is refused rather than filling memory
pub fn picture_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(128 * 1024 * 1024);
    limits
}

/// A person's picture (a PNG or JPEG file) as a disc with a smooth edge,
/// `size` pixels wide: the image widget's own rounding has a jagged edge.
/// COSMIC Settings, the login and lock screens show these pictures round
/// too (build_files/greeter/user-switch.patch). None when the file cannot
/// be read.
pub fn round_picture(path: &Path, size: u32) -> Option<widget::image::Handle> {
    Some(disc(&read_picture(path)?, size))
}

/// A picture file, None when it cannot be read
fn read_picture(path: &Path) -> Option<image::DynamicImage> {
    // The format from the content: AccountsService's copies
    // (/var/lib/AccountsService/icons/<user>) have no extension
    let mut reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    reader.limits(picture_limits());
    reader.decode().ok()
}

/// A picture as a disc with a smooth edge, `size` pixels wide
fn disc(picture: &image::DynamicImage, size: u32) -> widget::image::Handle {
    let mut picture = picture
        .resize_to_fill(size, size, image::imageops::FilterType::CatmullRom)
        .into_rgba8();
    for (x, y, pixel) in picture.enumerate_pixels_mut() {
        let coverage = disc_coverage(size as f32, x as f32 + 0.5, y as f32 + 0.5);
        pixel[3] = (f32::from(pixel[3]) * coverage).round() as u8;
    }
    widget::image::Handle::from_rgba(size, size, picture.into_raw())
}

/// A picture to pick: its file, its disc in the grid and the same disc
/// bigger, shown over the page while it is pointed at (picture_rows). No
/// big one while the pictures are being read.
#[derive(Clone, Debug)]
pub struct Picture {
    pub path: PathBuf,
    pub small: widget::image::Handle,
    pub big: Option<widget::image::Handle>,
}

/// The pictures to pick of these files, those that can be read, at twice
/// their sizes for sharp HiDPI screens: about 10 ms each, so in a
/// background task
pub fn round_pictures(paths: Vec<PathBuf>) -> Vec<Picture> {
    paths
        .into_iter()
        .filter_map(|path| {
            let picture = read_picture(&path)?;
            Some(Picture {
                small: disc(&picture, 2 * u32::from(PICTURE)),
                big: Some(disc(&picture, 2 * u32::from(PICTURE_SHOWN))),
                path,
            })
        })
        .collect()
}

/// An empty picture for each file while round_pictures() reads them: the
/// places are kept, nothing moves when the pictures come
pub fn waiting_pictures(paths: &[PathBuf]) -> Vec<Picture> {
    let empty = widget::image::Handle::from_rgba(1, 1, vec![0; 4]);
    paths
        .iter()
        .map(|path| Picture {
            path: path.clone(),
            small: empty.clone(),
            big: None,
        })
        .collect()
}

/// How much of the pixel centered on (x, y) lies inside the disc that fills
/// a square `size` pixels wide (0 to 1): its distance to the edge, so that
/// the edge is smooth
fn disc_coverage(size: f32, x: f32, y: f32) -> f32 {
    let half = size / 2.0;
    let distance = (x - half).hypot(y - half) - half;
    (0.5 - distance).clamp(0.0, 1.0)
}

/// The side of the symbol that starts a row (common::state_icon)
pub const ROW_SYMBOL: u16 = 24;

/// A person's picture `side` pixels wide in front of a row, among rows that
/// start with a symbol: centered on the symbols, it sticks out as much on
/// each side of them. Also says by how much: the row's spacing, less that,
/// keeps its text in line with theirs.
pub fn on_symbols<'a, M: 'a>(
    picture: impl Into<cosmic::Element<'a, M>>,
    side: u16,
) -> (cosmic::Element<'a, M>, u16) {
    let out = side.saturating_sub(ROW_SYMBOL) / 2;
    // (laid out from -out, so its box is ROW_SYMBOL + out wide)
    let picture = cosmic::iced::widget::pin(picture)
        .x(-f32::from(out))
        .width(cosmic::iced::Length::Fixed(f32::from(ROW_SYMBOL + out)))
        .height(cosmic::iced::Length::Fixed(f32::from(side)))
        .into();
    (picture, out)
}

/// The side of a person's picture to pick, everywhere: the tour's Make it
/// yours, Tools' Your picture, a new child's picture. Two rows of eleven
/// fill the width of a page.
pub const PICTURE: u16 = 48;

/// The space between pictures to pick inside a section: eleven fill its
/// 592 px between the row's margins
pub const PICTURE_GAP: u16 = 6;

/// The side of a picture to pick shown bigger, above the grid, while the
/// pointer rests on it or the keyboard is on it: three times as wide
pub const PICTURE_SHOWN: u16 = 3 * PICTURE;

/// Pictures to pick in two rows, `gap` pixels apart both ways: each one's
/// button with its big picture (Picture::big), shown above the rows while
/// the pointer rests on the button or the keyboard is on it
pub fn picture_rows<'a, M: 'a>(
    pictures: Vec<(cosmic::Element<'a, M>, Option<widget::image::Handle>)>,
    gap: u16,
) -> cosmic::Element<'a, M> {
    let per_row = pictures.len().div_ceil(2).max(1);
    let (buttons, big): (Vec<_>, Vec<_>) = pictures.into_iter().unzip();
    let mut rows = widget::column::with_capacity(2).spacing(gap);
    let mut buttons = buttons.into_iter().peekable();
    while buttons.peek().is_some() {
        let row: Vec<cosmic::Element<'a, M>> = buttons.by_ref().take(per_row).collect();
        rows = rows.push(widget::row::with_children(row).spacing(gap));
    }
    crate::picture_preview::picture_preview(rows, big, f32::from(PICTURE_SHOWN))
}

/// A button for a person's picture, `size` pixels wide: the selected (or
/// focused) one outlined in the accent color, a fainter outline on hover,
/// a ring drawn over the picture's edge. `name` is what screen readers say.
/// On whole pixels, so that the picture keeps its size and its ring stays
/// centered on it.
pub fn picture_button<'a, M: Clone + 'a>(
    handle: widget::image::Handle,
    size: u16,
    selected: bool,
    name: String,
    on_press: M,
) -> cosmic::Element<'a, M> {
    let picture = widget::image(handle).width(size).height(size);
    round_button(picture, size, selected, name, on_press)
}

/// The same button around something round that is not a picture (the
/// Family folder's symbol among the accounts, tools_backup_restore.rs)
pub fn round_button<'a, M: Clone + 'a>(
    content: impl Into<cosmic::Element<'a, M>>,
    size: u16,
    selected: bool,
    name: String,
    on_press: M,
) -> cosmic::Element<'a, M> {
    // The chosen picture has a ring on its edge. The keyboard focus adds
    // another one a little outside, as on the tiles (tile_style)
    let ring = move |width: f32, alpha: f32, focused: bool, theme: &cosmic::Theme| {
        let mut style = widget::button::Style::new();
        style.border_radius = (f32::from(size) / 2.0).into();
        style.border_width = width;
        let accent: cosmic::iced::Color = theme.cosmic().accent.base.into();
        style.border_color = cosmic::iced::Color { a: alpha, ..accent };
        if focused {
            style.outline_width = 2.0;
            style.outline_color = accent;
        }
        style
    };
    let chosen = if selected { 2.0 } else { 0.0 };
    widget::button::custom(content)
        .class(theme::Button::Custom {
            active: Box::new(move |focused, theme| ring(chosen, 1.0, focused, theme)),
            disabled: Box::new(move |theme| ring(0.0, 1.0, false, theme)),
            hovered: Box::new(move |focused, theme| {
                ring(2.0, if selected { 1.0 } else { 0.5 }, focused, theme)
            }),
            pressed: Box::new(move |focused, theme| ring(2.0, 1.0, focused, theme)),
        })
        .padding(0)
        .on_press(on_press)
        .name(super::chosen_name(name, selected))
        .apply(crate::whole_pixels::whole_pixels)
}

/// A symbol on a disc without the accent color (icon_disc has it): what is
/// not a tool of the window (COSMIC Settings, the guide), and a choice
/// that has no picture
pub fn plain_disc<'a, M: 'a>(name: &'static str, size: u16) -> cosmic::Element<'a, M> {
    super::symbol(name, size / 2)
        .apply(widget::container)
        .center(cosmic::iced::Length::Fixed(f32::from(size)))
        .class(theme::Container::custom(move |theme| {
            let cosmic = theme.cosmic();
            let mut background = cosmic.on_bg_color();
            background.alpha = 0.1;
            cosmic::iced::widget::container::Style {
                icon_color: Some(cosmic.on_bg_color().into()),
                background: Some(cosmic::iced::Color::from(background).into()),
                border: cosmic::iced::Border {
                    radius: (f32::from(size) / 2.0).into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        }))
        .into()
}

#[cfg(test)]
mod tests {
    use super::{disc_coverage, round_picture, round_pictures, waiting_pictures};

    #[test]
    fn picture_without_extension() {
        // As AccountsService keeps a person's picture: a PNG named after
        // the user, without extension
        let path = std::env::temp_dir().join(format!("sterenn-face-{}", std::process::id()));
        image::RgbaImage::from_pixel(4, 4, image::Rgba([79, 141, 255, 255]))
            .save_with_format(&path, image::ImageFormat::Png)
            .unwrap();
        let picture = round_picture(&path, 8);
        std::fs::remove_file(&path).unwrap();
        assert!(picture.is_some());
    }

    #[test]
    fn pictures_in_the_background() {
        // A place for each file while they are read, then the pictures
        // that could be read, in the same order
        let dir = std::env::temp_dir().join(format!("sterenn-faces-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("a.png");
        image::RgbaImage::from_pixel(4, 4, image::Rgba([79, 141, 255, 255]))
            .save(&good)
            .unwrap();
        let broken = dir.join("b.png");
        std::fs::write(&broken, b"\x89PNG cut").unwrap();
        let paths = vec![good.clone(), broken];
        let waiting = waiting_pictures(&paths);
        assert_eq!(waiting.len(), 2);
        // Nothing to show bigger until they are read
        assert!(waiting.iter().all(|picture| picture.big.is_none()));
        let pictures = round_pictures(paths);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(pictures.len(), 1);
        assert_eq!(pictures[0].path, good);
        assert!(pictures[0].big.is_some());
    }

    #[test]
    fn disc_edges() {
        // The middle and the middle of each side are covered, at an odd
        // size (the tour's 43 px) as at an even one
        for size in [43.0, 56.0] {
            let half = size / 2.0;
            assert_eq!(disc_coverage(size, half, half), 1.0);
            assert_eq!(disc_coverage(size, 1.5, half), 1.0);
            assert_eq!(disc_coverage(size, half, size - 1.5), 1.0);
            // The corner pixel is outside, the disc is symmetric
            assert_eq!(disc_coverage(size, 0.5, 0.5), 0.0);
            assert_eq!(
                disc_coverage(size, 3.5, 9.5),
                disc_coverage(size, size - 3.5, size - 9.5)
            );
            assert_eq!(disc_coverage(size, 3.5, 9.5), disc_coverage(size, 9.5, 3.5));
        }
        // The edge is partly covered (smooth)
        let edge = disc_coverage(43.0, 1.5, 14.5);
        assert!(edge > 0.0 && edge < 1.0, "{edge}");
    }
}
