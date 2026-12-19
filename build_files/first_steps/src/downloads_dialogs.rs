// The window's dialogs: "Add links" (downloads_add.rs) and its questions
// about videos and torrents, a file already here, "Stop and delete", "Clear the list".

use crate::{App, Dialog, Message};
use crate::{downloads_add, downloads_add_torrent};
use cosmic::Element;
use cosmic::widget;
use sterenn_apps::i18n::{fill, tr};

pub const TEXTS: &[&str] = &[
    "Cancel",
    "You already have this file",
    "“{}” is already in your Downloads folder.",
    "“{name}” is already in {folder}.",
    "Show the file",
    "Download again",
    "Stop and delete this download?",
    "What arrived of “{}” is deleted. To come back to it later, use Pause instead.",
    "Stop and delete",
    "Clear the list?",
    "The finished downloads leave the list. The files stay where they are.",
    "Clear the list",
];

pub fn dialog(app: &App) -> Option<Element<'_, Message>> {
    match app.dialog.as_ref()? {
        Dialog::Add(adding) => Some(downloads_add::dialog(app, adding)),
        Dialog::Videos(_) => Some(crate::downloads_add_video::question()),
        Dialog::Torrents(_) => Some(downloads_add_torrent::question(app)),
        Dialog::Duplicate { looked, videos, .. } => {
            let file = looked.iter().find(|look| look.duplicate.is_some());
            let name = file
                .map(|look| look.name.clone())
                .or_else(|| {
                    videos
                        .iter()
                        .filter_map(|video| video.duplicate.as_ref())
                        .find_map(|path| path.file_name())
                        .map(|name| name.to_string_lossy().into_owned())
                })
                .unwrap_or_default();
            let path = file
                .and_then(|look| look.duplicate.as_ref())
                .or_else(|| videos.iter().find_map(|video| video.duplicate.as_ref()));
            let folder = path.and_then(|path| path.parent());
            let downloads = app
                .snapshot
                .as_ref()
                .map(|snapshot| snapshot.place.downloads.as_path());
            let body = match folder {
                Some(folder) if Some(folder) != downloads => tr("“{name}” is already in {folder}.")
                    .replace("{folder}", &crate::downloads_folder::name(folder))
                    .replace("{name}", &name),
                _ => fill(tr("“{}” is already in your Downloads folder."), &name),
            };
            Some(
                widget::dialog()
                    .title(tr("You already have this file"))
                    .body(body)
                    .primary_action(
                        widget::button::suggested(tr("Show the file"))
                            .on_press(Message::ShowDuplicate),
                    )
                    .secondary_action(
                        widget::button::standard(tr("Download again"))
                            .on_press(Message::DownloadAgain),
                    )
                    .tertiary_action(
                        widget::button::text(tr("Cancel")).on_press(Message::CloseDialog),
                    )
                    .into(),
            )
        }
        Dialog::Stop(id) => {
            let name = app
                .line(*id)
                .map_or(String::new(), |line| line.item.name.clone());
            Some(
                widget::dialog()
                    .title(tr("Stop and delete this download?"))
                    .body(fill(
                        tr("What arrived of “{}” is deleted. To come back to it later, use Pause instead."),
                        &name,
                    ))
                    .primary_action(widget::button::destructive(tr("Stop and delete")).on_press(Message::StopConfirmed))
                    .secondary_action(widget::button::standard(tr("Cancel")).on_press(Message::CloseDialog))
                    .into(),
            )
        }
        Dialog::Clear => Some(
            widget::dialog()
                .title(tr("Clear the list?"))
                .body(tr(
                    "The finished downloads leave the list. The files stay where they are.",
                ))
                .primary_action(
                    widget::button::destructive(tr("Clear the list"))
                        .on_press(Message::ClearConfirmed),
                )
                .secondary_action(
                    widget::button::standard(tr("Cancel")).on_press(Message::CloseDialog),
                )
                .into(),
        ),
    }
}
