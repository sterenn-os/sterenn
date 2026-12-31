// The first steps tour's apps: what is chosen in each category, what is
// already there, and the installs, which run in the background while the
// tour goes on (flatpak for Flathub apps, Homebrew for developer tools). The
// lists themselves are the ones Control Center shows (apps.rs).

use super::*;

/// The state of the profile installation
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum Install {
    #[default]
    Idle,
    /// Flathub apps and developer tools (numbers of dev_tools()), and how
    /// many of the two installs (flatpak, Homebrew) still run
    Running {
        apps: Vec<String>,
        tools: Vec<usize>,
        pending: u8,
        /// The first install that did not work
        failed: Option<Failure>,
    },
    Done,
    Failed,
}

/// The button that starts it
const INSTALL: &str = "Install and continue";

/// Width of the progress bar in the bottom bar of the tour
const FOOTER_BAR: f32 = 240.0;

impl<T: Tour> App<T> {
    /// Progress of the first-boot apps: (installed, all), while it runs
    pub(super) fn preinstall_progress(&self) -> Option<(usize, usize)> {
        if !self.preinstall_running {
            return None;
        }
        let done = self
            .preinstall
            .iter()
            .filter(|app| self.installed.contains(*app))
            .count();
        (done < self.preinstall.len()).then_some((done, self.preinstall.len()))
    }

    /// Without the internet when it was last looked at (the Wi-Fi is often
    /// chosen after the first start)
    fn offline(&self) -> bool {
        (self.computer.as_ref()).is_some_and(|computer| computer.online == Some(false))
    }

    /// Apps install, or are about to
    fn apps_come(&self) -> bool {
        self.preinstall_progress().is_some()
            || matches!(self.install, Install::Running { .. })
            || self.looks > 0
    }

    /// Whether something here changes by itself, and is looked at again every
    /// few seconds (Message::Tick)
    pub(super) fn looks_again(&self) -> bool {
        self.offline() || self.apps_come()
    }

    pub(super) fn look_again(&mut self) -> Task<Message> {
        let online = self
            .offline()
            .then(|| blocking(network::online, Message::Online));
        let apps = self.apps_come().then(check_apps);
        self.looks = self.looks.saturating_sub(1);
        Task::batch(online.into_iter().chain(apps))
    }

    /// The internet comes, and the first-boot apps soon after: they are
    /// looked for during a minute
    pub(super) fn went_online(&mut self, online: Option<bool>) -> Task<Message> {
        if online != Some(true) {
            return Task::none();
        }
        if let Some(computer) = &mut self.computer {
            computer.online = online;
        }
        self.looks = 20;
        check_apps()
    }

    pub(super) fn tool_installed(&self, i: usize, tool: &DevTool) -> bool {
        match tool.kind {
            ToolKind::Flatpak(app) => self.installed.contains(app),
            _ => self.brew.contains(&i),
        }
    }

