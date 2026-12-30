// The text styles of Sterenn OS's apps (the tours, Tools, Parental
// controls), so that their rows look alike: a row's title in semibold and
// its caption dimmed, as in COSMIC Settings. Also their symbols, looked up
// in the icon theme once.

use cosmic::iced::Color;
use cosmic::iced::core::text::Wrapping;
use cosmic::widget::{self, button, text};
use cosmic::{Apply, cosmic_theme, theme};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Mutex;

// One of several texts in the same place, as high as the tallest: what
// explains the choice picked changes, and what is under it does not move
pub use crate::one_of::{at_least, one_of};

// The account pictures: read as discs, and the buttons to pick them
#[path = "style_pictures.rs"]
mod pictures;
pub use pictures::*;

// A state on an icon's corner, and the tick of "all right"
#[path = "style_marks.rs"]
mod marks;
pub use marks::*;

// One of a few choices, as joined buttons
#[path = "style_choices.rs"]
mod choices;
pub use choices::*;

// The "?" of a window's header
#[path = "style_help.rs"]
mod help;
pub use help::*;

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

/// The title of a row that cannot be picked, dimmed like its caption
pub fn dim_title<'a>(title: impl Into<Cow<'a, str>> + 'a) -> widget::Text<'a, cosmic::Theme> {
    text::heading(title).class(theme::Text::Custom(dimmed))
}

/// The size of small text (captions, notes, counters, a chart's labels)
/// and its line height: one step under the 14 px of body text. At 13 px
/// its small letters are 7 px high on a screen at 100%. The toolkit's
/// 12 px caption gives them 6, too few to read sharply.
pub const CAPTION: f32 = 13.0;
pub const CAPTION_LINE: f32 = 18.0;

/// Small text, at the text's color: a note or a label that must stand out
pub fn caption<'a>(words: impl Into<Cow<'a, str>> + 'a) -> widget::Text<'a, cosmic::Theme> {
    text::text(words)
        .size(CAPTION)
        .line_height(cosmic::iced::widget::text::LineHeight::Absolute(
            CAPTION_LINE.into(),
        ))
}

/// Small text in semibold: the title of a small group, or the value picked
/// among small labels
pub fn caption_heading<'a>(words: impl Into<Cow<'a, str>> + 'a) -> widget::Text<'a, cosmic::Theme> {
    caption(words).font(cosmic::font::semibold())
}

