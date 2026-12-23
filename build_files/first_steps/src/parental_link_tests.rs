// The dialog that links two computers follows the lines of the run

use super::*;
use crate::text_width::{catalogs, in_catalog, width};

impl App {
    /// The window with each of the dialog's steps
    pub(crate) fn link_dialogs(&mut self, mut look: impl FnMut(&App, &str)) {
        let names = || vec!["Office".to_owned(), "Paul’s laptop".to_owned()];
        for (what, step) in [
            ("looking", Step::Starting),
            ("a code shown", Step::Show("123456".to_owned())),
            ("a code to type", Step::Type(names())),
            ("the code checked", Step::Joining(names())),
            ("a wrong code", Step::Wrong(Some(names()))),
            ("a wrong code there", Step::Wrong(None)),
            ("too late", Step::Expired),
            ("a failure", Step::Failed),
            ("linked", Step::Done("Office".to_owned())),
        ] {
            self.linking.step = Some(step);
            look(self, what);
        }
        self.linking.step = None;
    }
}

/// The window, a run started, and what the window sends to it
fn started() -> (App, tokio::sync::mpsc::UnboundedReceiver<String>) {
    let mode = Mode::Parent {
        user: None,
        tab: None,
        family: false,
        add: false,
        checkup: false,
        apps: false,
    };
    let (mut app, _) = App::init(Core::default(), mode);
    let _ = app.link_update(LinkMessage::Start);
    let (send, sent) = tokio::sync::mpsc::unbounded_channel();
    let _ = app.link_update(LinkMessage::Run(RunEvent::Ready(send)));
    (app, sent)
}

fn said(app: &mut App, line: &str) {
    let _ = app.link_update(LinkMessage::Run(RunEvent::Line(line.to_owned())));
}

#[test]
fn the_code_goes_to_the_run_and_a_wrong_one_keeps_the_names() {
    let (mut app, mut sent) = started();
    said(&mut app, "found Office");
    said(&mut app, "found Paul’s laptop");
    let names = vec!["Office".to_owned(), "Paul’s laptop".to_owned()];
    assert_eq!(app.linking.step, Some(Step::Type(names.clone())));
    // Five digits are not a code
    let _ = app.link_update(LinkMessage::Code("123 45".to_owned()));
    let _ = app.link_update(LinkMessage::Join);
    assert!(sent.try_recv().is_err());
    let _ = app.link_update(LinkMessage::Code("123 456".to_owned()));
    let _ = app.link_update(LinkMessage::Join);
    assert_eq!(sent.try_recv().as_deref(), Ok("123456"));
    assert_eq!(app.linking.step, Some(Step::Joining(names.clone())));
    said(&mut app, "wrong");
    assert_eq!(app.linking.step, Some(Step::Wrong(Some(names))));
    // (its end changes nothing)
    let _ = app.link_update(LinkMessage::Run(RunEvent::Ended(Some(1))));
    assert!(matches!(app.linking.step, Some(Step::Wrong(Some(_)))));
}

#[test]
fn a_code_can_be_shown_here_instead() {
    let (mut app, mut sent) = started();
    let _ = app.link_update(LinkMessage::ShowHere);
    assert!(sent.try_recv().is_err());
    said(&mut app, "found Office");
    let _ = app.link_update(LinkMessage::ShowHere);
    assert_eq!(sent.try_recv().as_deref(), Ok("show"));
    said(&mut app, "code 123456");
    assert_eq!(app.linking.step, Some(Step::Show("123456".to_owned())));
    said(&mut app, "linked Office");
    assert_eq!(app.linking.step, Some(Step::Done("Office".to_owned())));
}

#[test]
fn a_password_not_given_closes_the_dialog() {
    for (status, step) in [
        (Some(CANCELLED), None),
        (Some(NOT_AUTHORIZED), None),
        (Some(1), Some(Step::Failed)),
        (None, Some(Step::Failed)),
    ] {
        let (mut app, _sent) = started();
        let _ = app.link_update(LinkMessage::Run(RunEvent::Ended(status)));
        assert_eq!(app.linking.step, step);
    }
}

/// The line under the code's field keeps one height, whatever it says: the
/// dialog and its buttons stay in place
#[test]
fn the_line_under_the_code_fits() {
    const ROOM: f32 = 520.0;
    for (lang, catalog) in &catalogs("po/parental") {
        for said in [
            "Both computers must be on the same network.",
            "That is not the right code. Start again on both computers.",
        ] {
            let shown = in_catalog(catalog, said);
            assert!(
                width(shown, crate::style::CAPTION) <= ROOM,
                "{lang}: {shown}"
            );
        }
    }
}
