# How the apps look and behave

Every window Sterenn OS adds (the tours, Control Center, Parental
controls, their dialogs and the panel applet) follows these rules, so that
a family finds the same gestures and the same sizes everywhere. They follow
COSMIC Settings wherever it has an answer.

A new app, page or dialog follows them from its first version:

1. Its mockup is checked against this page before any code, and shown
   in dark mode, in English, next to the screens it sits among.
2. It uses the shared pieces of `style.rs`, `failure.rs` and `common.rs`
   rather than a look of its own.
3. `tests/check-interface.py` (in the lint) checks what a program can
   check. The rest is checked in review, on the screenshots of the
   virtual machine test.

When a rule does not fit, the rule changes here, for every app at once.

## The window

- A window says its name once: as the title of its page, or not at all where
  each page has a title of its own (Control Center). The header bar stays
  free for the search and a few buttons (Tools also shows, on the left, the
  account it runs in). The shortcuts sheet, whose page has no title, has its
  name in the header bar. The window's own title
  (`set_window_title`: the dock, the workspaces, screen readers) is always
  set. The quick menu, a launcher, shows only its search field,
  whose words ask the question. It opens with the keyboard in that field:
  the arrows pick an entry, Enter runs it, and so does Space while
  nothing is typed. Typed while the field does not have the keyboard,
  words still go to the search. It searches as Control Center does
  (the same results, the same "Search … in the guide" row last), after
  its own actions. At its foot, the same hint as Control Center's results
  says which keys choose and open. Before anything is typed it shows
  eight rows at most, so that it never scrolls: the actions first
  (screenshot, lock, switch user, power off), then Control Center's tools.
  A child's rows are their own (Ask for more time, Make it yours, never
  Parental controls).
- The content is centered, 640 px wide.
- Control Center keeps its tools behind a menu on the left (COSMIC's
  navigation bar, `tools_menu.rs`), which COSMIC hides when the window is
  narrow. An entry opens its tools themselves: the rows of a page of
  tools, or the tool, when it is the only one. Never a home page, nor a
  page that only repeats the menu as links. Tools opens on The essentials,
  what to keep an eye on (each says when it needs you). Your computer is
  the machine itself, Devices what is plugged in or connected to it. A new
  tool goes where people would look for it, never on a page of its own
  for want of a place. Its search field is in the header bar, and its
  results take the page, which comes back once the search is empty.
  Its pages start 16 px under the header bar (`space_s`), so that the
  search field never touches a page's title or its way up. The room comes
  from under the page: its last row may come down to the foot of the menu.
  Typing anywhere starts a search, unless a text field has the focus.
  On a narrow window, the account's role leaves the header bar first, so
  that the search keeps its size.
  When nothing matches, a line says so, above the row that searches the
  guide.
  Under its title, The essentials gives a verdict in one sentence: all is
  well, or how many things need attention (its rows that warn, and what
  the card says of the other pages).
  The menu's last entry, Settings, opens COSMIC Settings in a window of its
  own and leaves the page shown as it is: the dock has no Settings icon.
- Two joined symbols at the end of Control Center's header bar choose
  between the menu, the default, and a page of large tiles in its place
  (`tools_tiles.rs`), 920 px wide: a tile for each of the essentials,
  saying how things are, one for each other entry of the menu and one for
  Settings. What is meant for experienced users has a group of its own,
  apart from the everyday tiles. The page scrolls neither at the default
  size nor in the 693 px that a 1080p screen leaves the window: it has no
  room for a fourth line of tiles. Its header says the most urgent thing to
  do, with its button and Later, which a tile has no room for, and counts
  the others, which their tiles say. When that button asks for an
  administrator's password, it has the padlock and the line under it says
  so, as on the row of the menu. A new entry of the menu goes in one of the groups (a
  test checks that each has its tile).
