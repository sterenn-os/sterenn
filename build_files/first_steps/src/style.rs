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

// One of several texts in the same place, as high as the tallest: what
// explains the choice picked changes, and what is under it does not move
pub use crate::one_of::one_of;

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

/// A row with a box, and under it, in the warning color, why what was
/// typed could not be taken, until the next change: as in the site lists
/// of Parental controls (a toast goes away before it is read)
pub fn with_field_error<'a, M: 'a>(
    row: impl Into<cosmic::Element<'a, M>>,
    error: Option<impl Into<Cow<'a, str>> + 'a>,
) -> cosmic::Element<'a, M> {
    let Some(error) = error else {
        return row.into();
    };
    widget::column::with_capacity(2)
        .spacing(theme::spacing().space_s)
        .push(row)
        .push(
            text::caption(error)
                .class(theme::Text::Custom(|theme| {
                    cosmic::iced::widget::text::Style {
                        color: Some(theme.cosmic().warning_color().into()),
                        ..Default::default()
                    }
                }))
                .wrapping(Wrapping::Word)
                .width(cosmic::iced::Length::Fill),
        )
        .into()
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
    let caption = caption.map(|caption| dim_caption(caption).wrapping(Wrapping::Word).into());
    page_header_with(picture, title, caption.into_iter().collect(), None)
}

/// The same with any lines under the title, and a button at the end of
/// the header (Tools' help, a child's page action). Pictures are 44 px.
pub fn page_header_with<'a, M: 'static>(
    picture: cosmic::Element<'a, M>,
    title: impl Into<Cow<'a, str>> + 'a,
    under: Vec<cosmic::Element<'a, M>>,
    action: Option<cosmic::Element<'a, M>>,
) -> cosmic::Element<'a, M> {
    use cosmic::iced::{Alignment, Length};
    let lines = widget::column::with_capacity(1 + under.len())
        .spacing(2)
        .push(text::title3(title))
        .extend(under)
        .width(Length::Fill);
    // Top-aligned: the picture, the title and the button stay at the same
    // place on every page, however many lines the caption has
    widget::row::with_capacity(3)
        .spacing(theme::spacing().space_s)
        .align_y(Alignment::Start)
        .push(picture)
        .push(lines)
        .push_maybe(action)
        .width(Length::Fill)
        .into()
}

/// A symbol on a disc of the accent color, as the dock draws Sterenn OS's
/// buttons: Tools' tiles, and the picture of a page header in both apps
pub fn icon_disc<'a, M: 'static>(name: &'static str, size: u16) -> cosmic::Element<'a, M> {
    use cosmic::iced::Length;
    symbol(name, size / 2)
        .apply(widget::container)
        .center(Length::Fixed(f32::from(size)))
        .class(theme::Container::custom(move |theme| {
            let accent = theme.cosmic().accent_color();
            cosmic::iced::widget::container::Style {
                icon_color: Some(Color::WHITE),
                background: Some(cosmic::iced::Background::Color(accent.into())),
                border: cosmic::iced::Border {
                    radius: (f32::from(size) / 2.0).into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        }))
        .into()
}

/// A text field 32 px high, as the password and search fields (their
/// symbols set their height), the buttons and the choices
pub fn text_field<'a, M: Clone + 'static>(
    placeholder: impl Into<Cow<'a, str>>,
    value: impl Into<Cow<'a, str>>,
) -> widget::TextInput<'a, M> {
    widget::text_input(placeholder, value)
        .padding([0, theme::spacing().space_xs])
        .line_height(cosmic::iced::widget::text::LineHeight::Absolute(
            32.0.into(),
        ))
}

/// The look of a link: its words in the text color, readable on the
/// translucent window too (the accent there measures 3.5:1), its symbol
/// (chevron, mark of an outside link) and the mouse's hover in the accent
/// color
fn link_look(theme: &cosmic::Theme, focused: bool, hover: bool) -> widget::button::Style {
    let cosmic = theme.cosmic();
    let mut style = widget::button::Style::new();
    style.icon_color = Some(cosmic.accent_text_color().into());
    style.text_color = Some(if hover {
        cosmic.accent_text_color().into()
    } else {
        cosmic.on_bg_color().into()
    });
    style.border_radius = cosmic.corner_radii.radius_xs.into();
    if focused {
        style.outline_width = 2.0;
        style.outline_color = cosmic.accent.base.into();
    }
    style
}

fn link_class() -> theme::Button {
    theme::Button::Custom {
        active: Box::new(|focused, theme| link_look(theme, focused, false)),
        disabled: Box::new(|theme| link_look(theme, false, false)),
        hovered: Box::new(|focused, theme| link_look(theme, focused, true)),
        pressed: Box::new(|focused, theme| link_look(theme, focused, true)),
    }
}

/// The way up one level, above a page's title, as in COSMIC Settings: a
/// link naming the page it goes back to. Alt + Left and the mouse's back
/// button do the same; a wizard's steps keep their Back button instead.
pub fn up_link<'a, M: Clone + 'static>(
    parent: impl Into<Cow<'a, str>>,
    on_press: Option<M>,
) -> cosmic::Element<'a, M> {
    let parent = parent.into();
    button::icon(symbol_handle("go-previous-symbolic", 16))
        .extra_small()
        // A 32 px target, and no padding on the sides: the chevron stays in
        // line with the title under it
        .padding([8, 0])
        .name(parent.clone())
        .label(parent)
        .spacing(theme::spacing().space_xxs)
        .class(link_class())
        .on_press_maybe(on_press)
        .into()
}

/// A link to a page on the web, where no button fits (a sentence's end, a
/// full row of buttons): the up link's look, with the mark of an outside
/// link. Everything else that is pressed is a button.
pub fn web_link<'a, M: Clone + 'static>(
    label: impl Into<Cow<'a, str>> + 'static,
    on_press: M,
) -> button::LinkButton<'a, M> {
    button::link(label)
        .trailing_icon(true)
        .height(32)
        .class(link_class())
        .on_press(on_press)
}