/// A row's caption, dimmed under its title
pub fn dim_caption<'a>(caption: impl Into<Cow<'a, str>> + 'a) -> widget::Text<'a, cosmic::Theme> {
    self::caption(caption).class(theme::Text::Custom(dimmed))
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
            caption(error)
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

/// Dimmed text: the text's color at 80%, which keeps the thin strokes of
/// small text dark enough to read on rows and tiles
fn dimmed(theme: &cosmic::Theme) -> cosmic::iced::widget::text::Style {
    let mut color = theme.cosmic().on_bg_color();
    color.alpha = 0.8;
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
/// shortcuts sheet, the quick menu). Its text keeps the toolkit's 12 px:
/// the box frames it, and the labels next to the keys keep their room. Its
/// own color: a picked row dims its words.
pub fn keycap<'a, M: 'a>(name: &'a str) -> cosmic::Element<'a, M> {
    use cosmic::Apply;
    let color = |theme: &cosmic::Theme| cosmic::iced::widget::text::Style {
        color: Some(theme.cosmic().on_bg_color().into()),
        ..Default::default()
    };
    text::caption(name)
        .class(theme::Text::Custom(color))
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

/// The sign between two keys pressed together ("+") or that do the same
/// ("/"), at the size of the keys' names
pub fn between_keys<'a>(sign: &'a str) -> widget::Text<'a, cosmic::Theme> {
    text::caption(sign)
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

/// The top of a page whose card right under it says how things are (the
/// tiles): the title alone, in the middle of its picture
pub fn page_header_alone<'a, M: 'static>(
    picture: cosmic::Element<'a, M>,
    title: impl Into<Cow<'a, str>> + 'a,
) -> cosmic::Element<'a, M> {
    widget::row::with_capacity(2)
        .spacing(theme::spacing().space_s)
        .align_y(cosmic::iced::Alignment::Center)
        .push(picture)
        .push(text::title3(title))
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

/// A field of a few lines (a note on the family board), with the look of
/// the text fields: COSMIC's own draws a square box on the window's color
pub fn text_area<'a, M: Clone + 'static>(
    content: &'a widget::text_editor::Content<cosmic::Renderer>,
) -> widget::text_editor::TextEditor<'a, M> {
    use widget::text_editor::{Binding, KeyPress, Status, Style};
    widget::text_editor::text_editor(content)
        // (Ctrl + Z, which it does not know, is about its text: not for the
        // Undo of the window's toasts)
        .key_binding(|press: KeyPress| {
            let undo = press.modifiers.command()
                && press.key.to_latin(press.physical_key) == Some('z')
                && matches!(press.status, Status::Focused { .. });
            if undo {
                Some(Binding::Sequence(Vec::new()))
            } else {
                Binding::from_key_press(press)
            }
        })
        // (without COSMIC's right-click menu: with it, the editor panicked
        // once the page around it changed)
        .context_menu(false)
        .padding([theme::spacing().space_xs, theme::spacing().space_s])
        .wrapping(Wrapping::Word)
        .style(|theme, status| {
            let cosmic = theme.cosmic();
            let container = theme.current_container();
            let mut background: Color = container.small_widget.into();
            background.a = 0.25;
            let value: Color = container.on.into();
            let border = match status {
                Status::Active | Status::Disabled => container.component.divider.into(),
                Status::Hovered | Status::Focused { .. } => cosmic.accent.base.into(),
            };
            Style {
                background: background.into(),
                border: cosmic::iced::Border {
                    color: border,
                    width: 2.0,
                    radius: cosmic.corner_radii.radius_s.into(),
                },
                placeholder: Color { a: 0.7, ..value },
                value,
                selection: cosmic.accent.base.into(),
            }
        })
}

/// The look of a link: its words in the text color, readable on the
/// translucent window too (the accent there measures 4.2:1), its symbol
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
/// button do the same, and so does a form's Cancel or Back at its foot. On
/// every page but an app's first one, the tour and the small windows apart.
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
        // (as between a button's words and their icon)
        .spacing(theme::spacing().space_xxxs)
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

/// A button that only puts something aside ("Later" beside a warning's
/// action): as big as a standard button, its words in the text color, and
/// no ground until the mouse is over it, so that the action beside it stays
/// the row's one filled button
pub fn quiet_button<'a, M: Clone + 'static>(
    label: impl Into<Cow<'a, str>>,
) -> button::TextButton<'a, M> {
    fn look(theme: &cosmic::Theme, focused: bool, shade: f32) -> widget::button::Style {
        let cosmic = theme.cosmic();
        let mut style = widget::button::Style::new();
        style.text_color = Some(cosmic.on_bg_color().into());
        if shade > 0.0 {
            let mut ground = cosmic.on_bg_color();
            ground.alpha = shade;
            style.background = Some(cosmic::iced::Color::from(ground).into());
        }
        style.border_radius = cosmic.corner_radii.radius_xl.into();
        if focused {
            style.outline_width = 2.0;
            style.outline_color = cosmic.accent.base.into();
        }
        style
    }
    button::standard(label).class(theme::Button::Custom {
        active: Box::new(|focused, theme| look(theme, focused, 0.0)),
        disabled: Box::new(|theme| look(theme, false, 0.0)),
        hovered: Box::new(|focused, theme| look(theme, focused, 0.1)),
        pressed: Box::new(|focused, theme| look(theme, focused, 0.2)),
    })
}

/// Time past a limit that only warns: something to know, not to fix, so
/// in the theme's yellow rather than its warning color. Yellow words
/// cannot be read on the light theme's rows, and its dark yellow looks
/// khaki: there, its dark amber lit with a third of its orange (4.8:1 on
/// the rows)
pub fn over_color(theme: &cosmic::Theme) -> cosmic::cosmic_theme::palette::Srgba {
    let palette = &theme.cosmic().palette;
    if theme.cosmic().is_dark {
        return palette.accent_yellow;
    }
    let (dark, light) = (palette.accent_orange, palette.ext_orange);
    let mix = |dark: f32, light: f32| dark * 0.7 + light * 0.3;
    let mut amber = dark;
    amber.red = mix(dark.red, light.red);
    amber.green = mix(dark.green, light.green);
    amber.blue = mix(dark.blue, light.blue);
    amber
}

/// A card's row that opens a page: COSMIC's menu item (its light under the
/// pointer, its focus ring), its corners those of the card where it touches
/// them (`corners`: top left, top right, bottom right, bottom left)
pub fn card_row(corners: [f32; 4]) -> theme::Button {
    use cosmic::widget::button::Catalog;
    let round = move |mut style: button::Style| {
        style.border_radius = corners.into();
        style
    };
    theme::Button::Custom {
        active: Box::new(move |focused, theme| {
            round(theme.active(focused, false, &theme::Button::MenuItem))
        }),
        disabled: Box::new(move |theme| round(theme.disabled(&theme::Button::MenuItem))),
        hovered: Box::new(move |focused, theme| {
            round(theme.hovered(focused, false, &theme::Button::MenuItem))
        }),
        pressed: Box::new(move |focused, theme| {
            round(theme.pressed(focused, false, &theme::Button::MenuItem))
        }),
    }
}

/// Tabs and views to pick (a child's tabs, History's periods): COSMIC's
/// joined buttons, the chosen one's words in the text color as the others
/// (the accent measures 4.2:1 on the translucent window). Its check mark
/// (`Tabs`) and its lighter ground say which one it is. Each tab is
/// rounded as the whole, so that the keyboard focus around one is rounded
/// as everywhere else (COSMIC draws it in the words' color)
pub fn tabs() -> theme::SegmentedButton {
    theme::SegmentedButton::Custom(Box::new(|theme| {
        use cosmic::widget::segmented_button::StyleSheet;
        let mut look = theme.horizontal(&theme::SegmentedButton::Control);
        let on = theme.current_container().component.on.into();
        let round: cosmic::iced::border::Radius = theme.cosmic().corner_radii.radius_xl.into();
        for status in [
            &mut look.active,
            &mut look.inactive,
            &mut look.hover,
            &mut look.pressed,
        ] {
            status.text_color = on;
            for item in [&mut status.first, &mut status.middle, &mut status.last] {
                item.border.radius = round;
            }
        }
        look
    }))
}

/// The side menu of Control Center and Downloads: COSMIC's navigation bar,
/// with the page shown in the text color as the other entries (the accent
/// measures 3.7:1 on the translucent window) on a ground tinted with the
/// accent, as a tile picked (`picked_ground`). Under the mouse, a light gray
/// ground. The sizes are COSMIC's own (`nav_bar`).
pub fn side_menu<'a, M: Clone + 'static>(
    menu: widget::segmented_button::VerticalSegmentedButton<
        'a,
        widget::segmented_button::SingleSelect,
        M,
    >,
) -> widget::Container<'a, M, cosmic::Theme, cosmic::Renderer> {
    use cosmic::iced::{Background, Length};
    let cosmic_theme::Spacing {
        space_xxs, space_s, ..
    } = theme::spacing();
    menu.button_height(32)
        .button_padding([space_s, space_xxs, space_s, space_xxs])
        .button_spacing(space_xxs)
        .spacing(space_xxs)
        .style(theme::SegmentedButton::Custom(Box::new(|theme| {
            use cosmic::widget::segmented_button::StyleSheet;
            let cosmic = theme.cosmic();
            let mut look = theme.vertical(&theme::SegmentedButton::NavBar);
            let on = look.inactive.text_color;
            let mut accent: Color = cosmic.accent_color().into();
            accent.a = 0.25;
            let mut grey: Color = cosmic.palette.neutral_5.into();
            grey.a = 0.15;
            look.active.background = Some(Background::Color(accent));
            look.hover.background = Some(Background::Color(grey));
            grey.a = 0.25;
            look.pressed.background = Some(Background::Color(grey));
            for status in [&mut look.active, &mut look.hover, &mut look.pressed] {
                status.text_color = on;
            }
            look
        })))
        .apply(widget::container)
        .padding(space_xxs)
        .apply(widget::scrollable)
        .class(cosmic::style::iced::Scrollable::Minimal)
        .height(Length::Fill)
        .apply(widget::container)
        .height(Length::Fill)
        .class(theme::Container::custom(widget::nav_bar::nav_bar_style))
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
    let content = widget::scrollable(at_most(width, content));
    widget::column::with_capacity(2)
        .push(content.height(cosmic::iced::Length::Fill))
        .push(at_most(width, buttons))
        .into()
}

