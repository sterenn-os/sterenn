#!/usr/bin/python3
"""What a program can check of the rules every window of Sterenn OS follows
(docs/interface.md, whose "What the lint checks" lists them all): a name
for each symbol button, the way back, no mouse-only control, switches in
their rows, Escape, Alt + Left and Space in every window, the theme's
colors and titles, no error in a toast, a menu that takes the keyboard, a
Remove that asks first or offers Undo, and more. Run by tests/lint.sh."""

import pathlib
import re
import sys

TEST_MODULE = re.compile(r"#\[cfg\(test\)\]\s*mod\s+\w+\s*\{")

ROOT = pathlib.Path(__file__).resolve().parent.parent
SRC = ROOT / "build_files/first_steps/src"
# The wizards, whose steps keep Back next to Next at the bottom
WIZARDS = {"tour_frame.rs", "parental_add_rules.rs", "parental_code_view.rs",
           "parental_password_view.rs"}
# The chevron: the link above a title (style.rs). The history's and the
# sky's arrows, which change the period or the hour shown, not the page
CHEVRON = {"style.rs", "parental_history.rs", "sky_view.rs", "capsule_view.rs"}
# Windows of a single page: Escape closes them, there is nothing to go back to
ONE_PAGE = {"quick.rs": "the quick menu", "live_start.rs": "the live session's language screen"}
COLOR = re.compile(r"\bColor::(?:from_rgb8?|from_rgba8?|new)\(|\bSrgba?::new\(|\bColor::(?:WHITE|BLACK)\b|\bColor \{\s*r:")
# The white symbol on the accent discs, as the dock draws its buttons
COLOR_OK = {"style.rs"}
# The night sky's chart: a picture, the same in the dark and the light theme
PICTURES = {"sky_chart.rs"}
# Windows whose title is centered in the page, not in style::page_header
CENTERED = {"overview.rs", "parental_ask.rs", "parental_code_view.rs", "parental_family.rs",
            "parental_more_time.rs", "parental_panel.rs", "parental_password_view.rs",
            "style_pages.rs", "tour_windows.rs"}
# The figure that sums up a window's work at the foot of its menu: a page
# header's size, not a page's title
FIGURES = {"downloads_band.rs"}
# What sterenn_apps::quit calls (host.rs), the programs' command-line modes
# (before any window), the service and the downloads' relay
EXITS = {"host.rs", "main.rs", "tools.rs", "parental.rs", "parental_daemon.rs", "sky.rs",
         "capsule.rs", "downloads.rs", "downloads_engine.rs", "downloads_relay.rs",
         "family_keys.rs", "family_link.rs"}
# The marks on icons and the ticks of "all right" (docs/interface.md)
MARKS = {"style_marks.rs"}
# The keys' boxes and the marks keep the toolkit's 12 px text
KEYS_AND_MARKS = {"style.rs"} | MARKS
# The tick: the marks, the chosen tab (style.rs), and Updates' row to keep
# a version, an action rather than a state
TICK_OK = MARKS | {"style.rs", "updates_rollback.rs"}
# A function that only builds the switch of a row its caller wraps:
# (file, function)
SWITCH_HELPERS = {("more.rs", "toggler")}
FN = re.compile(r"^\s*(?:pub(?:\([a-z]+\))? )?fn (\w+)", re.M)
# Known to break the last three rules (an error in a toast, a menu the
# keyboard does not reach, a removal at once): (file, the rule's word). A
# line goes once its window follows the rule. The list never grows.
NOT_YET: set[tuple[str, str]] = set()
ERROR_TOAST = re.compile(r'\btoast\((?:[^;]{0,160}?)\btr\("[^"]*(?:could not|couldn’t|failed|cannot|did not work|is missing|not found|not available)')
REMOVE = re.compile(r'\bbutton::(?:standard|text|custom|suggested)\(\s*(?:text::\w+\()?tr\("(?:Remove|Delete)"\)')
HANDLERS = {path.name: path.read_text() for path in SRC.glob("*.rs")}

errors = []


def fail(path, source, at, message):
    line = source.count("\n", 0, at) + 1
    errors.append(f"{path.relative_to(ROOT)}:{line}: {message}")


