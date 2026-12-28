// The window's tests: failures handed to the window, questions asked
// before a change, and the way back

use super::*;
use failure::{Cause, Failure};

fn failure() -> Failure {
    Failure {
        cause: Cause::Other,
        details: "exit status: 1".to_owned(),
    }
}

/// What a screen hands to the window after a message: once, with the
/// words of what was asked
fn handed<M>(failed: Option<Failed<M>>, again: Option<Failed<M>>, title: &str) -> M {
    let failed = failed.unwrap_or_else(|| panic!("{title}: nothing for the window"));
    assert_eq!(failed.title, title);
    assert!(again.is_none(), "{title}: handed twice");
    failed.retry
}

/// Whatever does not work on a screen reaches the window, which shows it
/// in its dialog (App::handle): never a toast, never nothing. Each with
/// the message that tries the same thing again.
#[test]
fn every_screen_hands_what_did_not_work_to_the_window() {
    // Take care: a clean-up
    let (mut page, _) = maintenance::Page::new();
    page.take_failed();
    let done = maintenance::Message::Done(maintenance::Busy::Cleaning, Some(Err(failure())));
    let _ = page.update(done);
    let retry = handed(page.take_failed(), page.take_failed(), tr("Clean up"));
    assert!(matches!(retry, maintenance::Message::CleanUp));

    // Update: a check, and the list of older versions
    let (mut page, _) = updates_page::Page::new();
    let done = updates_page::Message::Done(updates_page::Job::Check, Some(Err(failure())));
    let _ = page.update(done);
    let retry = handed(page.take_failed(), page.take_failed(), tr("Check now"));
    assert!(matches!(retry, updates_page::Message::CheckNow));
    let _ = page.update(updates_page::Message::Older(Err(failure())));
    let retry = handed(
        page.take_failed(),
        page.take_failed(),
        tr("An older version"),
    );
    assert!(matches!(retry, updates_page::Message::ShowOlder));

    // The tools of the other screens: a change asked with a password,
    // a list of apps, the computer's name, the settings saved, the
    // disks opened at startup
    let (mut page, _) = more::Page::new();
    let _ = page.update(more::Message::Done(more::Job::Nvidia, Some(Err(failure()))));
    let retry = handed(
        page.take_failed(),
        page.take_failed(),
        tr("NVIDIA graphics card"),
    );
    assert!(matches!(retry, more::Message::Run(more::Job::Nvidia)));
    let _ = page.update(more::Message::ListDone(0, Some(Err(failure()))));
    let title = tr(apps::CATEGORIES[0].title);
    let retry = handed(page.take_failed(), page.take_failed(), title);
    assert!(matches!(retry, more::Message::ListApply(0)));
    let done = more::NameMessage::Done(Some(Err(failure())));
    let _ = page.update(more::Message::Name(done));
    let retry = handed(
        page.take_failed(),
        page.take_failed(),
        tr("Rename this computer"),
    );
    assert!(matches!(
        retry,
        more::Message::Name(more::NameMessage::Save)
    ));
    let saved = more::TransferMessage::Saved(Err("backup.json: denied".to_owned()));
    let _ = page.update(more::Message::Transfer(saved));
    let retry = handed(
        page.take_failed(),
        page.take_failed(),
        tr("Save my settings"),
    );
    assert!(matches!(
        retry,
        more::Message::Transfer(more::TransferMessage::Save)
    ));
    let done = more::DisksMessage::Done(Some(Err(failure())));
    let _ = page.update(more::Message::Disks(done));
    let retry = handed(page.take_failed(), page.take_failed(), "");
    assert!(matches!(
        retry,
        more::Message::Disks(more::DisksMessage::Again)
    ));

    // Web apps: a site that could not be added
    let mut page = webapps::Page::new();
    let url = "https://example.org/".to_owned();
    let _ = page.update(webapps::Message::Added(None, url.clone(), Err(failure())));
    let title = fill(tr("Add {}"), "example.org");
    let retry = handed(page.take_failed(), page.take_failed(), &title);
    assert!(matches!(retry, webapps::Message::Add(None, again) if again == url));

    // A program started from a button that did not open (failure::launch
    // answers with the screen's Failed message): overview.rs, Help
    let (mut page, _) = overview::Page::new();
    let failed = Failed::new("Open Backups", failure(), overview::Message::Docs);
    let _ = page.update(overview::Message::Failed(Box::new(failed)));
    handed(page.take_failed(), page.take_failed(), "Open Backups");
    let (mut page, _) = help::Page::new();
    let failed = Failed::new("Ask a question", failure(), help::Message::Questions);
    let _ = page.update(help::Message::Failed(Box::new(failed)));
    handed(page.take_failed(), page.take_failed(), "Ask a question");
}