/// `element` at most `width` wide, in the middle of the window
fn at_most<'a, M: 'a>(
    width: f32,
    element: impl Into<cosmic::Element<'a, M>>,
) -> widget::Container<'a, M, cosmic::Theme> {
    widget::container(element)
        .max_width(width)
        .apply(widget::container)
        .center_x(cosmic::iced::Length::Fill)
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
    let mut picked = ground;
    picked.r = mix(ground.r, accent.r);
    picked.g = mix(ground.g, accent.g);
    picked.b = mix(ground.b, accent.b);
    picked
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

/// The page of a small app (Tonight's sky, Capsule of the day, Explorer's
/// missions, Parental controls): its title, under the link back up when
/// there is one, then its content, 640 px wide and centered, scrolled as one
/// page. Little room under the content, for all of it to show on a 1080p
/// screen
pub fn page_frame<'a, M: 'a>(
    up: Option<cosmic::Element<'a, M>>,
    header: cosmic::Element<'a, M>,
    content: cosmic::Element<'a, M>,
) -> cosmic::Element<'a, M> {
    let cosmic::cosmic_theme::Spacing {
        space_xxs, space_m, ..
    } = theme::spacing();
    let top = match up {
        Some(up) => below_up_link(up, header),
        None => widget::column::with_capacity(2)
            .push(widget::space::vertical().height(space_xxs))
            .push(header)
            .into(),
    };
    widget::column::with_capacity(4)
        .push(top)
        .push(widget::space::vertical().height(space_m))
        .push(content)
        .push(widget::space::vertical().height(space_xxs))
        .max_width(640.0)
        .width(640.0)
        .apply(widget::container)
        .center_x(cosmic::iced::Length::Fill)
        .apply(widget::scrollable)
        .id(widget::Id::new(crate::page_keys::PAGE))
        .into()
}