- At the window's default size, no page scrolls. A scroll bar is fine only
  in rare cases, such as details the user opened on the page (Update's
  Technical details), every optional row shown at once or a child's list
  of applications. A layout is never squeezed to avoid one. Each window's
  tests lay it out at its default size in every language, its pages one
  by one, and fail when one scrolls, a text is cut or a row's caption
  takes two lines (`fits_check.rs`): a new page or window gets its case
  there.
- A window does not get narrower than its pages need in every language:
  Parental controls stops at 664 px, the 640 px of its pages, where a
  child's five tabs still fit, and a margin on each side. Its tests lay out
  a child's page there too, and in the 693 px of height that a 1080p screen
  leaves. Buttons side by side in a row (the days at once) go on to a
  second line rather than being cut.
- Page Up, Page Down, Home and End move the page (`page_keys.rs`).
- Our apps end through `sterenn_apps::quit` (`lib.rs`), never through
  libcosmic's own exit.

### Window sizes

Few widths, so that the windows of the product line up. A window opens as
high as its fullest page in the longest language, with a little room under
it, not higher: `fits_check.rs` refuses a page that no longer fits.

| Window | Default size |
| --- | --- |
| Control Center | 1000 × 760 |
| Parental controls | 760 × 800, the first page of a family of three children fits |
| The tours | 900 × 720, as wide as cosmic-initial-setup |
| The tour's small windows (an installer that does not run here, sending from a phone, bringing your things) | 680 wide, as high as their content |
| More time and Ask a parent, on a child's screen | 480 × 620 |
| The family board | 480 × 760, as high as Control Center |
| Tonight's sky | 760 × 690, as wide as Parental controls |
| Explorer's missions | 760 × 620, as wide as Parental controls |
| Capsule of the day | 760 × 740, as wide as Parental controls |
| Language and keyboard (live session) | 760 × 760, as wide as Parental controls |
| Downloads | 1000 × 760, as Control Center |
| The quick menu | 540 × 660 |
| The keyboard shortcuts | 1120 × 680 |

## A page

- The top of a page is `style::page_header_with`: a picture 44 px wide
  (a symbol on an accent disc in the style of the dock's buttons,
  `style::icon_disc`, or a person's picture, 64 px on a child's pages),
  the title, then a dimmed caption, on the left. A button at its right
  (help, More time…) is lined up with the title. However many lines the
  caption has, the picture, the title and the button stay in the same
  place, the same on every page of a window (`fits_check::look`).
