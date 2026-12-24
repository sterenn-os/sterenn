// Parental controls: the app's windows (its modes) and the pages of the
// parent's window.

use super::*;

#[derive(Clone, Debug)]
pub(super) enum Mode {
    /// The parent's window, maybe on a tab of a child's page, its list of
    /// applications or adding a child, or "Who uses this computer?" (the
    /// family page first)
    Parent {
        user: Option<String>,
        tab: Option<Tab>,
        family: bool,
        add: bool,
        checkup: bool,
        apps: bool,
    },
    /// The "more time" window, in a child's session
    MoreTime,
    /// The child's "Ask a parent" window, for a site, an application or
    /// more time
    Ask(parental_requests::Item),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Page {
    Home,
    /// "Who uses this computer?": the adults and the children
    Family,
    Child(String),
    /// The applications a child may use
    Apps(String),
    /// The applications that stay once the screen time is used up
    SchoolApps(String),
    /// A child's list of sites: blocked, exceptions or allowed
    Sites(String, SiteList),
    Add,
    /// The family check-up (parental_checkup.rs)
    Checkup,
    /// More time for a child, given from the parent's account
    MoreTime(String),
    /// The computers linked to this one (parental_link.rs)
    Links,
}

/// A child's lists of sites
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SiteList {
    Blocked,
    /// Sites that open even if the family filter blocks them
    Exceptions,
    /// The only sites that open, with "Only allowed sites"
    Allowed,
    /// The only sites that open once the screen time is used up, with
    /// "Keep the applications for school"
    School,
}

/// The tabs of a child's page
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tab {
    /// Screen time, and what happens once it is up
    Time,
    Bedtime,
    /// The applications, and the Family folder
    Apps,
    Internet,
    /// The screen time of a day, a week or a month (parental_history.rs)
    History,
}

impl Tab {
    /// From its name on the command line
    pub(super) fn named(name: &str) -> Option<Tab> {
        match name {
            "bedtime" => Some(Tab::Bedtime),
            "apps" => Some(Tab::Apps),
            "internet" => Some(Tab::Internet),
            "history" => Some(Tab::History),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_is_named_on_the_command_line() {
        assert_eq!(Tab::named("history"), Some(Tab::History));
        assert_eq!(Tab::named("internet"), Some(Tab::Internet));
        // The first tab is the page's own: no name needed
        assert_eq!(Tab::named("time"), None);
    }
}
