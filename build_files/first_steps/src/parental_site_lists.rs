// Parental controls: a child's lists of sites: blocked (with the social
// networks), exceptions to the family filter, or allowed (with the sites
// refused lately, for "Only allowed sites").

use super::*;

/// The sites refused lately to a child, the latest first, and when:
/// "today, 16:42", "yesterday, 20:05"
pub(super) fn refused_sites(user: &str) -> Vec<(String, String)> {
    let Some(now) = Now::read() else {
        return Vec::new();
    };
    // Local midnight, as the service counts days
    let today = now.unix - i64::from(now.minute) * 60;
    parental_sites::load_attempts(user)
        .into_iter()
        .filter_map(|attempt| {
            let unix = i64::try_from(attempt.unix).ok()?;
            let (day, since) = if unix >= today {
                (tr("today, {}"), unix - today)
            } else {
                (tr("yesterday, {}"), unix - (today - 24 * 3600))
            };
            let minute = u32::try_from(since / 60).ok()?.min(24 * 60 - 1);
            Some((
                attempt.site,
                day.replace("{}", &parental_rules::clock(minute)),
            ))
        })
        .collect()
}

impl App {
    /// A child's list of sites: blocked (with the social networks),
    /// exceptions to the filter, or allowed (with the sites refused lately,
    /// for "Only allowed sites")
    pub(super) fn sites_page(&self, user: &str, list: SiteList) -> Element<'_, Message> {
        let space_s = theme::spacing().space_s;
        let space_m = theme::spacing().space_m;
        let Some(account) = self.account(user) else {
            return frame(
                app_icon(),
                user.to_owned(),
                None,
                widget::column::with_capacity(0).into(),
            );
        };
        let rules = account.rules.clone().unwrap_or_else(Rules::none);
        let blocked = list == SiteList::Blocked;
        let (title, example, sites, note) = match list {
            SiteList::Blocked => (
                tr("Sites blocked for {}"),
                tr("Add a site, for example games.com"),
                &rules.blocked_sites,
                tr(
                    "A site is blocked with all its addresses: youtube.com also blocks m.youtube.com.",
                ),
            ),
            SiteList::Exceptions => (
                tr("Filter exceptions for {}"),
                tr("Add a site, for example vikidia.org"),
                &rules.exception_sites,
                tr("These sites open even if the filter blocks them."),
            ),
            SiteList::Allowed => (
                tr("Sites allowed for {}"),
                tr("Add a site, for example vikidia.org"),
                &rules.allowed_sites,
                tr(
                    "Only these sites open, with the fonts and libraries many sites load from elsewhere.",
                ),
            ),
        };
        let mut adding = widget::column::with_capacity(2).spacing(space_s).push(
            widget::row::with_capacity(2)
                .spacing(space_s)
                .align_y(Alignment::Center)
                .push(
                    widget::text_input(example, &self.site)
                        .on_input(Message::SiteInput)
                        .on_submit(|_| Message::AddSite)
                        .width(Length::Fill),
                )
                .push(
                    widget::button::suggested(tr("Add"))
                        .on_press_maybe((!self.site.trim().is_empty()).then_some(Message::AddSite)),
                ),
        );
        if self.site_invalid {
            adding = adding.push(warning_caption(
                tr("This is not the address of a website.").to_owned(),
            ));
        }
        let mut content = widget::column::with_capacity(5)
            .spacing(space_m)
            .push(settings::section().add(settings::item_row(vec![adding.into()])));
        if blocked {
            content = content.push(
                settings::section().title(tr("Ready to use")).add(
                    settings::item_row(vec![
                        two_lines(
                            tr("Social networks"),
                            tr("TikTok, Instagram, Snapchat, Facebook, X, Discord, Reddit and others, websites and applications").to_owned(),
                        ),
                        widget::checkbox(rules.block_social)
                            .on_toggle(Message::BlockSocial)
                            .into(),
                    ])
                    .spacing(space_s),
                ),
            );
        }
        let mut yours = settings::section().title(tr("Your sites"));
        if sites.is_empty() {
            yours = yours.add(settings::item_row(vec![
                style::dim_caption(tr("No site yet.")).into(),
            ]));
        }
        for site in sites {
            yours = yours.add(
                settings::item_row(vec![
                    text::body(site.clone())
                        .wrapping(Wrapping::WordOrGlyph)
                        .width(Length::Fill)
                        .into(),
                    widget::button::icon(widget::icon::from_name("window-close-symbolic"))
                        .tooltip(tr("Remove from the list"))
                        .name(fill(tr("Remove {}"), site))
                        .on_press(Message::RemoveSite(site.clone()))
                        .into(),
                ])
                .align_y(Alignment::Center)
                .spacing(space_s),
            );
        }
        content = content.push(yours);
        // "Only allowed sites": the sites refused lately, to allow one at once
        let refused: Vec<&(String, String)> = self
            .refused
            .iter()
            .filter(|(site, _)| !rules.allowed_sites.contains(site))
            .collect();
        if list == SiteList::Allowed && rules.only_allowed && !refused.is_empty() {
            let mut section = settings::section().title(tr("Recently blocked"));
            for (site, when) in refused {
                section = section.add(
                    settings::item_row(vec![
                        text::body(site.clone())
                            .wrapping(Wrapping::WordOrGlyph)
                            .width(Length::Fill)
                            .into(),
                        style::dim_caption(when.clone()).into(),
                        widget::button::text(tr("Allow"))
                            .on_press(Message::AllowRefused(site.clone()))
                            .into(),
                    ])
                    .align_y(Alignment::Center)
                    .spacing(space_s),
                );
            }
            content = content.push(section);
        }
        content = content.push(
            text::caption(note)
                .align_x(Alignment::Center)
                .width(Length::Fill),
        );
        frame(
            avatar(account, 52),
            fill(title, &account.name),
            None,
            content.into(),
        )
    }
}
