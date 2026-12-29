// Parental controls: a child's lists of sites: blocked (the social networks
// are a switch of the Internet tab), exceptions to the family filter, allowed
// (with the sites refused lately, for "Only allowed sites"), or for school
// (the only ones once the screen time is used up, with "Keep the applications
// for school").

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
            let when = refused_when(i64::try_from(attempt.unix).ok()?, today)?;
            Some((attempt.site, when))
        })
        .collect()
}

/// When a site was refused, `today` being the last midnight: "today,
/// 16:42", "yesterday, 20:05" (None: before yesterday)
fn refused_when(unix: i64, today: i64) -> Option<String> {
    let (day, since) = if unix >= today {
        (tr("today, {}"), unix - today)
    } else {
        (tr("yesterday, {}"), unix - (today - 24 * 3600))
    };
    let minute = u32::try_from(since / 60).ok()?.min(24 * 60 - 1);
    Some(day.replace("{}", &parental_rules::clock(minute)))
}

/// A list of sites of the rules
pub(super) fn list_mut(rules: &mut Rules, list: SiteList) -> &mut BTreeSet<String> {
    match list {
        SiteList::Blocked => &mut rules.blocked_sites,
        SiteList::Exceptions => &mut rules.exception_sites,
        SiteList::Allowed => &mut rules.allowed_sites,
        SiteList::School => &mut rules.school_sites,
    }
}

/// Endings of a name typed too fast, and of files: no site has them
const NO_ENDINGS: [&str; 14] = [
    "cmo", "comm", "con", "coom", "exe", "htm", "html", "jpg", "ocm", "ogr", "pdf", "php", "png",
    "vom",
];

/// The site typed, as the web filter knows it: "École.fr" is
/// "xn--cole-9oa.fr". None for what cannot be a site
fn typed(text: &str) -> Option<String> {
    // (pasted with its quotes or its comma)
    let text = text.trim_matches(|c: char| !c.is_alphanumeric());
    let site = parental_sites::site(&idna::domain_to_ascii(&parental_sites::name_in(text)).ok()?)?;
    let (_, ending) = site.rsplit_once('.')?;
    (!NO_ENDINGS.contains(&ending)).then_some(site)
}

/// A site as people write it. Only with the letters of our languages: those
/// of other alphabets can look the same and be another site's
pub(super) fn readable(site: &str) -> String {
    let (name, read) = idna::domain_to_unicode(site);
    // (the letters without a mark there are i and k once more)
    let known = |c: char| c.is_ascii() || matches!(c, 'ß'..='ž') && !matches!(c, 'ı' | 'ĸ');
    if read.is_ok() && name.chars().all(known) {
        name
    } else {
        site.to_owned()
    }
}

/// The end of a name too long for one line of a toast, whose buttons would
/// have no room
pub(super) fn in_a_toast(name: &str) -> String {
    const MOST: usize = 45;
    match name.chars().count().checked_sub(MOST) {
        None | Some(0) => name.to_owned(),
        Some(more) => format!("…{}", name.chars().skip(more).collect::<String>()),
    }
}

/// The filter takes no more sites than that
pub(super) fn is_full(sites: &BTreeSet<String>) -> bool {
    sites.len() >= parental_sites::MAX_SITES
}

/// What a full list says
pub(super) fn at_most() -> String {
    fill(
        tr("{} sites at most. Remove one to add another."),
        &parental_sites::MAX_SITES.to_string(),
    )
}

impl App {
    /// "Add": the site typed, in the list shown
    pub(super) fn add_site(&mut self) -> Task<Message> {
        let (Page::Sites(_, list), Some(mut rules)) = (&self.page, self.shown_rules()) else {
            return Task::none();
        };
        let Some(site) = typed(&self.site) else {
            self.site_invalid = !self.site.trim().is_empty();
            return Task::none();
        };
        let sites = list_mut(&mut rules, *list);
        if is_full(sites) {
            return Task::none();
        }
        self.site.clear();
        if !sites.insert(site) {
            return Task::none();
        }
        self.update(Message::Rules(rules))
    }

    /// A site removed from the list shown, with a toast to undo it
    pub(super) fn remove_site(&mut self, site: String) -> Task<Message> {
        let (Page::Sites(user, list), Some(mut rules)) = (&self.page, self.shown_rules()) else {
            return Task::none();
        };
        let (user, list) = (user.clone(), *list);
        list_mut(&mut rules, list).remove(&site);
        let text = fill(
            tr("{} removed from the list."),
            &in_a_toast(&readable(&site)),
        );
        self.change_with_undo(user, rules, text, Before::Site(list, site))
    }

    /// "Allow" next to a site refused lately
    pub(super) fn allow_refused(&mut self, site: String) -> Task<Message> {
        let Some(mut rules) = self.shown_rules() else {
            return Task::none();
        };
        if is_full(&rules.allowed_sites) {
            return Task::none();
        }
        self.refused.retain(|(refused, _)| *refused != site);
        rules.allowed_sites.insert(site);
        self.update(Message::Rules(rules))
    }