for path in sorted(SRC.glob("*.rs")):
    # Not the unit tests (their module, not any line marked for tests)
    source = TEST_MODULE.split(path.read_text(), maxsplit=1)[0]
    name = path.name
    for match in re.finditer(r"\bbutton::icon\(", source):
        chain = source[match.end() :].split(";")[0][:600]
        if ".name(" not in chain:
            fail(path, source, match.start(), "a button with only a symbol needs .name(...)")
    if name not in CHEVRON:
        for match in re.finditer(r'"go-previous-symbolic"', source):
            fail(path, source, match.start(), "the way back is style::up_link, above the title")
    if name not in WIZARDS:
        for match in re.finditer(r'\btr\(\s*"Back(?: to the list)?"', source):
            fail(path, source, match.start(), "only a wizard's step has Back: use style::up_link")
    for match in COLOR.finditer(source) if name not in PICTURES else []:
        if name not in COLOR_OK or "WHITE" not in match.group(0):
            fail(path, source, match.start(), "colors come from the theme (dark and light)")
    if name not in MARKS:
        for match in re.finditer(r"\bStack::new\(", source):
            fail(path, source, match.start(), "a layer over an icon is a mark: style::marked, style::warned")
        for match in re.finditer(r'"emblem-(?:ok|default)-symbolic"', source):
            fail(path, source, match.start(), "all right is style::done_icon, a green tick in a circle")
    if name not in TICK_OK:
        for match in re.finditer(r'"object-select-symbolic"', source):
            fail(path, source, match.start(), "a tick of a state is style::mark, style::done_icon or style::done_tick")
    # The pictures drawn like the dock's buttons are our launchers' icons:
    # a row starts with a symbol, on a disc where it is ours
    for match in re.finditer(r'"sterenn-tour-[a-z-]+"', source):
        fail(path, source, match.start(), "a row starts with a symbol (style::icon_disc), not a launcher's icon")
    # The name of a window is its page's title, not said twice. The shortcuts
    # sheet (main.rs) has no title in its page
    if name != "main.rs":
        for match in re.finditer(r"\.set_header_title\(", source):
            fail(path, source, match.start(), "the page's title says the window's name, not the header bar")
    for match in re.finditer(r"\btext::title[14]\(", source):
        fail(path, source, match.start(), "titles: title2 (a tour's page), title3 (a page header)")
    if name != "style.rs" and name not in CENTERED and name not in FIGURES:
        for match in re.finditer(r"\btext::title3\(", source):
            fail(path, source, match.start(), "a page's title goes through style::page_header")
    # One size of small text in every window (style::caption, 13 px). The
    # toolkit's 12 px only in the keys' boxes and the marks
    if name not in KEYS_AND_MARKS:
        for match in re.finditer(r"\btext::caption(?:_heading)?\(", source):
            fail(path, source, match.start(), "small text is style::caption, style::dim_caption or style::caption_heading")
    # The toolkit's own size, 48 px, is taller than a button: what stands
    # around moves when the spinner comes
    for match in re.finditer(r"\bindeterminate_circular\(\)(?!\s*\.size\()", source):
        fail(path, source, match.start(), "a spinner says its size (.size), or is style::button_at_work")
    if name != "style.rs":
        for match in re.finditer(r"\bwidget::text_input\(", source):
            fail(path, source, match.start(), "a text field is style::text_field, 32 px high")
    if name not in EXITS:
        for match in re.finditer(r"\bprocess::exit\(", source):
            fail(path, source, match.start(), "a window ends through sterenn_apps::quit (lib.rs)")
    # A switch, a tick box or a radio button: the whole row takes the click
    # and the keyboard (style::switch_row, called in the same function)
    starts = [m.start() for m in FN.finditer(source)] + [len(source)]
    for match in re.finditer(r"\bwidget::(?:toggler|checkbox|radio)\(", source):
        begin = max([at for at in starts if at <= match.start()], default=0)
        end = min(at for at in starts if at > match.start())
        function = FN.match(source, begin)
        helper = function and (name, function.group(1)) in SWITCH_HELPERS
        if "switch_row(" not in source[begin:end] and not helper:
            fail(path, source, match.start(), "a switch or a tick box sits in style::switch_row")
    # Accent-colored words are not readable on the translucent window: a
    # link only through style.rs, a text button only as a dialog's third
    # action, the chosen tab's words in the text color
    if name != "style.rs":
        for match in re.finditer(r"\bbutton::link\(", source):
            fail(path, source, match.start(), "a link is style::web_link (a page on the web), else a button")
    for match in re.finditer(r"\bbutton::text\(", source):
        if "tertiary_action(" not in source[max(0, match.start() - 80) : match.start()]:
            fail(path, source, match.start(), "a text button is only a dialog's third action")
    # The accent marks the action a dialog is for: a button that only
    # closes it is a standard one
    for match in re.finditer(r'\bbutton::suggested\(\s*tr\("Close"\)', source):
        fail(path, source, match.start(), "Close is a standard button, never the accent one")
    for match in re.finditer(r"\bsegmented_control::horizontal\(", source):
        if ".style(style::tabs())" not in source[match.end() :].split(";")[0][:400]:
            fail(path, source, match.start(), "tabs and views to pick use .style(style::tabs())")
    for match in re.finditer(r"\b(?:widget::dropdown|mouse_area)\(", source):
        fail(path, source, match.start(), "the keyboard reaches it: style::choices or style::switch_row")
    for match in re.finditer(r"\biced::exit\(", source):
        fail(path, source, match.start(), "a window ends through sterenn_apps::quit (lib.rs)")
    # (a window that the tests make is not one of ours)
    window = not name.endswith("_tests.rs") and re.search(r"\bimpl\b[^{]*\bApplication for\b", source)
    # (an applet's popup is the panel's: it has no window of its own)
    if window and "applet::" not in source:
        if "fn on_escape" not in source:
            fail(path, source, window.start(), "Escape: closes a dialog, then goes back")
        # (page_keys::is_back, or keys of its own such as the tour's pages)
        back = "page_keys::is_back(" in source or ("Button::Back" in source and "ArrowLeft" in source)
        if name not in ONE_PAGE and not back:
            fail(path, source, window.start(), "Alt + Left and the mouse's back button go back")
    # Space presses the focused button, in the page, its dialog and a menu
    # at the side (the panel's own button opens its popup on a press).
    # Toasts::over does it for the page under the toasts
    if window:
        views = {"view_window", "dialog"} | ({"view"} if "applet::" not in source else set())
        for match in FN.finditer(source):
            if match.group(1) not in views:
                continue
            end = min(at for at in starts if at > match.start())
            body = source[match.start() : end]
            if match.group(1) == "dialog":
                if "space_key::in_dialog" not in body:
                    fail(path, source, match.start(), "a dialog keeps the keys it is given: space_key::in_dialog")
            elif not re.search(r"\bspace_key::|\btoasts\.over\(", body):
                fail(path, source, match.start(), "Space presses buttons too: space_key::like_enter")
        if "fn nav_model(" in source and "fn nav_bar(" not in source:
            fail(path, source, window.start(), "the side menu takes Space too: Application::nav_bar")

    # An error never goes in a toast: it is gone before it is read
    # (failure.rs)
    if (name, "toast") not in NOT_YET:
        for match in ERROR_TOAST.finditer(source):
            fail(path, source, match.start(), "an error opens the failure card or dialog (failure.rs), not a toast")
    # A menu over the page: the keyboard goes into it when it opens
    if (name, "popover") not in NOT_YET and "::focus(" not in source:
        for match in re.finditer(r"\bwidget::popover\(", source):
            fail(path, source, match.start(), "a menu over the page gives the focus to its first entry")
    # Remove or Delete: a question first (a dialog), or a toast with Undo
    if (name, "remove") not in NOT_YET:
        for match in REMOVE.finditer(source):
            pressed = re.search(r"\.on_press\((?:\w+::)*Message::(\w+)", source[match.end() : match.end() + 300])
            if not pressed:
                continue
            # Its handler, in the program's own files (board_view.rs: board*.rs),
            # up to the next message's
            program = re.split(r"[_.]", name)[0]
            arm = re.compile(rf"\bMessage::{pressed.group(1)}\b[^=;]*=>")
            handled = []
            for file, text in HANDLERS.items():
                if not file.startswith(program):
                    continue
                for m in arm.finditer(text):
                    body = text[m.end() : m.end() + 900]
                    handled.append(re.split(r"\bMessage::\w+\b[^=;]*=>", body, maxsplit=1)[0])
            if not any(re.search(r"dialog|toast|confirm", body, re.I) for body in handled):
                fail(path, source, match.start(), "a removal asks first (a dialog) or offers Undo (a toast)")

# A filter is computed again each time a window shows the picture
for path in sorted((ROOT / "system_files").rglob("*.svg")):
    if "<filter" in path.read_text(errors="replace"):
        errors.append(f"{path.relative_to(ROOT)}: an SVG filter (a blur): draw it beforehand")

print("\n".join(errors))
print(f"interface: {len(errors)} problem(s) found")
sys.exit(1 if errors else 0)