/// A standard button that opens a page on the web: the mark of an outside
/// link after its words, as on the links
pub fn web_button<'a, M: Clone + 'static>(
    label: impl Into<Cow<'a, str>>,
) -> button::TextButton<'a, M> {
    button::standard(label).trailing_icon(button::link::icon())
}

/// Tabs and views to pick (a child's tabs, History's periods): COSMIC's
/// joined buttons, the chosen one's words in the text color as the others
/// (the accent measures 3.5:1 on the translucent window); its check mark
/// (`Tabs`) and its lighter ground say which one it is
pub fn tabs() -> theme::SegmentedButton {
    theme::SegmentedButton::Custom(Box::new(|theme| {
        use cosmic::widget::segmented_button::StyleSheet;
        let mut look = theme.horizontal(&theme::SegmentedButton::Control);
        let on = theme.current_container().component.on.into();
        look.active.text_color = on;
        look.hover.text_color = on;
        look.pressed.text_color = on;
        look
    }))
}

/// The tabs' models (`tabs`): COSMIC draws its check mark only in its own
/// look, so here the mark is the chosen tab's icon, moved by `choose`
pub trait Tabs {
    /// The model as built, its first chosen tab marked
    fn marked(self) -> Self;
    fn choose(&mut self, entity: widget::segmented_button::Entity);
    fn choose_first(&mut self);
}

impl Tabs for widget::segmented_button::SingleSelectModel {
    fn marked(mut self) -> Self {
        let first = self.active();
        self.choose(first);
        self
    }

    fn choose(&mut self, entity: widget::segmented_button::Entity) {
        self.activate(entity);
        let all: Vec<_> = self.iter().collect();
        for tab in all {
            if tab == entity {
                self.icon_set(
                    tab,
                    widget::icon::from_name("object-select-symbolic")
                        .size(16)
                        .icon(),
                );
            } else {
                self.icon_remove(tab);
            }
        }
    }

    fn choose_first(&mut self) {
        let first = self.iter().next();
        if let Some(first) = first {
            self.choose(first);
        }
    }
}

/// A small window's content above its buttons, both centered and at most
/// `width` wide: on a small screen or a large scale the content scrolls and
/// the buttons stay in sight below it
pub fn above_buttons<'a, M: 'static>(
    content: impl Into<cosmic::Element<'a, M>>,
    buttons: impl Into<cosmic::Element<'a, M>>,
    width: f32,
) -> cosmic::Element<'a, M> {
    let fit = |element: cosmic::Element<'a, M>| {
        widget::container(element)
            .max_width(width)
            .apply(widget::container)
            .center_x(cosmic::iced::Length::Fill)
    };
    widget::column::with_capacity(2)
        .push(widget::scrollable(fit(content.into())).height(cosmic::iced::Length::Fill))
        .push(fit(buttons.into()))
        .into()
}

