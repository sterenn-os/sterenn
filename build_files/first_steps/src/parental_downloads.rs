// Parental controls: what a child may do with Downloads besides files. One
// row of the Internet tab says it; its "Change…" opens a dialog with the
// two switches: saving the videos of web pages (downloads_video.rs) and
// downloading torrents (downloads_torrent.rs), which "Only allowed sites"
// rules out: the child's network rules reject every other address.

use super::*;

/// What the row says, from what the child may do
fn state(rules: &Rules, name: &str) -> String {
    let words = match (rules.videos, torrents(rules)) {
        (false, false) => tr("{name} cannot save videos or torrents with Downloads."),
        (true, false) => tr("{name} can save videos with Downloads, not torrents."),
        (false, true) => tr("{name} can download torrents with Downloads, not videos."),
        (true, true) => tr("{name} can save videos and torrents with Downloads."),
    };
    words.replace("{name}", name)
}

/// Torrents as the gate decides (downloads_torrent_gate.rs): never with
/// "Only allowed sites", whatever the switch said before
fn torrents(rules: &Rules) -> bool {
    rules.torrents && !rules.only_allowed
}

impl App {
    /// The Internet tab's row: what the child may do, and "Change…"
    pub(super) fn downloads_row<'a>(
        &self,
        account: &Account,
        rules: &Rules,
    ) -> Element<'a, Message> {
        settings::item_row(vec![
            two_lines(tr("Videos and torrents"), state(rules, &account.name)),
            widget::button::standard(tr("Change…"))
                .on_press(Message::Downloads(true))
                .into(),
        ])
        .spacing(theme::spacing().space_s)
        .into()
    }

    /// The dialog behind "Change…": a switch for each, saved at once as
    /// the tab's other switches
    pub(super) fn downloads_dialog(&self) -> Option<Element<'_, Message>> {
        if !self.downloads {
            return None;
        }
        let account = self.account(self.shown_user()?)?;
        let rules = self.shown_rules()?;
        let space_s = theme::spacing().space_s;
        // The rules with the switch on and off (none: it cannot change)
        let row =
            |title: &'static str, words: String, on: bool, change: Option<fn(&mut Rules, bool)>| {
                let with = |value: bool| {
                    change.map(|change| {
                        let mut rules = rules.clone();
                        change(&mut rules, value);
                        Message::Rules(rules)
                    })
                };
                let flip = with(!on);
                let switch =
                    widget::toggler(on).on_toggle_maybe(with(true).zip(with(false)).map(
                        |(yes, no)| move |value| if value { yes.clone() } else { no.clone() },
                    ));
                style::switch_row(
                    settings::item_row(vec![two_lines(tr(title), words), switch.into()])
                        .spacing(space_s),
                    tr(title),
                    flip,
                )
            };
        let torrent_words = if rules.only_allowed {
            tr(
                "Not available with Only allowed sites: a torrent has to reach other people’s computers.",
            )
        } else {
            tr(
                "The website filter cannot check these files, which come from other people’s computers. This computer sends them nothing. If something illegal is downloaded, the holder of the internet subscription is the one contacted.",
            )
        };
        let switches = settings::section()
            .add(row(
                "Save videos from web pages",
                tr("From the sites that open on this account. Off: only watch them in the browser.").to_owned(),
                rules.videos,
                Some(|rules, on| rules.videos = on),
            ))
            .add(row(
                "Download torrents",
                torrent_words.to_owned(),
                torrents(&rules),
                (!rules.only_allowed).then_some(|rules: &mut Rules, on| rules.torrents = on),
            ));
        Some(
            widget::dialog()
                .title(tr("Videos and torrents"))
                .body(
                    tr("What {name} can do with Downloads, besides downloading files.")
                        .replace("{name}", &account.name),
                )
                .control(switches)
                .primary_action(
                    widget::button::suggested(tr("Done")).on_press(Message::Downloads(false)),
                )
                .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_row_says() {
        let mut rules = Rules::none();
        assert!(state(&rules, "Léa").contains("cannot save videos or torrents"));
        rules.videos = true;
        assert!(state(&rules, "Léa").contains("videos with Downloads, not torrents"));
        rules.torrents = true;
        assert!(state(&rules, "Léa").contains("videos and torrents"));
        // "Only allowed sites" rules torrents out, the switch kept as it was
        rules.only_allowed = true;
        assert!(!torrents(&rules));
        assert!(state(&rules, "Léa").contains("not torrents"));
        rules.only_allowed = false;
        rules.videos = false;
        assert!(state(&rules, "Léa").contains("torrents with Downloads, not videos"));
    }
}
