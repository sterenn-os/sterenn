// The video side of Add links: the question asked once before the video
// tool is fetched, and what a page holds (its picture, title and site).

use crate::Message;
use crate::downloads_add::VideoMessage;
use crate::downloads_add::caption;
use crate::downloads_client::Video;
use crate::downloads_words::length;
use cosmic::iced::core::text::{Ellipsize, EllipsizeHeightLimit};
use cosmic::iced::{Alignment, Length};
use cosmic::widget;
use cosmic::{Apply, Element, theme};
use sterenn_apps::downloads_list::VIDEO_TOOL_SIZE;
use sterenn_apps::i18n::{fill, tr};
use sterenn_apps::style;

/// The tool's size, as the question and Settings say it ("46 MB")
pub fn tool_size() -> String {
    format!("{} {}", VIDEO_TOOL_SIZE / 1_000_000, tr("MB"))
}

/// "Save videos from web pages?", asked once
pub fn question<'a>() -> Element<'a, Message> {
    let body = format!(
        "{}\n\n{}",
        fill(
            tr(
                "Downloads can save the video of a web page, to watch it later without a connection. For that it uses a free tool, yt-dlp, fetched from its project the first time ({})."
            ),
            &tool_size()
        ),
        tr("Some sites forbid saving their videos. Only save videos you have the right to keep.")
    );
    widget::dialog()
        .title(tr("Save videos from web pages?"))
        .body(body)
        .primary_action(
            widget::button::suggested(tr("Continue"))
                .on_press(Message::Video(VideoMessage::Answer(true))),
        )
        .secondary_action(
            widget::button::standard(tr("Not now"))
                .on_press(Message::Video(VideoMessage::Answer(false))),
        )
        .into()
}

/// What a page holds: its picture, its title, where it is from
pub fn preview<'a>(video: &Video) -> Element<'a, Message> {
    let picture: Element<'a, Message> = match &video.picture {
        Some(path) => widget::image(widget::image::Handle::from_path(path))
            .content_fit(cosmic::iced::ContentFit::Cover)
            .width(128)
            .height(72)
            .into(),
        None => widget::icon::from_name("video-x-generic")
            .size(48)
            .apply(widget::container)
            .center_x(128)
            .center_y(72)
            .into(),
    };
    let list_title = video
        .list
        .as_ref()
        .map(|list| list.title.clone())
        .filter(|title| !title.is_empty());
    let title = match &list_title {
        Some(list_title) if video.list_only => list_title.clone(),
        _ => video.title.clone(),
    };
    let mut about = vec![video.site.clone()];
    if !video.list_only {
        about.extend(video.duration.map(length));
        about.extend(list_title.map(|title| fill(tr("In the list “{}”"), &title)));
    }
    widget::row::with_capacity(2)
        .spacing(theme::spacing().space_s)
        .align_y(Alignment::Center)
        .push(picture)
        .push(
            widget::column::with_capacity(2)
                .spacing(2)
                .push(
                    style::row_title(title)
                        .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(2))),
                )
                .push(caption(about.join(" · ")))
                .width(Length::Fill),
        )
        .into()
}
