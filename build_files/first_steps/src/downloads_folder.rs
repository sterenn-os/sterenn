//! Where the files go: the folder of Settings, "Ask where to save each
//! file" and, with it, the folder row of Add links. A folder is checked
//! here before the engine is asked (downloads_place.rs), and again there.

use crate::downloads_add::caption;
use crate::downloads_panels::switch;
use crate::downloads_view::warning_caption;
use crate::{App, Dialog, Message};
use cosmic::app::Task;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, settings};
use cosmic::{Element, theme};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use sterenn_apps::downloads_place as place;
use sterenn_apps::i18n::{fill, tr};
use sterenn_apps::style;

pub const TEXTS: &[&str] = &[
    "Where files go",
    "Folder",
    "Change…",
    "Files from a browser stay in the browser’s own folder.",
    "Ask where to save each file",
    "On: Add links lets you pick the folder, also for “Download with Sterenn”.",
    "Off: everything goes to the folder above.",
    "Save to: {}",
    "Choose a folder in your personal folder or on one of your disks.",
    "Not found right now: files go to Downloads until it is back.",
    "Choose where downloads go",
    "Paste one or more addresses, one per line.",
    "Paste one or more addresses, one per line. Files arrive in {}.",
];

#[derive(Clone, Debug)]
pub enum FolderMessage {
    /// Settings' Change…, and the folder picked there
    Change,
    Picked(Option<PathBuf>),
    Ask(bool),
    /// Add links' Change…, for its own files
    AddChange,
    AddPicked(Option<PathBuf>),
}

/// The folders as the engine told them
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    pub downloads: PathBuf,
    pub chosen: Option<PathBuf>,
    /// The chosen folder is not there right now (a disk unplugged)
    pub missing: bool,
}

impl Place {
    pub fn from_json(value: &Value) -> Place {
        let path = |key: &str| value.get(key).and_then(Value::as_str).map(PathBuf::from);
        Place {
            downloads: path("downloads").unwrap_or_default(),
            chosen: path("chosen"),
            missing: value.get("missing").and_then(Value::as_bool) == Some(true),
        }
    }

    /// Where new files go now
    pub fn target(&self) -> &Path {
        match &self.chosen {
            Some(chosen) if !self.missing => chosen,
            _ => &self.downloads,
        }
    }
}

/// The folder as the person knows it: "Downloads", "Videos › Films"
pub fn name(folder: &Path) -> String {
    place::name(folder, tr("Personal folder"))
}

fn place_of(app: &App) -> Place {
    app.snapshot
        .as_ref()
        .map(|snapshot| snapshot.place.clone())
        .unwrap_or_default()
}

/// "Ask where to save each file" is on
pub fn asks(app: &App) -> bool {
    app.snapshot
        .as_ref()
        .is_some_and(|snapshot| snapshot.settings.ask)
}

pub fn update(app: &mut App, message: FolderMessage) -> Task<Message> {
    match message {
        FolderMessage::Change => {
            return choose(|path| Message::Folder(FolderMessage::Picked(path)));
        }
        FolderMessage::Picked(None) => {}
        FolderMessage::Picked(Some(path)) => match place::check(&path) {
            Ok(real) => {
                app.folder_refused = false;
                return App::ask(json!({ "do": "set", "folder": real.to_string_lossy() }));
            }
            Err(_) => app.folder_refused = true,
        },
        FolderMessage::Ask(on) => return App::ask(json!({ "do": "set", "ask": on })),
        FolderMessage::AddChange => {
            return choose(|path| Message::Folder(FolderMessage::AddPicked(path)));
        }
        FolderMessage::AddPicked(None) => {}
        FolderMessage::AddPicked(Some(path)) => {
            if let Some(Dialog::Add(adding)) = &mut app.dialog {
                match place::check(&path) {
                    Ok(real) => {
                        adding.folder = Some(real);
                        adding.folder_refused = false;
                    }
                    Err(_) => adding.folder_refused = true,
                }
            }
        }
    }
    Task::none()
}

/// The system's folder chooser; nothing when the person closes it
fn choose(then: fn(Option<PathBuf>) -> Message) -> Task<Message> {
    use cosmic::dialog::file_chooser;
    let dialog = file_chooser::open::Dialog::new().title(tr("Choose where downloads go"));
    Task::perform(
        async move {
            dialog
                .open_folder()
                .await
                .ok()
                .and_then(|response| response.url().to_file_path().ok())
        },
        move |path| cosmic::Action::App(then(path)),
    )
}

