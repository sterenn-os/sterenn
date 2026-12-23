// An app of which only one window is open (cosmic::app::run_single_instance):
// started again, it brings that window to the front.

use cosmic::app::{Core, Task};
use cosmic::iced::runtime::platform_specific::{self as platform, wayland};
use cosmic::iced::runtime::{Action, task};

/// Brings the main window to the front: it asks COSMIC for a token of its
/// own (an app outside a sandbox may), then uses it
pub fn to_front<M: Send + 'static>(core: &Core, app_id: &str) -> Task<M> {
    let Some(id) = core.main_window_id() else {
        return Task::none();
    };
    let app_id = app_id.to_owned();
    task::oneshot(move |channel| {
        Action::PlatformSpecific(platform::Action::Wayland(wayland::Action::Activation(
            wayland::activation::Action::RequestToken {
                app_id: Some(app_id),
                window: Some(id),
                channel,
            },
        )))
    })
    .then(|token: Option<String>| match token {
        Some(token) => Task::done(cosmic::Action::Cosmic(cosmic::app::Action::Activate(token))),
        None => Task::none(),
    })
}
