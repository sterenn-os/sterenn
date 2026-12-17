// Joined buttons to pick one of a few choices (style.rs): the one picked in
// the accent color, on the ground of a standard button.

use super::chosen_name;
use cosmic::iced::Color;
use cosmic::iced::core::text::Wrapping;
use cosmic::widget::{self, button, text};
use cosmic::{Apply, theme};
use std::borrow::Cow;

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
                .name(chosen_name(label, chosen))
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