/// The same, the content in the middle of the space above the buttons
/// while it fits (the window of More time and its steps): it scrolls, from
/// the top, only once it does not
pub fn centered_above_buttons<'a, M: 'static>(
    content: impl Into<cosmic::Element<'a, M>>,
    buttons: impl Into<cosmic::Element<'a, M>>,
    width: f32,
) -> cosmic::Element<'a, M> {
    use cosmic::iced::Length;
    let fit = |element: cosmic::Element<'a, M>| {
        widget::container(element)
            .max_width(width)
            .apply(widget::container)
            .center_x(Length::Fill)
    };
    // As high as the content, at most the room there is: the spaces
    // around it share what is left
    let middle = widget::column::with_capacity(3)
        .push(widget::space::vertical().height(Length::Fill))
        .push(widget::scrollable(fit(content.into())))
        .push(widget::space::vertical().height(Length::Fill))
        .height(Length::Fill);
    widget::column::with_capacity(2)
        .push(middle)
        .push(fit(buttons.into()))
        .into()
}

/// The ground of a picked tile or day: its own ground with a fifth of the
/// accent color, so that a pick never looks like the keyboard focus (a
/// ring). White words keep more than 4.5:1 on it in the dark theme.
pub fn picked_ground(ground: Color, accent: Color) -> Color {
    let mix = |own: f32, accent: f32| own * 0.8 + accent * 0.2;
    Color {
        r: mix(ground.r, accent.r),
        g: mix(ground.g, accent.g),
        b: mix(ground.b, accent.b),
        a: ground.a,
    }
}

/// A tile (the web apps, the tour's origin cards, the kinds of
/// apps): a settings-row background, tinted with an accent border when
/// chosen (`picked_ground`), a little lighter under the mouse, and with the
/// keyboard focus the ring of COSMIC's buttons around it (a custom style is
/// told whether the button has the keyboard focus, not whether it is
/// selected)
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
        let ground: Color = if hover {
            component.hover
        } else {
            component.base
        }
        .into();
        style.background = Some(cosmic::iced::Background::Color(if selected {
            picked_ground(ground, cosmic.accent.base.into())
        } else {
            ground
        }));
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

/// A row of a list that opens a page (the menu's pages of tools): no
/// background of its own, the list's hover color under the mouse, and
/// with the keyboard focus the ring of the tiles
pub fn list_row_style() -> theme::Button {
    fn style(theme: &cosmic::Theme, hover: bool, focused: bool) -> cosmic::widget::button::Style {
        let cosmic = theme.cosmic();
        let component = &theme.current_container().component;
        let mut style = cosmic::widget::button::Style::new();
        if hover {
            style.background = Some(cosmic::iced::Background::Color(component.hover.into()));
        }
        style.border_radius = cosmic.corner_radii.radius_xs.into();
        style.text_color = Some(component.on.into());
        style.icon_color = Some(component.on.into());
        if focused {
            style.outline_width = 2.0;
            style.outline_color = cosmic.accent.base.into();
        }
        style
    }
    theme::Button::Custom {
        active: Box::new(|focused, theme| style(theme, false, focused)),
        disabled: Box::new(|theme| style(theme, false, false)),
        hovered: Box::new(|focused, theme| style(theme, true, focused)),
        pressed: Box::new(|focused, theme| style(theme, true, focused)),
    }
}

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
pub fn round_picture(path: &std::path::Path, size: u32) -> Option<widget::image::Handle> {
    // The format from the content: AccountsService's copies
    // (/var/lib/AccountsService/icons/<user>) have no extension
    let mut reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    reader.limits(picture_limits());
    let picture = reader.decode().ok()?;
    let mut picture = picture
        .resize_to_fill(size, size, image::imageops::FilterType::CatmullRom)
        .into_rgba8();
    for (x, y, pixel) in picture.enumerate_pixels_mut() {
        let coverage = disc_coverage(size as f32, x as f32 + 0.5, y as f32 + 0.5);
        pixel[3] = (f32::from(pixel[3]) * coverage).round() as u8;
    }
    Some(widget::image::Handle::from_rgba(
        size,
        size,
        picture.into_raw(),
    ))
}

/// The pictures of these files as discs, those that can be read: about
/// 5 ms each, so in a background task
pub fn round_pictures(
    paths: Vec<std::path::PathBuf>,
    size: u32,
) -> Vec<(std::path::PathBuf, widget::image::Handle)> {
    paths
        .into_iter()
        .filter_map(|path| {
            let handle = round_picture(&path, size)?;
            Some((path, handle))
        })
        .collect()
}

