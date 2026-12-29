// Parental controls: what the windows' controls send to the app
// (parental.rs), and what a card's "Try again" does again

use super::*;

#[derive(Clone, Debug)]
pub(super) enum Message {
    /// The accounts, and the computers linked to this one, read since then
    Loaded(Instant, Vec<Account>, Box<parental_linked::Linked>),
    Open(String),
    /// A tab of the child's page
    Tab(segmented_button::Entity),
    /// A picture picked for the new child account
    Face(PathBuf),
    /// The pictures to pick from, cut round
    Faces(Vec<style::Picture>),
    Back,
    /// A window that is not a parent's: unlocking it (parental_access.rs)
    Access(AccessMessage),
    /// Page Up, Page Down, Home or End (page_keys.rs)
    Page(sterenn_apps::page_keys::PageKey),
    ShowAdd,
    /// "Add an adult": COSMIC Settings' Users page
    AddAdult,
    /// The window back in front: the accounts read again (one made in
    /// COSMIC Settings meanwhile)
    Focused,
    /// The list of the apps for children opened (true) or closed, an app
    /// picked or not, and the end of their install
    KidsChoose(bool),
    Kid(String, bool),
    KidsInstalled(Vec<String>, Outcome),
    /// A change to the rules of the account shown
    Rules(Rules),
    /// End of saving these rules: those written, as the helper prints them
    /// (None: canceled)
    Saved(String, Rules, Option<Result<Vec<u8>, failure::Failure>>),
    Name(String),
    Password(String),
    TogglePassword,
    /// From the new account to the rules it starts with (Back returns)
    Next,
    Create,
    Created(String, Outcome),
    /// "More time…" on a child's page: the parent gives some from there
    OpenMoreTime(String),
    /// More time: an amount, or no limit for the day
    Extra(u32),
    NoLimit,
    /// "Keep to bedtime" turned on or off
    KeepBedtime(bool),
    Give,
    Given(Outcome),
    /// The parental code: the parent's dialog, the child's step
    Code(CodeMessage),
    /// The family check-up
    Checkup(CheckupMessage),
    Card(CardMessage),
    Close,
    CloseToast(widget::ToastId),
    /// A click on a day of the week, to set its screen time
    Day(u32),
    /// "School days", "Weekend" or "All week": those days at once
    Days(Days),
    /// Shift pressed or released (a click on a day adds it)
    Shift(bool),
    /// - or + next to a time setting
    Step(Field, bool),
    /// Typing in a time setting, then done with it (Enter or elsewhere)
    Edit(Field, String),
    Commit,
    /// The applications list, every launcher (names of the windows in
    /// front), the suggested ages, and the apps installed for one child
    /// alone, with that child
    AppsLoaded(
        Vec<parental_apps::App>,
        Vec<parental_apps::App>,
        BTreeMap<String, u8>,
        Vec<(String, parental_apps::App)>,
    ),
    OpenApps(String),
    Search(String),
    /// "Apps validated by a parent" turned on or off
    AppsEnabled(bool),
    /// May add and change files in the Family folder
    FamilyFolder(bool),
    /// May link a phone (Control Center > Your phone)
    Phone(bool),
    /// Takes part in the family board
    Board(bool),
    /// An application ticked or unticked
    Allow(String, bool),
    /// What happens once the screen time is used up. The page of the
    /// applications for school, one ticked or unticked
    LimitEnd(LimitEnd),
    OpenSchoolApps(String),
    SchoolApp(String, bool),
    /// "Block it": the terminals allowed, unticked
    BlockTerminals,
    /// "Allow all" (true) or "Block all": the applications the search finds
    AllowAll(bool),
    /// A toast's Undo: the child, and what comes back
    Undo(widget::ToastId, String, Before),
    /// "Change…": a child's list of sites
    OpenSites(String, SiteList),
    /// Typing a site, then adding it to the list shown
    SiteInput(String),
    AddSite,
    /// A site removed from the list shown
    RemoveSite(String),
    /// "Allow" next to a site refused lately
    AllowRefused(String),
    /// Enter, when no button or field takes it: the suggested button of
    /// More time
    Enter,
    /// "Videos and torrents": its dialog opened or closed
    Downloads(bool),
    /// "Remove the rules", once a child has grown up
    Remove(parental_remove::Remove),
    /// The history tab's controls
    History(parental_history::HistoryMessage),
    /// The child's request sent, or not
    Sent(parental_ask::Delivery),
    /// A parent answering a child's request
    Answer(AnswerMessage),
    /// Linking this computer to another (parental_link.rs)
    Link(parental_link::LinkMessage),
    /// "Ask" in the child's More time window: the request goes to a parent
    AskTime,
    /// "Try again" and "Open" in the window of a request
    AskAgain,
    OpenAsked,
}

/// What a toast's Undo brings back
#[derive(Clone, Debug)]
pub(super) enum Before {
    /// The allowed applications as they were
    Apps(BTreeSet<String>),
    /// A site removed from a list
    Site(SiteList, String),
}

/// What a card's "Try again" does again
#[derive(Clone, Debug)]
pub(super) enum Retry {
    Save(String, Box<Change>),
    Create,
    Give,
    Remove(String),
    /// Installing the apps for children
    Kids(Vec<String>),
    /// Choosing the parental code (typed again)
    Code,
    Unlock,
    /// An answer to a child's request, and the answer's word
    Answer(Box<parental_answer::Target>, &'static str),
    /// Unlinking a computer (its link id)
    Unlink(String),
}