/// A change that cannot be undone in one click asks first, in a dialog
/// over the window (nothing opens under its row, which pushed the rows
/// after it down). Cancel, or Escape, takes the question back
#[test]
fn asks_before_a_change_in_a_dialog() {
    let (mut page, _) = more::Page::new();
    assert!(page.dialog().is_none());
    for job in [
        more::Job::Nvidia,
        more::Job::Firmware,
        more::Job::Fonts(true),
        more::Job::ResetTheme,
        more::Job::ResetConfig,
    ] {
        let _ = page.update(more::Message::Ask(job));
        assert!(
            matches!(page.back(None), Back::Page(more::Message::Cancel)),
            "{job:?} does not ask"
        );
        assert!(page.dialog().is_some(), "{job:?} has no dialog");
        let _ = page.update(more::Message::Cancel);
        assert!(matches!(page.back(None), Back::Leave));
        assert!(page.dialog().is_none());
    }
}

/// Emptying the trash asks first too. Escape takes the question back
#[test]
fn asks_before_emptying_the_trash() {
    let (mut page, _) = maintenance::Page::new();
    assert!(page.dialog().is_none());
    let _ = page.update(maintenance::Message::AskEmpty);
    assert!(page.dialog().is_some());
    assert!(matches!(
        page.back(),
        Back::Page(maintenance::Message::KeepTrash)
    ));
    let _ = page.update(maintenance::Message::KeepTrash);
    assert!(page.dialog().is_none());
    assert!(matches!(page.back(), Back::Leave));
}

/// Escape, Alt + Left and the mouse's back button step back: what a
/// tool has open closes first (the list of apps, the name's field, the
/// address typed), then the tool. On a theme's page, the search empties
#[test]
fn steps_back_one_thing_at_a_time() {
    let (mut page, _) = more::Page::new();
    let _ = page.update(more::Message::ListOpen(Some(0)));
    assert!(matches!(
        page.back(Some(more::Part::Apps)),
        Back::Page(more::Message::ListOpen(None))
    ));
    // (a list left open on another tool's page is not this one's)
    assert!(matches!(page.back(None), Back::Leave));
    let _ = page.update(more::Message::ListOpen(None));
    assert!(matches!(page.back(Some(more::Part::Apps)), Back::Leave));
    let _ = page.update(more::Message::Name(more::NameMessage::Open));
    assert!(matches!(
        page.back(Some(more::Part::Inside)),
        Back::Page(more::Message::Name(more::NameMessage::Cancel))
    ));
    let _ = page.update(more::Message::Name(more::NameMessage::Cancel));
    assert!(matches!(page.back(Some(more::Part::Inside)), Back::Leave));

    let mut page = webapps::Page::new();
    assert!(matches!(page.back(), Back::Leave));
    let _ = page.update(webapps::Message::Address("laposte".to_owned()));
    assert!(matches!(
        page.back(),
        Back::Page(webapps::Message::Address(address)) if address.is_empty()
    ));

    let (mut page, _) = overview::Page::new();
    assert!(matches!(page.back(), Back::Leave));
    let _ = page.update(overview::Message::Search("wifi".to_owned()));
    assert!(matches!(
        page.back(),
        Back::Page(overview::Message::Search(query)) if query.is_empty()
    ));
}

/// The page that the search's results replaced comes back once the search
/// is empty, unless another one was opened meanwhile
#[test]
fn an_emptied_search_shows_the_page_again() {
    let start = tools_start::Start {
        tool: Some(Tool::WebApps),
        then: None,
    };
    let (mut app, _) = App::init(Core::default(), start);
    let search = |app: &mut App, query: &str| {
        let message = overview::Message::Search(query.to_owned());
        let _ = app.update(Message::Overview(message));
    };
    search(&mut app, "w");
    search(&mut app, "wi");
    assert_eq!(app.tool, None);
    search(&mut app, "");
    assert_eq!(app.tool, Some(Tool::WebApps));
    // Escape does the same
    search(&mut app, "wi");
    let _ = app.update(Message::Back);
    assert_eq!(app.tool, Some(Tool::WebApps));
    // An entry of the menu opened from the results: its own page
    search(&mut app, "wi");
    let _ = app.update(Message::Section(Section::Devices));
    search(&mut app, "wi");
    search(&mut app, "");
    assert_eq!(app.tool, None);
    assert_eq!(app.section, Section::Devices);
}

/// As the build of the image checks (`--check`)
#[test]
fn every_text_is_translated() {
    assert!(checked());
}