/// An empty picture for each file while round_pictures() reads them: the
/// places are kept, nothing moves when the pictures come
pub fn waiting_pictures(
    paths: &[std::path::PathBuf],
) -> Vec<(std::path::PathBuf, widget::image::Handle)> {
    let empty = widget::image::Handle::from_rgba(1, 1, vec![0; 4]);
    paths
        .iter()
        .map(|path| (path.clone(), empty.clone()))
        .collect()
}

/// How much of the pixel centred on (x, y) lies inside the disc that fills
/// a square `size` pixels wide (0 to 1): its distance to the edge, so that
/// the edge is smooth
fn disc_coverage(size: f32, x: f32, y: f32) -> f32 {
    let half = size / 2.0;
    let distance = (x - half).hypot(y - half) - half;
    (0.5 - distance).clamp(0.0, 1.0)
}

/// The side of a person's picture to pick, everywhere: the tour's Make it
/// yours, Tools' Your picture, a new child's picture. Two rows of eleven
/// fill the width of a page.
pub const PICTURE: u16 = 48;

/// The space between pictures to pick inside a section: eleven fill its
/// 592 px between the row's margins
pub const PICTURE_GAP: u16 = 6;

/// Pictures to pick in two rows, `gap` pixels apart both ways
pub fn picture_rows<'a, M: 'a>(
    pictures: Vec<cosmic::Element<'a, M>>,
    gap: u16,
) -> cosmic::Element<'a, M> {
    let per_row = pictures.len().div_ceil(2).max(1);
    let mut rows = widget::column::with_capacity(2).spacing(gap);
    let mut pictures = pictures.into_iter().peekable();
    while pictures.peek().is_some() {
        let row: Vec<cosmic::Element<'a, M>> = pictures.by_ref().take(per_row).collect();
        rows = rows.push(widget::row::with_children(row).spacing(gap));
    }
    rows.into()
}

/// The way up (up_link) above a page's title, apart from it: the link
/// leads out of the page, the title starts it
pub fn below_up_link<'a, M: 'a>(
    up: cosmic::Element<'a, M>,
    title: cosmic::Element<'a, M>,
) -> cosmic::Element<'a, M> {
    widget::column::with_capacity(2)
        .spacing(theme::spacing().space_s)
        .push(up)
        .push(title)
        .into()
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
    // The chosen picture has a ring on its edge; the keyboard focus adds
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
    widget::button::custom(widget::image(handle).width(size).height(size))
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
        .name(name)
        .apply(crate::whole_pixels::whole_pixels)
}

/// The height kept for the status at the top of a home page, a card of two
/// lines and its buttons, or a line (Parental controls'): the page still
/// fits without scrolling in the window COSMIC opens on a 1080p screen,
/// 693 px
pub const STATUS_HEIGHT: f32 = 50.0;

/// A status card at the top of a page (Tools' home, Parental controls'):
/// the tiles' background, a thin border, in the warning color for an alert
pub fn status_card<'a, M: 'static>(
    content: impl Into<cosmic::Element<'a, M>>,
    warns: bool,
    max_width: f32,
) -> cosmic::Element<'a, M> {
    widget::container(content)
        .padding([6, theme::spacing().space_s])
        .width(cosmic::iced::Length::Fill)
        .max_width(max_width)
        .class(theme::Container::custom(move |theme| {
            let cosmic = theme.cosmic();
            let component = &theme.current_container().component;
            let mut border = if warns {
                cosmic.warning_color()
            } else {
                cosmic.on_bg_color()
            };
            border.alpha = if warns { 0.7 } else { 0.15 };
            cosmic::iced::widget::container::Style {
                background: Some(Color::from(component.base).into()),
                text_color: Some(component.on.into()),
                border: cosmic::iced::Border {
                    color: border.into(),
                    width: 1.0,
                    radius: cosmic.corner_radii.radius_s.into(),
                },
                ..Default::default()
            }
        }))
        .into()
}

/// One of two choices, as two joined buttons ("Normal | Large"): the one
/// picked in the accent color. `second` says which is, `pick` what a press
/// on each sends.
pub fn choice<'a, M: Clone + 'static>(
    labels: [&'a str; 2],
    second: bool,
    pick: impl Fn(bool) -> M,
) -> cosmic::Element<'a, M> {
    choices(&labels, usize::from(second), |index| pick(index == 1))
}