    /// A child's list of sites: blocked, exceptions to the filter, allowed
    /// (with the sites refused lately, for "Only allowed sites"), or for school
    pub(super) fn sites_page(&self, user: &str, list: SiteList) -> Element<'_, Message> {
        let space_s = theme::spacing().space_s;
        let space_m = theme::spacing().space_m;
        let Some(account) = self.account(user) else {
            return self.frame(
                app_icon(),
                user.to_owned(),
                None,
                widget::column::with_capacity(0).into(),
            );
        };
        let rules = account.rules.clone().unwrap_or_else(Rules::none);
        let (title, example, sites, note) = match list {
            SiteList::Blocked => (
                tr("Sites blocked for {}"),
                tr("Add a site, for example games.com"),
                &rules.blocked_sites,
                tr("youtube.com also blocks m.youtube.com."),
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
                tr("Only these sites open."),
            ),
            SiteList::School => (
                tr("Sites for school for {}"),
                tr("Add a site, for example vikidia.org"),
                &rules.school_sites,
                tr("Only these sites open once screen time is used up."),
            ),
        };
        let full = is_full(sites);
        let mut adding = widget::column::with_capacity(2).spacing(space_s).push(
            widget::row::with_capacity(2)
                .spacing(space_s)
                .align_y(Alignment::Center)
                .push(
                    style::text_field(example, &self.site)
                        .id(field_id())
                        .on_input(Message::SiteInput)
                        .on_submit(|_| Message::AddSite)
                        .width(Length::Fill),
                )
                .push(widget::button::suggested(tr("Add")).on_press_maybe(
                    (!full && !self.site.trim().is_empty()).then_some(Message::AddSite),
                )),
        );
        if full {
            adding = adding.push(warning_caption(at_most()));
        } else if self.site_invalid {
            adding = adding.push(warning_caption(
                tr("This is not the address of a website.").to_owned(),
            ));
        }
        let mut content = widget::column::with_capacity(5)
            .spacing(space_m)
            .push(settings::section().add(settings::item_row(vec![adding.into()])));
        let mut yours = settings::section().title(tr("Your sites"));
        if sites.is_empty() {
            yours = yours.add(settings::item_row(vec![
                style::dim_caption(tr("No site yet.")).into(),
            ]));
        }
        for site in sites {
            yours = yours.add(
                settings::item_row(vec![
                    text::body(readable(site))
                        .wrapping(Wrapping::WordOrGlyph)
                        .width(Length::Fill)
                        .into(),
                    sterenn_apps::tip::above(
                        widget::button::icon(widget::icon::from_name("window-close-symbolic"))
                            .name(fill(tr("Remove {}"), &readable(site)))
                            .on_press(Message::RemoveSite(site.clone())),
                        tr("Remove from the list"),
                    ),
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
                        text::body(readable(site))
                            .wrapping(Wrapping::WordOrGlyph)
                            .width(Length::Fill)
                            .into(),
                        style::dim_caption(when.clone()).into(),
                        widget::button::standard(tr("Allow"))
                            .on_press_maybe((!full).then(|| Message::AllowRefused(site.clone())))
                            .into(),
                    ])
                    .align_y(Alignment::Center)
                    .spacing(space_s),
                );
            }
            content = content.push(section);
        }
        content = content.push(
            style::caption(note)
                .align_x(Alignment::Center)
                .width(Length::Fill),
        );
        self.frame(
            avatar(account, 64),
            fill(title, &account.name),
            None,
            content.into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_site_says_its_day_and_time() {
        let today = 1_764_547_200;
        assert_eq!(
            refused_when(today + (16 * 60 + 42) * 60, today).as_deref(),
            Some("today, 16:42")
        );
        assert_eq!(
            refused_when(today - (3 * 60 + 55) * 60, today).as_deref(),
            Some("yesterday, 20:05")
        );
        // Before yesterday: not "lately" any more
        assert_eq!(refused_when(today - 25 * 3600, today), None);
    }

    #[test]
    fn a_site_is_read_as_it_is_typed() {
        for (text, site, shown) in [
            ("https://www.École.fr/cp", "xn--cole-9oa.fr", "école.fr"),
            ("straße.de", "xn--strae-oqa.de", "straße.de"),
            ("ŁÓDŹ.pl", "xn--d-uga0v4h.pl", "łódź.pl"),
            ("vikidia.org", "vikidia.org", "vikidia.org"),
            ("« “Vikidia.org”, »", "vikidia.org", "vikidia.org"),
        ] {
            assert_eq!(typed(text).as_deref(), Some(site));
            assert_eq!(readable(site), shown);
        }
        // Letters that read "apple.com", "wikipedia.org" and "facebook.com"
        for site in [
            "xn--80ak6aa92e.com",
            "xn--wkpedia-rfbb.org",
            "xn--faceboo-jhb.com",
        ] {
            assert_eq!(readable(site), site);
        }
        assert_eq!(readable("xn--a.com"), "xn--a.com");
        for text in ["gogle.con", "index.html", "roblox", "1.2.3.4", "a b.fr", ""] {
            assert_eq!(typed(text), None, "{text}");
        }
        // In a toast, a long one leaves room for the buttons
        assert_eq!(in_a_toast("łódź.pl"), "łódź.pl");
        let long = in_a_toast(&format!("{}.łódź.pl", "a".repeat(60)));
        assert_eq!(long, format!("…{}.łódź.pl", "a".repeat(37)));
    }

    #[test]
    fn each_list_is_its_own() {
        let mut rules = Rules::none();
        for (list, site) in [
            (SiteList::Blocked, "blocked.example"),
            (SiteList::Exceptions, "exception.example"),
            (SiteList::Allowed, "allowed.example"),
            (SiteList::School, "school.example"),
        ] {
            list_mut(&mut rules, list).insert(site.to_owned());
        }
        assert!(rules.blocked_sites.contains("blocked.example"));
        assert!(rules.exception_sites.contains("exception.example"));
        assert!(rules.allowed_sites.contains("allowed.example"));
        assert!(rules.school_sites.contains("school.example"));
        assert_eq!(
            rules.for_school().allowed_sites,
            ["school.example".to_owned()].into()
        );
    }
}