/// The same, with the page's buttons always in sight under it, as in
/// `above_buttons`
pub fn page_frame_above<'a, M: 'a>(
    up: Option<cosmic::Element<'a, M>>,
    header: cosmic::Element<'a, M>,
    content: cosmic::Element<'a, M>,
    buttons: cosmic::Element<'a, M>,
) -> cosmic::Element<'a, M> {
    let page = widget::container(page_frame(up, header, content));
    let space_s = theme::spacing().space_s;
    widget::column::with_capacity(2)
        .push(page.height(cosmic::iced::Length::Fill))
        .push(at_most(640.0, buttons).padding([space_s, 0]))
        .into()
}

/// What screen readers say for a choice: its name, and whether it is the
/// current one (COSMIC's buttons tell them nothing about it)
pub fn chosen_name(name: impl Into<String>, chosen: bool) -> String {
    let name = name.into();
    if chosen {
        crate::i18n::fill(crate::i18n::tr("{}, current choice"), &name)
    } else {
        name
    }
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

/// The width of the layout cards, the tour's wallpapers' (both apps)
pub const LAYOUT_CARD: u16 = 92;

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
            .name(chosen_name(crate::i18n::tr(label), bottom_bar == bottom))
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
/// own click (switch_release.rs). `flip` is what flipping sends (None: it
/// cannot be flipped now).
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
    // Nothing to change: no button, which the keyboard would stop on
    let Some(flip) = flip else {
        return widget::container(row)
            .width(cosmic::iced::Length::Fill)
            .into();
    };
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
        .on_press(flip)
        .apply(cosmic::Element::from)
        .apply(crate::switch_release::let_go)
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