/// One of a few choices, as joined buttons on the ground of a standard
/// button, 32 px high: the one picked (`picked`, its index) in the accent
/// color
pub fn choices<'a, M: Clone + 'static>(
    labels: &[&'a str],
    picked: usize,
    pick: impl Fn(usize) -> M,
) -> cosmic::Element<'a, M> {
    let labels = labels.iter().map(|label| Cow::Borrowed(*label)).collect();
    joined(labels, Some(picked), true, pick)
}

/// The same with none picked yet (Your phone: which kind it is)
pub fn choices_maybe<'a, M: Clone + 'static>(
    labels: &[&'a str],
    picked: Option<usize>,
    pick: impl Fn(usize) -> M,
) -> cosmic::Element<'a, M> {
    let labels = labels.iter().map(|label| Cow::Borrowed(*label)).collect();
    joined(labels, picked, true, pick)
}

/// The same with labels made at run time (the amounts of More time), none
/// to press while `enabled` is false (Tools' theme, while it changes)
pub fn choices_owned<'a, M: Clone + 'static>(
    labels: Vec<String>,
    picked: usize,
    enabled: bool,
    pick: impl Fn(usize) -> M,
) -> cosmic::Element<'a, M> {
    let labels = labels.into_iter().map(Cow::Owned).collect();
    joined(labels, Some(picked), enabled, pick)
}