/// Settings: the folder, and whether Add links asks
pub fn section(app: &App) -> Element<'_, Message> {
    let place = place_of(app);
    let mut lines = widget::column::with_capacity(4)
        .spacing(2)
        .push(style::row_title(tr("Folder")))
        .push(caption(name(
            place.chosen.as_deref().unwrap_or(place.target()),
        )));
    if app.folder_refused {
        lines = lines.push(warning_caption(tr(
            "Choose a folder in your personal folder or on one of your disks.",
        )));
    } else if place.missing {
        lines = lines.push(warning_caption(tr(
            "Not found right now: files go to Downloads until it is back.",
        )));
    }
    lines = lines.push(caption(
        tr("Files from a browser stay in the browser’s own folder.").to_owned(),
    ));
    let row = settings::item_row(vec![
        lines.width(Length::Fill).into(),
        widget::button::standard(tr("Change…"))
            .on_press(Message::Folder(FolderMessage::Change))
            .into(),
    ])
    .spacing(theme::spacing().space_s);
    settings::section()
        .title(tr("Where files go"))
        .add(row)
        .add(switch(
            "Ask where to save each file",
            asks(app),
            "On: Add links lets you pick the folder, also for “Download with Sterenn”.",
            "Off: everything goes to the folder above.",
            |on| Message::Folder(FolderMessage::Ask(on)),
        ))
        .into()
}

/// What Add links says above its field
pub fn add_body(app: &App) -> String {
    let target = place_of(app).target().to_owned();
    if asks(app) {
        tr("Paste one or more addresses, one per line.").to_owned()
    } else if target.as_os_str().is_empty() || target == place_of(app).downloads {
        tr("Paste one or more addresses, one per line. Files arrive in your Downloads folder.")
            .to_owned()
    } else {
        fill(
            tr("Paste one or more addresses, one per line. Files arrive in {}."),
            &name(&target),
        )
    }
}

/// The folder Add links sends its files to, when it asks: the one picked
/// in it, else the one of Settings
pub fn add_folder(app: &App, picked: Option<&Path>) -> Option<String> {
    asks(app).then(|| {
        let place = place_of(app);
        let folder = picked.unwrap_or(place.target());
        folder.to_string_lossy().into_owned()
    })
}

/// Add links, when it asks: where these files go, and Change…
pub fn add_row<'a>(
    app: &App,
    picked: Option<&Path>,
    refused: bool,
) -> Option<Element<'a, Message>> {
    let folder = add_folder(app, picked)?;
    let row = widget::row::with_capacity(3)
        .spacing(theme::spacing().space_xs)
        .align_y(Alignment::Center)
        .push(widget::icon::from_name("folder-symbolic").size(16))
        .push(
            style::caption(fill(tr("Save to: {}"), &name(Path::new(&folder)))).width(Length::Fill),
        )
        .push(
            widget::button::standard(tr("Change…"))
                .on_press(Message::Folder(FolderMessage::AddChange)),
        );
    let mut column = widget::column::with_capacity(2)
        .spacing(theme::spacing().space_xxs)
        .push(row);
    if refused {
        column = column.push(warning_caption(tr(
            "Choose a folder in your personal folder or on one of your disks.",
        )));
    }
    Some(column.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_go_to_downloads_while_the_chosen_folder_is_away() {
        let chosen =
            json!({ "downloads": "/home/a/Downloads", "chosen": "/run/media/a/Disk/Films" });
        let place = Place::from_json(&chosen);
        assert_eq!(place.target(), Path::new("/run/media/a/Disk/Films"));

        let mut away = chosen.clone();
        away["missing"] = json!(true);
        let place = Place::from_json(&away);
        assert!(place.missing);
        assert_eq!(place.target(), Path::new("/home/a/Downloads"));

        let none = Place::from_json(&json!({ "downloads": "/home/a/Downloads" }));
        assert_eq!(none.target(), Path::new("/home/a/Downloads"));
        assert_eq!(Place::from_json(&Value::Null), Place::default());
    }
}