    /// The apps of a category that are installed (numbers of
    /// Category::tools())
    pub(super) fn category_installed(&self, n: usize) -> BTreeSet<usize> {
        CATEGORIES[n]
            .tools()
            .enumerate()
            .filter(|(i, tool)| match tool.kind {
                // (Firefox and Thunderbird: there, or coming with the
                // first-boot apps)
                ToolKind::Flatpak(app) => {
                    self.installed.contains(app)
                        || (apps::kept(tool) && self.preinstall.iter().any(|id| id == app))
                }
                _ => n == DEVELOPMENT && self.brew.contains(i),
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Something to install is chosen
    pub(super) fn anything_chosen(&self) -> bool {
        (0..CATEGORIES.len()).any(|n| !self.picks[n].is_subset(&self.category_installed(n)))
    }

    /// What is chosen and not installed yet starts installing, and the tour
    /// turns to the next page
    pub(super) fn install_chosen(&mut self) -> Task<Message> {
        let mut apps: Vec<String> = Vec::new();
        let mut tools = Vec::new();
        for (n, category) in CATEGORIES.iter().enumerate() {
            let installed = self.category_installed(n);
            for (i, tool) in category.tools().enumerate() {
                if !self.picks[n].contains(&i) || installed.contains(&i) {
                    continue;
                }
                match tool.kind {
                    ToolKind::Flatpak(app) => apps.push(app.to_owned()),
                    // Homebrew's: the developer tools, numbered as
                    // dev_tools()
                    ToolKind::Formula(_) | ToolKind::Cask(..) => tools.push(i),
                }
            }
        }
        self.bitwarden_pending |= apps.iter().any(|app| app == BITWARDEN);
        for picks in &mut self.picks {
            picks.clear();
        }
        self.sub = None;
        let mut tasks = vec![self.update(Message::Turn(1))];
        tasks.extend(self.start_install(apps, tools));
        Task::batch(tasks)
    }

    pub(super) fn switch_nvidia(&mut self) -> Task<Message> {
        self.nvidia = Nvidia::Switching;
        let args = [system::UPDATES_HELPER, "edition", "nvidia"];
        let run = failure::run("pkexec", args.map(str::to_owned).to_vec(), None);
        let done = tr("The NVIDIA edition starts at the next restart.");
        Task::perform(
            after_close::told_done(tr("NVIDIA graphics card"), done, run),
            |outcome| cosmic::Action::App(Message::NvidiaDone(outcome)),
        )
    }

    /// Installs Flathub apps and developer tools (numbers of dev_tools()) in
    /// the background: the flatpak and the Homebrew installs run side by side
    pub(super) fn start_install(
        &mut self,
        apps: Vec<String>,
        tools: Vec<usize>,
    ) -> Vec<Task<Message>> {
        let pending = u8::from(!apps.is_empty()) + u8::from(!tools.is_empty());
        if pending == 0 {
            return Vec::new();
        }
        let (title, done) = (tr(INSTALL), tr("Your apps are installed."));
        let mut tasks = Vec::new();
        if !apps.is_empty() {
            let install = after_close::told_done(title, done, flatpaks::install(apps.clone()));
            tasks.push(Task::perform(install, |outcome| {
                cosmic::Action::App(Message::InstallDone(outcome))
            }));
        }
        if !tools.is_empty() {
            let mut formulas: Vec<&'static str> = Vec::new();
            let mut casks: Vec<String> = Vec::new();
            for tool in tools.iter().filter_map(|i| dev_tools().nth(*i)) {
                match tool.kind {
                    ToolKind::Formula(names) => formulas.extend(names),
                    ToolKind::Cask(name, tap) => casks.push(devtools::cask_name(name, tap)),
                    ToolKind::Flatpak(_) => {}
                }
            }
            tasks.push(Task::perform(
                after_close::told_done(title, done, async move {
                    Some(
                        brew_install(formulas, casks)
                            .await
                            .map_err(|error| failure::failure(&error)),
                    )
                }),
                |outcome| cosmic::Action::App(Message::InstallDone(outcome)),
            ));
        }
        self.install = Install::Running {
            apps,
            tools,
            pending,
            failed: None,
        };
        tasks
    }

    /// One of the two installs ended
    pub(super) fn install_done(&mut self, outcome: Outcome) -> Task<Message> {
        if let Install::Running {
            apps,
            tools,
            pending,
            failed,
        } = &mut self.install
        {
            *pending = pending.saturating_sub(1);
            if let Some(Err(failure)) = outcome {
                failed.get_or_insert(failure);
            }
            if *pending == 0 {
                let retry = Message::InstallAgain(std::mem::take(apps), std::mem::take(tools));
                match failed.take() {
                    Some(failure) => {
                        self.install = Install::Failed;
                        self.fail(tr(INSTALL), failure, retry);
                    }
                    None => self.install = Install::Done,
                }
            }
        }
        check_apps()
    }

    /// "Try again" on the card of an install that did not work
    pub(super) fn install_again(&mut self, apps: Vec<String>, tools: Vec<usize>) -> Task<Message> {
        // What is still missing
        let apps = apps
            .into_iter()
            .filter(|app| !self.installed.contains(app))
            .collect();
        let tools = tools
            .into_iter()
            .filter(|i| {
                dev_tools()
                    .nth(*i)
                    .is_some_and(|tool| !self.tool_installed(*i, tool))
            })
            .collect();
        Task::batch(self.start_install(apps, tools))
    }

    /// Progress of the chosen apps and tools: (installed, all)
    pub(super) fn install_count(&self) -> Option<(usize, usize)> {
        let Install::Running { apps, tools, .. } = &self.install else {
            return None;
        };
        let tools_done = tools
            .iter()
            .filter(|i| {
                dev_tools()
                    .nth(**i)
                    .is_some_and(|tool| self.tool_installed(**i, tool))
            })
            .count();
        let apps_done = apps
            .iter()
            .filter(|app| self.installed.contains(*app))
            .count();
        Some((apps_done + tools_done, apps.len() + tools.len()))
    }

    /// What installs, in the bottom bar of the pages that start it: the
    /// first-boot apps on the first page, the chosen apps on the apps
    /// page. A line of text over a bar, as high as the buttons beside it,
    /// so that the page above keeps all its room (a card under the content
    /// made these pages scroll). The last page lists it with what is done.
    pub(super) fn footer_progress<'a>(&'a self, body: &Body) -> Option<Element<'a, Message>> {
        let (label, (done, all)) = match body {
            Body::Origin => (
                "Installing your apps: {} of {}",
                self.preinstall_progress()?,
            ),
            Body::Profiles | Body::Essentials(_) => ("Installing: {} of {}", self.install_count()?),
            _ => return None,
        };
        let progress = if all == 0 {
            0.0
        } else {
            done as f32 / all as f32
        };
        let title = fill(&fill(tr(label), &done.to_string()), &all.to_string());
        Some(
            widget::column::with_capacity(2)
                .spacing(6)
                .align_x(Alignment::Center)
                .push(crate::style::caption(title).wrapping(Wrapping::None))
                .push(widget::determinate_linear(progress).width(Length::Fixed(FOOTER_BAR)))
                .apply(widget::container)
                .center_x(Length::Fill)
                .into(),
        )
    }

    /// A category's tile: what is chosen or installed in it, and the
    /// button that opens its list
    pub(super) fn tile<'a>(&'a self, n: usize) -> Element<'a, Message> {
        let running = matches!(self.install, Install::Running { .. });
        apps::tile(
            &CATEGORIES[n],
            apps::tile_caption(&CATEGORIES[n], &self.picks[n], &self.category_installed(n)),
            (!running).then_some(Message::Sub(Some(n))),
        )
    }

    /// A category's apps by group, each with its checkbox (the installed
    /// ones ticked and gray: the tour only installs), and what to know (its
    /// title and the way back are the page's, tour_frame.rs)
    pub(super) fn category_list(&self, n: usize) -> Vec<Element<'_, Message>> {
        let category = &CATEGORIES[n];
        let installed = self.category_installed(n);
        let mut ticked = installed.clone();
        ticked.extend(self.picks[n].iter().copied());
        let rows = apps::checklist(
            category,
            &ticked,
            |i, tool| !installed.contains(&i) && apps::available(tool),
            move |i, on| Message::Pick(n, i, on),
        );
        let brew = Path::new(devtools::BREW).exists();
        let mut notes: Vec<&str> = Vec::new();
        if !installed.is_empty() {
            notes.push(tr("Ticked and gray: already installed."));
        }
        if n == DEVELOPMENT && !brew {
            notes.push(tr("The developer tools can be chosen in a few minutes."));
        } else {
            let nvidia = (self.computer.as_ref()).is_some_and(|computer| computer.nvidia.is_some());
            notes.extend(apps::category_notes(n, nvidia));
        }
        vec![section(rows), apps::notes(&notes)]
    }
}

/// What is installed, read again off the window's thread
pub(super) fn check_apps() -> Task<Message> {
    blocking(
        || {
            (
                system::installed_apps(),
                brew_installed(),
                system::preinstall_running(),
                web_apps::names(),
            )
        },
        |(apps, brew, running, web_apps)| Message::Apps(apps, brew, running, web_apps),
    )
}