fn joined<'a, M: Clone + 'static>(
    labels: Vec<Cow<'a, str>>,
    picked: Option<usize>,
    enabled: bool,
    pick: impl Fn(usize) -> M,
) -> cosmic::Element<'a, M> {
    fn style(picked: bool, theme: &cosmic::Theme, hover: bool, focused: bool) -> button::Style {
        let cosmic = theme.cosmic();
        let mut style = button::Style::new();
        style.border_radius = cosmic.corner_radii.radius_xl.into();
        if picked {
            style.background = Some(Color::from(cosmic.accent_color()).into());
            style.text_color = Some(cosmic.accent.on.into());
        } else {
            style.background = hover.then(|| Color::from(cosmic.button.hover).into());
            style.text_color = Some(cosmic.button.on.into());
        }
        if focused {
            style.outline_width = 2.0;
            style.outline_color = cosmic.accent.base.into();
            // On the accent ground, a gap of the row's ground before the
            // ring, so that the ring shows
            if picked {
                style.border_width = 2.0;
                style.border_color = cosmic.button.base.into();
            }
        }
        style
    }
    // Disabled: the same, faded
    fn faded(picked: bool, theme: &cosmic::Theme) -> button::Style {
        let mut style = style(picked, theme, false, false);
        style.text_color = style.text_color.map(|color| color.scale_alpha(0.5));
        if let Some(cosmic::iced::Background::Color(color)) = style.background {
            style.background = Some(color.scale_alpha(0.5).into());
        }
        style
    }
    let space_s = theme::spacing().space_s;
    let mut row = widget::row::with_capacity(labels.len());
    for (index, label) in labels.into_iter().enumerate() {
        let chosen = Some(index) == picked;
        let text = text::body(label.clone()).wrapping(Wrapping::None);
        row = row.push(
            widget::button::custom(text)
                .name(label)
                .selected(chosen)
                .padding([5.5, f32::from(space_s)])
                .class(theme::Button::Custom {
                    active: Box::new(move |focused, theme| style(chosen, theme, false, focused)),
                    disabled: Box::new(move |theme| faded(chosen, theme)),
                    hovered: Box::new(move |focused, theme| style(chosen, theme, true, focused)),
                    pressed: Box::new(move |focused, theme| style(chosen, theme, true, focused)),
                })
                .on_press_maybe(enabled.then(|| pick(index))),
        );
    }
    row.apply(widget::container)
        // The ground of a standard button, seen in the light theme too
        .class(theme::Container::custom(|theme| {
            cosmic::iced::widget::container::Style {
                background: Some(Color::from(theme.cosmic().button.base).into()),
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
    // The panel, the dock and the window in the theme's colors
    let (panel_and_dock, bottom_bar_drawing): (&[u8], &[u8]) = if cosmic::theme::is_dark() {
        (
            include_bytes!("../res/layout-panel-and-dock.svg"),
            include_bytes!("../res/layout-bottom-bar.svg"),
        )
    } else {
        (
            include_bytes!("../res/layout-panel-and-dock-light.svg"),
            include_bytes!("../res/layout-bottom-bar-light.svg"),
        )
    };
    let space_s = theme::spacing().space_s;
    let space_xxs = theme::spacing().space_xxs;
    // The drawing's corners as round as the card's border, at any width:
    // the button does not cut what it holds
    let radius = theme::active().cosmic().corner_radii.radius_s[0] * 230.0 / f32::from(width);
    let rounded = |drawing: &[u8]| -> Vec<u8> {
        let drawing = String::from_utf8_lossy(drawing);
        let clip = format!(
            "<defs><clipPath id=\"card\"><rect width=\"230\" height=\"129\" rx=\"{radius:.1}\"/></clipPath>"
        );
        drawing
            .replacen("<defs>", &clip, 1)
            .replacen("</defs>", "</defs><g clip-path=\"url(#card)\">", 1)
            .replacen("</svg>", "</g></svg>", 1)
            .into_bytes()
    };
    [
        (false, "Panel and dock", panel_and_dock),
        (true, "Bar at the bottom", bottom_bar_drawing),
    ]
    .into_iter()
    .fold(
        widget::row::with_capacity(2).spacing(space_s),
        |row, (bottom, label, drawing)| {
            let card = widget::button::custom_image_button(
                widget::svg(widget::svg::Handle::from_memory(rounded(drawing)))
                    .width(width)
                    .height(width * 9 / 16),
                None,
            )
            .selected(bottom_bar == bottom)
            .class(card_style(bottom_bar == bottom))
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

/// A row with a switch or a tick box, made one button so that the keyboard
/// reaches it (Tab, then Enter) and a click anywhere on it flips
/// it: COSMIC's switch and box take only the mouse. The switch keeps its
/// own click. `flip` is what flipping sends (None: it cannot be flipped
/// now).
pub fn switch_row<'a, M: Clone + 'static>(
    row: impl Into<cosmic::Element<'a, M>>,
    name: impl Into<Cow<'a, str>>,
    flip: Option<M>,
) -> cosmic::Element<'a, M> {
    fn style(theme: &cosmic::Theme, focused: bool) -> button::Style {
        let cosmic = theme.cosmic();
        let mut style = button::Style::new();
        style.border_radius = cosmic.corner_radii.radius_s.into();
        style.text_color = Some(theme.current_container().component.on.into());
        if focused {
            style.outline_width = 2.0;
            style.outline_color = cosmic.accent.base.into();
        }
        style
    }
    widget::button::custom(row)
        .class(theme::Button::Custom {
            active: Box::new(|focused, theme| style(theme, focused)),
            disabled: Box::new(|theme| style(theme, false)),
            hovered: Box::new(|focused, theme| style(theme, focused)),
            pressed: Box::new(|focused, theme| style(theme, focused)),
        })
        .padding(0)
        .width(cosmic::iced::Length::Fill)
        .name(name)
        .on_press_maybe(flip)
        .into()
}

/// A layout card or a wallpaper: COSMIC's image button (an accent border
/// when chosen),
/// with the ring of its other buttons around it when the keyboard is on it:
/// the image button draws focus as the same border, unseen on the card
/// already chosen
pub fn card_style(chosen: bool) -> theme::Button {
    fn style(chosen: bool, theme: &cosmic::Theme, focused: bool) -> button::Style {
        let cosmic = theme.cosmic();
        let mut style = button::Style::new();
        style.border_radius = cosmic.corner_radii.radius_s.into();
        style.icon_color = Some(cosmic.accent.base.into());
        if chosen {
            style.border_width = 2.0;
            style.border_color = cosmic.accent.base.into();
        }
        if focused {
            style.outline_width = 2.0;
            style.outline_color = cosmic.accent.base.into();
        }
        style
    }
    theme::Button::Custom {
        active: Box::new(move |focused, theme| style(chosen, theme, focused)),
        disabled: Box::new(move |theme| style(chosen, theme, false)),
        // (under the mouse: the border, as COSMIC's)
        hovered: Box::new(move |focused, theme| style(true, theme, focused)),
        pressed: Box::new(move |focused, theme| style(true, theme, focused)),
    }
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
        assert_eq!(waiting_pictures(&paths).len(), 2);
        let pictures = round_pictures(paths, 8);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(pictures.len(), 1);
        assert_eq!(pictures[0].0, good);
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