- That button is the page's everyday action, and the only one there. A
  setting done once (the parental code) is a row of the page. An action
  seldom done that ends something (removing a child's rules) goes in a ⋯
  menu beside it ("More actions", as a download's in the Downloads
  window), so that no tab grows for it. It asks before it acts.
- A page that has one thing to say and one button (Parental controls on an
  account that is not a parent's) says it in the middle of the room under
  its title: `style::page_frame_with_one_thing`.
- A tour's page keeps cosmic-initial-setup's layout: a centered title,
  the dots of the steps, then its buttons.
- A tour's last page fits whatever state the computer is in: what is done
  is one row, and what is left to look at on the computer is one row
  ("2 things to look at", Show) as soon as there are two. NVIDIA's driver
  has its own row, always in sight.
- Rows are COSMIC settings sections: the title in semibold
  (`style::row_title`), the caption dimmed under it (`style::dim_caption`),
  the control on the right. A row that only reminds (shortcuts to know)
  has no button: a button opens or tries what the row is about.
- A caption says only what the title does not, in one short line: about
  60 characters at most in English, and one line in every language at the
  window's default size. A row whose title says it all has none
  (`common::two_lines` with an empty caption). A page header's caption is
  one short line too, or none.
- A state, a warning or an error is still said on its row, briefly. What
  explains more (why, how, what else changes) goes in the guide, behind
  the page's help button, not under the option.
- A row that opens a page is a button as wide as its card, lit within
  the card's corners (`style::card_row`).
- A tool that keeps another app open for a while (Get help from someone
  close: RustDesk) has one page with two states. Its first row says where
  things stand and carries the page's one suggested button (Start, then
  Stop the help). "How it works" becomes "Next steps" while the app is
  open. The page never says what it cannot know, such as who is
  connected: the other app's own window says it.
- Tiles use `style::tile_style`, 12 px apart (`space_xs`) in every grid
  of tiles.
- What is picked never looks like the keyboard focus: a picked tile or
  day has a tinted ground (`style::picked_ground`) and an accent border,
  the focus is a ring around the button. A choice without a picture of its
  own (the whole family, on the family board) is a disc without the accent
  color (`style::plain_disc`), or it would look picked.
- A tool in a page of tools is a 56 px row in COSMIC's list box
  (`tools_menu.rs`): a 32 px symbol, its name and its state on one line
  each, the tool's own action (Check now, Set up, Clean up…), then the
  chevron of its page. The whole row opens the tool, and the action does
  the one thing people come for without opening it. A state that warns is in
  the warning color, with Later beside the action to put it aside: a quiet
  button (`style::quiet_button`), so that the row keeps one filled button.
  Only the first warning's action is suggested, and none when the card at
  the top of the page has a button: one suggested button per screen.
- Something new to take or leave (`Summary::Offers`: NVIDIA's driver) has
  the same card on The essentials and in the header of the tiles, after
  every warning, without the warning color, and with No thanks in place of
  Later: it does not come back, and its row stays in its theme. A warning on
  the page keeps the suggested button. The theme's tile says the offer too.
- A row of such a page that is not a tool has the same shape: the first
  steps tour, or a page of COSMIC Settings under the heading In Settings,
  its symbol without the accent disc because it is not ours.
- Under its header, Your computer starts with the computer's name, in a
  block of its own shaped as a row: the name as its title, what it is as
  its caption, Rename… at its right, no chevron. The card comes under it,
  so the name never moves.
- At the top of a page, what is typed opens in a dialog (Rename this
  computer), so that nothing under it moves while typing. The dialog keeps
  its size as it is typed in: the line under its field has two lines of
  room.
- A state on an icon is a mark on its corner (`style::mark`, placed by
  `style::marked` and `style::warned`), 18 px, one look in every app:
  a quiet gray "+" for what can be added, a spinner on the same gray while
  it is added, a green tick for what is already there (added, installed,
  tried), "!" in the warning color for what needs a look. Green says
  "already there" and "all right". The accent color stays for what one
  picks (tick boxes, tabs, a picked tile). A state never replaces the
  symbol of a row: the mark is added to it. The color is never the only
  sign: the symbol changes, and the caption says it too.
- "All right" or "done" in front of a row is the green tick in a circle
  (`style::done_icon`), as big as the list's other symbols. In a list of
  discs, a row done keeps its disc, with the green mark on its edge
  (the tour's last page). On a line of words (a tile's apps already
  there), a small green tick goes before the names (`style::done_tick`).
- How far a message got goes before its caption (`style::delivery_tick`):
  one tick for sent, two for received, both dimmed like the caption, and two
  in green for read. The caption says it in words, with the names when the
  people it was for are not at the same point (the family board).
- A tile says what it holds on one line under its title, cut with an
  ellipsis. The whole sentence goes to screen readers. The tile keeps its
  height however many apps there are (`apps::Says`). Control Center's large
  tiles have room for two lines, and nothing they say is cut.
- Things to add or already there, whatever their number, are tiles with
  their mark, three a line (`style::mark_tile` in `style::tile_grid`): the
  sites of Web apps, the browsers of Downloads. Pressing a tile to add
  adds it. What to do next is one line under the grid, its room kept.
- One of two choices is `style::choice`,
  one of a few `style::choices` (joined buttons on the ground of a
  standard button), never a list that opens: each choice is reached with
  the keyboard, and the focus ring shows on the picked one too. Where
  choosing is all there is to do (More time), Enter presses the suggested
  button when no button or field takes it (`space_key::in_dialog_with`).
- Choices whose names say it all have no caption. Otherwise one short
  line says what the picked one does: it goes under the choices, as high
  as its longest version (`style::one_of`), so that the choices never move
  when another one is picked.
- A switch, a tick box or a radio button sits in `style::switch_row`: the
  whole row takes the click, Tab, Enter and Space.
- A switch's caption never describes both positions ("On: …" / "Off: …").
  A switch that turns a protection off (the automatic updates) says which
  position is recommended in its one line ("Recommended: security fixes
  arrive by themselves."). Turned off, the
  page says so in its first row, with the button that turns it back on,
  and The essentials recalls it a week later (as after Later).
- In a list of apps to install, nothing is ticked in advance: a ticked box
  is an app installed, or one the person chose. The recommended apps carry
  a star, explained under the list (`apps::checklist`, `apps::notes`).
  Next to Apply, Tools says what it will install or remove.
- Each app of those lists says what it is in a few words under its name
  (`apps::WHAT`, one line in every language). The developer tools, known by
  their names, have none, so that their long list does not scroll. Every
  list shows two apps per line.
- A text field is `style::text_field`, 32 px high like the password and
  search fields.
- A page that starts with a field to type in (a new child's name, a site
  to add) puts the keyboard in it when it opens.
- A picture to pick (`style::picture_button`) shows the chosen one with a
  ring on its edge and the keyboard focus with a second ring outside.
  Account pictures to pick are `style::PICTURE` (48 px) in two rows
  (`style::picture_rows`) wherever they are: the tour, Tools' Your picture,
  a new child's account, the child's tour. A person to pick among the
  family (whose files to get back) is the same round button
  (`style::round_button`), with the name below it.
- In those rows, the picture the pointer rests on (150 ms) or the
  keyboard is on shows three times bigger (`style::PICTURE_SHOWN`, 144 px)
  over the page, just above the rows and in line with it (below them when
  the window has no room above). It follows the pointer at once until the
  pointer leaves the rows. The page does not move or scroll for it. It
  takes no click and screen readers do not read it (`picture_preview.rs`).
  A person to pick has none: the name says who it is.
- Pictures to pick under a row's text (a new child's picture) are centered
  in the row, not lined up with its text. The two layouts are cards at the
  end of their row (`style::layout_cards`).
- What needs the user's attention on a first page goes at its top, in
  `style::status_card`: the family check-up, always as high so that the
  rows under it do not move. Under it, the children's requests show one
  card, the oldest request with its two answers: the next one takes its
  place once it is answered, so that the page never grows a list of them
  (it would scroll at the window's default size). In Tools, a tool's warning is on its row.
  Only what needs attention on another page of the menu shows in a card
  at the top of The essentials.
- The row that says where things stand at the top of a page (Update,
  Protect your files, Get help from someone close, the AI assistant) is
  as high in every state: a title and two lines of caption
  (`common::status_text`), its caption written to fit in two lines in
  every language. Nothing under it moves when the state changes: Update's
  version row, with Check now, shows in every state. Only a step that asks
  for a decision with lasting consequences (going back to the previous
  version) may say more.
- Work under way shows in that row as a bar with its figures under it
  (`common::progress_text`): the percentage first, then what is counted
  ("1.2 GB of 2.7 GB"), then the time left once the pace is known
  ("about 3 min left", `common::Pace`). Work counted in steps says its step
  ("Step 3 of 4"), and the bar never goes back under the same title. What
  to know meanwhile goes on the row it is about (leave the drive plugged
  in: the drive's row), never in a note that comes and goes under it.
- What sums up the work of a whole window sits at the foot of its menu,
  above the room on the disk (Downloads' band, `downloads_band.rs`): one
  figure the size of a page's title (the speed, or what holds everything
  back), the bar, its figures as above, then how many run, wait or are
  paused. It shows only while work is under way, and a click on it shows
  the page that lists the work.
- In a list of accounts, "Administrator" goes under the person's name. The
  pictures of the login and lock screens carry no such mark. There, the
  accounts to pick are 64 px and the chosen one, above the password field,
  96 px. Under the field, the room for a message of three lines is kept,
  so that the panel keeps its size (`build_files/greeter/user-switch.patch`).
- Keyboard shortcuts are keycaps (`style::keycap`).
- A command appears only with technical details shown, and only on the
  row whose control does what it does: in a tooltip under the row, a
  moment after the pointer stops on it (`tools_details::with_command`). A
  row without such a command shows none, and a page has no command of its
  own. The one exception is the note of the Development list of Install
  apps, whose readers are developers.

## Symbols and icons

- What starts a row is a symbol of the icon theme: on an accent disc
  (`style::icon_disc`, 32 px) in the tours, in Parental controls and on
  Control Center's pages of tools, alone in a tool's own rows
  (`common::state_icon`). A symbol the theme does not have is drawn on its
  grid, 16 px with lines 2 px wide (`branding/icons/build.py`).
- A person's picture among rows or cards that start with a symbol (the
  first row of Make it yours, a child's request under the check-up of
  Parental controls) is centered on the symbols, even when wider than
  them, and its text stays in line with theirs (`style::on_symbols`).
- An app's own icon stands only for that app: in a list of apps, among the
  apps a tour shows, on its launcher. A folder keeps the icon COSMIC Files
  gives it, and a person their picture.
- Our launchers wear icons of their own (`branding/icons/launchers.py`):
  an object in relief that fills a disc of the accent blue, in white and
  the blues of the logo, with one deep part and a touch of its cyan. None
  looks emptier or fuller than the others of the group, and no two share
  one drawing. The image test refuses a launcher of ours with another
  icon.
- One symbol stands for one thing: a menu entry and the tools of the
  menu's pages each have their own (`tool_list.rs` has the test). A thing
  keeps its symbol wherever it shows: the screen for the display and its
  scale, a disc half dark for the theme, the moon for bedtime, the grid
  for the apps.

## Buttons and links

- Every button, pill and text field is 32 px high, COSMIC's standard
  size. The link above a title is a 32 px target too.
- One suggested (accent) button per screen, for its main action. It can
  sit on a row or a card when that row is the screen's main action (Add…,
  Set up, Download). Every other action on rows, tiles and cards is a
  standard (gray) button. Close is a standard button. Later, which only
  puts a warning aside, is `style::quiet_button`: as big as a standard
  button, its words in the text color, no ground until the mouse is over
  it.
- A grayed main button says, beside it, what it still waits for (Create:
  the name, the password).
- A button whose work is under way keeps its place and its size, grayed,
  with a 16 px spinner instead of its words (`style::button_at_work`).
- A work that succeeded ends once its page has read what changed: the button
  comes back with the new state, never beside the old one. A place whose
  text is not read yet stays empty instead of showing one that may be wrong
  (tests: `Person::never_back`).
- Words in the accent color itself are not readable enough on the
  translucent window (4.2:1 over the default wallpaper), and an account
  that changes its appearance gets them for its links. So on rows, tiles
  and cards, what is pressed is a button. A link is only for a page on the
  web where no button fits (`style::web_link`: its words in the text color,
  the mark of an outside link in the accent color), and for the way up
  (`style::up_link`). Beside a sentence, a link keeps its words on one
  line: the sentence fills the row and wraps. Dialogs keep COSMIC's text
  button for a third action.
- Tabs and views to pick (a child's tabs, History's periods) are
  COSMIC's joined buttons with the chosen one's words in the text color
  (`style::tabs`). Its check mark (`style::Tabs`) and lighter ground say
  which one it is. Each tab is rounded, so that the keyboard's ring
  around one is too. They change what is shown. A setting to pick is
  `style::choices`, filled with the accent color.
- Enter and Space press the button, the tab or the row that has the
  keyboard focus, in every window. COSMIC's widgets only know Enter, so
  each window puts its page in `space_key::like_enter` (Control Center
  its menu and its account button too) and its dialog in
  `space_key::in_dialog`, which also keeps Tab, Enter and Space from what
  is behind it. A text field being typed in keeps Space for its text.
- A double click does what a click does, on every button: its second press
  never falls on what the first one opened (`double_click.rs`), and a
  program starts once (`process::once`).
- A button that shows only a symbol has a name for screen readers and a
  tooltip. The tooltip comes from `sterenn_apps::tip`: libcosmic's own
  leaves what it is around out of the accessibility tree, the name with it.
  The tests read this tree. Screen readers do not get it from libcosmic yet.
  A tooltip does not hide another control from someone who goes to it: one
  that can cover something, even in a narrow window only, shows once the
  pointer has rested on its button (`tip::A_MOMENT`).
- A choice tells screen readers it is the current one
  (`style::chosen_name`, in `style::choices`, `style::picture_button` and
  `style::layout_cards`): COSMIC's buttons say nothing of it.
- "Technical details" is a standard button with a chevron, the same in
  failure cards, failure dialogs, Help and Update.
- A label ends with "…" only when what it opens asks something before the
  action is done (Add…, Change…, More time…). A button that only opens a
  page or another app has none, and neither has a password prompt.
- A button says what it does with a verb (Set limits), and one verb for
  one action everywhere: Change… to change a setting.
- A button that leaves for the web shows the symbol of an outside link
  (`style::web_button`).

## Going back

- One level up is a link above the page's title, naming the page it goes
  back to (`style::up_link`), as in COSMIC Settings: the name in the text
  color, readable on the translucent window, the chevron in the accent
  color, with 16 px under it (`style::below_up_link`). Every page has it,
  a form or a wizard in an app's window too, but an app's first page and a
  page that a menu entry opens: the menu is there. With tiles in place of
  the menu, that page goes back to them. The windows' tests refuse a page
  without its link (`fits_check::look`).
- Alt + Left and the mouse's back button do the same, in every app, and so
  does a form's Cancel, to the left of its main button.
- Escape closes a dialog first, then goes back. On a tour's page, where
  there is nothing to go back to, Escape is Later. Only what shows on top
  closes: under the dialog of something that did not work, another one
  stays, with what was typed in it. A note being written on the family
  board is kept until its window closes, unless Cancel gives it up.
- Leaving while a program works: when leaving stops it, it does (Cancel).
  When it cannot be stopped, such as what a password just confirmed, Cancel
  is greyed, and Escape and Alt + Left do nothing until it ends: a matter of
  seconds. What ends once the person is on another page leaves them there,
  and says when it did not work. When the window is closed meanwhile, the
  work goes on and a notification says how it ended, a step that failed
  before included (`after_close.rs`). Its title names the work without the
  page: the words of its button when they are enough ("Clean up", not
  "Cancel"), the title of its row, or words of its own. Nothing is told of what goes well
  within 3 seconds, nor of what a service of the system does by itself, such
  as an update.
- A wizard (the tour's steps, the parental code's steps, adding a child
  account) keeps Back to the left of Next at the bottom. Adding a child
  account has Cancel there on its first step, and its last step's main
  button names what it does (Create). Its link goes back one step too, and
  names it.
- A wizard inside an app's window keeps one title for every step, and the
  page header's caption says which step shows ("Step 1 of 2: the
  account").
- Work that takes minutes (apps being installed) never holds the page:
  the way back stays open, and the row of the tool and the tile of what
  is at work show a 16 px spinner in place of their chevron, with what it
  does as their caption ("Installing Krita…"). Tools' other pages say it
  in a card at their top (`overview::working_card`).

## Questions and errors

- An action that cannot be undone asks first, in a dialog with Cancel and
  a button that names the action: destructive when something is lost for
  good.
- Something typed that cannot be taken is said under its field, inside its
  row, in the warning color (`style::with_field_error`), until the next
  change. The parental code's and password's steps say it the same way,
  centered under the digits. Under a time's field (Parental controls),
  the room for it is kept, so that the row does not grow when it shows.
- An action that did not work opens the failure card or dialog
  (`failure.rs`).
- A toast only says that something went well, with Undo or Open when
  there is one. It then stays 30 seconds, and Ctrl + Z does what Undo
  does (`toasts.rs`), since the keyboard cannot reach a toast's buttons.
  No toast goes while the pointer is over it.
  In a text field, Ctrl + Z never undoes a setting. A search in the header
  bar goes in `space_key::text_field` for that.
  An error never goes in a toast: it is gone before it is read.
- Every setting of the desktop's look (Make it yours) says its change in a
  toast with Undo. A new change of the same setting takes the place of
  its toast (`common::SettingToasts`), and a press on the choice already
  picked changes nothing and says nothing.

## Texts and colors

- Every text goes through `tr("…")`, in English, and is translated into
  every language of `po/LINGUAS`.
- Sentences are short and end with a period. List items start with a
  capital letter. No text uses a semicolon.
- Text takes one of these styles, never a size of its own. The typeface
  is the desktop's interface font (Open Sans by default).

  | Style | For | Size / line | Weight | Color |
  | --- | --- | --- | --- | --- |
  | `text::title2` | A tour's page title | 29 / 43 px | Semibold | Text |
  | `text::title3` | A page header's title (`style::page_header`) | 24 / 36 px | Bold | Text |
  | `style::row_title` | A row's, a tile's, a section's title | 14 / 21 px | Bold | Text |
  | `text::body` | Sentences, fields, buttons, menus | 14 / 21 px | Regular | Text |
  | `style::dim_title`, `style::dim_text` | A title or words that cannot be picked | 14 / 21 px | Bold, regular | Text at 80% |
  | `style::dim_caption` | A row's caption, a note, a counter, a chart's labels | 13 / 18 px | Regular | Text at 80% |
  | `style::caption` | Small text that must stand out (in a state's color, a picked label) | 13 / 18 px | Regular | Text or a state's color |
  | `style::caption_heading` | A small group's title, the picked one of small labels | 13 / 18 px | Semibold | Text |
  | `style::keycap`, `style::between_keys` | A key's name in its box, "+" and "/" between keys | 12 / 17 px | Regular | Text |
  | `text::monotext` | A command to copy | 14 / 20 px | Monospace | Text |

  Small text is 13 px: at 12 px its small letters are 6 px high on a
  screen at 100%, too few to be sharp. Dimmed text keeps 80% of the
  text color, so that its thin strokes stay dark enough on rows and
  tiles. Technical logs (monospace, 12 px) are the only smaller text.
- Colors come from the COSMIC theme, in dark and in light, and the accent
  stays the theme's. Two exceptions: the white symbol on an accent disc, as the
  dock draws its buttons, and the pictures the apps draw themselves (a web
  app's icon). Symbols come from the icon theme. `style::symbol` keeps
  those shown often.
- The warning color is for what asks for something to be done (a point
  of a check-up, a wrong entry). Time past a limit that only warns is
  something to know: it is in the theme's yellow (`style::over_color`),
  the same on the parental home, a child's page, the history and the
  child's panel. In the light theme, where yellow words cannot be read,
  it is a dark amber mixed from the theme's oranges. The warning color of
  the light theme (`WARNING_LIGHT` in `build_files/theme`) is an amber
  told apart from its red, for people who do not see colors well too.
- An hour goes through `sterenn_core::hours`: `clock` shows it in the 12 or
  24-hour format of the session, `read` takes it as people type it in
  either. A column of hours is wide enough for "12:00 AM".
- A text shown on one line fits in every language. The tests of each window
  measure the texts it shows (`fits_check.rs`), for an administrator and
  for another account. A page is measured with what it shows once read, not
  its title alone, and in each state it can take: the device plugged in or
  not, the app installed or not (`more_states_tests.rs`,
  `tools_backup_states_tests.rs`, `update_states` in
  `tools_fits_tests.rs`). The tests of Tools' menu and
  alerts measure the texts that only show at times
  (`tools_menu_tests.rs`, `overview_tests.rs`).
- Downloads names no website: its texts, examples and pictures say "a web
  page" or "its site", never a video service or a store, and so do the
  guide and the website about it. Only an address the person gave it is
  shown, as it is.
- Screenshots, of the website, the README and the guide, are in dark mode
  and in English.
- Pictures carry no SVG filter: a window would blur them again each time
  it opens. A soft edge is a gradient, or a small picture blurred
  beforehand (`branding/tour/build.py`).

## Motion

Something that moves is rare and short, and tells something that happens
now: a star that a child wins, the first steps that open by themselves for
the first time. Nothing moves to decorate.

- It stops by itself within three seconds, on the page as it always looks,
  and plays once. Nothing is drawn again after it. (A spinner is apart: it
  turns while its work lasts.)
- It holds nothing back. The buttons answer from its first picture, and
  when it takes the place of a page's content, a click or a key shows the
  content at once. A click, Enter or Escape that comes just too late does
  nothing to that content (`double_click.rs`).
- It starts when people can see it: with the window's first picture, or, for
  what they did in another window, once they are back.
- Its clock, its curves and the one place that says whether anything moves
  are in `motion.rs` (COSMIC has no setting for less motion yet). Each
  picture is drawn from the seconds since the start, never from the picture
  before: a slow screen shows fewer of them in the same time.
- The windows' tests see how it ends. The one that plays it gives the time
  itself, and checks that no picture is asked for once it is over.

## What the lint checks

`tests/check-interface.py` refuses:

- A button with only a symbol and no name.
- A drop-down list, or a control only the mouse reaches.
- A way back other than `style::up_link`, and "Back" outside a wizard.
- An app window without Escape, Alt + Left and the mouse's back button
  (a window of a single page needs only Escape).
- A window whose page or side menu Space does not reach
  (`space_key::like_enter`), and a dialog that leaves its keys to the page
  (`space_key::in_dialog`).
- A color written in the code rather than taken from the theme.
- Small text other than `style::caption`, `style::dim_caption` and
  `style::caption_heading` (the keys' boxes and the marks apart).
- A name in the header bar (`set_header_title`) of a window other than the
  shortcuts sheet.
- A title size other than the tour's and the page header's (the figure at
  the foot of a menu is a page header's), and a page title outside
  `style::page_header_with` (centered windows apart).
- A switch, a tick box or a radio button outside `style::switch_row`.
- A mark or a tick made in place: a layer over an icon outside
  `style::marked` and `style::warned`, a "done" tick other than
  `style::done_icon`, `style::done_tick` and `style::delivery_tick`.
- A link other than `style::web_link` and `style::up_link`, a text button
  other than a dialog's third action, and tabs without `style::tabs`.
- A text field other than `style::text_field` (the password and search
  fields apart).
- A spinner without a size: the toolkit's own, 48 px, makes a row grow.
- A window that ends without `sterenn_apps::quit`.
- An SVG filter in a picture of `system_files`.
- A launcher's icon (`sterenn-tour-*`) in front of a row, where a symbol
  goes.
- A toast whose text says something failed ("could not", "failed", "is
  missing").
- A menu over the page (`widget::popover`) in a file that never gives the
  focus to anything.
- A Remove or Delete button whose message neither opens a dialog nor
  shows a toast (with Undo).

The last three have a short list of windows that do not follow them yet
(`NOT_YET`). It only gets shorter.
