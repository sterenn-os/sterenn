"""The journeys that only run once a week (tests/system/evening.sh and
versions.sh)."""
import json
import time

from computer import STATUS, Wrong
from person import CHILD, CHILD_NAME, CHILD_PASSWORD, OURS, PARENT, PARENT_NAME, PARENT_PASSWORD, start
from screen import Missing

# A page kept for tests like these (RFC 2606)
BLOCKED_SITE = "example.com"


# --- Nobody at the computer


def away_from_the_computer(person):
    """Nobody is there any more: the screen goes off and the session locks by
    itself. Its password opens it again."""
    screen, computer = person.screen, person.computer
    session = computer.does(f"loginctl show-user {PARENT} -p Display --value")
    locked = f"loginctl show-session {session} -p LockedHint --value | grep -qx"
    # (half a minute, in place of a quarter of an hour)
    settings = f"/home/{PARENT}/.config/cosmic/com.system76.CosmicIdle/v1"
    computer.does(f"runuser -u {PARENT} -- sh -c 'mkdir -p {settings} && echo \"Some(30000)\" > {settings}/screen_off_time'")
    computer.expects("the session does not lock by itself", f"{locked} yes", 120)
    computer.does(f"rm {settings}/screen_off_time")
    screen.press("shift")
    screen.see(PARENT_NAME)
    screen.shot("locked-by-itself")
    screen.type(PARENT_PASSWORD)
    screen.press("ret")
    computer.expects("the password does not open the session again", f"{locked} no")


# --- A child's evening


def child_has(person, **rules):
    """The child's account, with these rules and no others."""
    computer = person.computer
    none = {"limit": {"enabled": False, "weekdays": 120, "weekend": 120},
            "bedtime": {"enabled": False, "start": 1230, "end": 420}, "web_filter": False}
    text = json.dumps({**none, **rules}) + "\n"
    helper = "/usr/libexec/sterenn-parental-helper"
    if computer.run(f"id {CHILD}")[0]:
        computer.does(f"{helper} set {CHILD}", text)
    else:
        computer.does(f"{helper} add-child {CHILD} {CHILD_NAME}", f"{CHILD_PASSWORD}\n{text}")
        # (its tour is another journey's)
        computer.does(f"rm -f /home/{CHILD}/.config/sterenn/first-steps-pending")
    computer.expects("the child has no rules", f"/usr/libexec/sterenn-parental-daemon status | grep -q '^{CHILD}: '")


def has_used(computer, seconds):
    """The child's screen time today."""
    today = json.dumps({"date": computer.does("date +%F"), "weekday": int(computer.does("date +%u")), "seconds": seconds})
    computer.does(f"cat > /var/lib/sterenn/parental-controls/{CHILD}.json", f'{{"today":{today}}}')


def child_is_sent_away(person, reason, until):
    """The child's session closes by itself, and no other opens."""
    screen, computer = person.screen, person.computer
    screen.see(CHILD_NAME, within=240)
    computer.expects("the child's session is still open", f"! pgrep -u {CHILD} -x cosmic-panel")
    screen.shot("child-sent-away")
    child_is_refused(person, reason, until)


def child_is_refused(person, reason, until):
    """The login screen opens no session to the child, and says why."""
    screen, computer = person.screen, person.computer
    screen.click(CHILD_NAME, up=50)
    screen.still()
    screen.type(CHILD_PASSWORD)
    screen.press("ret")
    screen.see(reason)
    screen.reads(until)
    screen.shot("login-refused")
    computer.does(f"! pgrep -u {CHILD} -x cosmic-panel")


def blocked_site(person):
    """A site not among those allowed: the child asks for it, a parent allows
    it, and it opens."""
    screen, computer, t = person.screen, person.computer, person.t
    child_has(person, web_filter=True, sites={"allowed": ["sterenn-os.org"], "only_allowed": True})
    person.switches_user()
    person.logs_in(CHILD_NAME, CHILD, CHILD_PASSWORD)
    # (what its filter is asked is erased as soon as it is read)
    computer.does("systemd-run --quiet --unit=asked sh -c 'exec tail -q -F /run/sterenn/parental-dns/*.log > /run/asked 2>&1'")
    person.opens("org.mozilla.firefox")
    person.goes_to(BLOCKED_SITE)
    # (letters told from what is around them: beside the browser's dark page,
    # those of the notification are lost)
    screen.on_black = True
    try:
        screen.see(t("The site {} is not allowed", BLOCKED_SITE), within=60)
        screen.shot("site-refused")
        screen.click(t("Ask a parent"))
    except Missing:
        # Another one that it was told of in its place?
        print(computer.run("grep -F 'query[A]' /run/asked | cut -c 8-90;"
                           f" cat /var/lib/sterenn/parental-*/{CHILD}.refused /var/lib/sterenn/parental-*/{CHILD}.blocked")[1], flush=True)
        raise
    finally:
        screen.on_black = False
        computer.run("systemctl stop asked.service")
    screen.see(t("Request sent"))
    screen.shot("site-asked")
    person.closes_everything()
    person.switches_user()
    person.logs_in(PARENT_NAME, PARENT, PARENT_PASSWORD)
    person.opens(f"{OURS}.ParentalControls")
    screen.see(BLOCKED_SITE)
    screen.shot("request")
    screen.click(t("Allow…"))
    screen.see(start(t("Allow {what} for {name}?").replace("{what}", BLOCKED_SITE).replace("{name}", CHILD_NAME)))
    screen.shot("request-allowed")
    screen.click(t("Allow"))
    person.gives_password(f"{OURS}.parental.manage", CHILD_NAME)
    computer.expects("the site is not allowed", f"grep -qF {BLOCKED_SITE} /run/sterenn/parental-dns/$(id -u {CHILD}).conf", 60)
    person.switches_user()
    person.logs_in(CHILD_NAME, CHILD, CHILD_PASSWORD)
    screen.shot("child-told")
    person.opens("org.mozilla.firefox")
    person.goes_to(BLOCKED_SITE)
    screen.see("Example Domain", within=60)
    screen.shot("site-opens")


def closing(t):
    """The two sentences of the warning: a word of one can be misread."""
    closes, save = t("Your session closes at {}. Save your work.").split(". ")
    return start(closes), save


def end_of_screen_time(person):
    """The last minutes of the day's screen time: the child is warned, the
    session closes, and no other opens before tomorrow."""
    screen, computer, t = person.screen, person.computer, person.t
    child_has(person, limit={"enabled": True, "weekdays": 60, "weekend": 60})
    # Four minutes and a half are left
    has_used(computer, 3330)
    person.switches_user()
    person.logs_in(CHILD_NAME, CHILD, CHILD_PASSWORD)
    screen.see(*closing(t), within=90)
    screen.shot("time-warning")
    screen.see(t("{} left", "1 min"), within=300)
    screen.shot("time-last-warning")
    child_is_sent_away(person, t("Screen time is over for today."), t("You can log in again tomorrow."))


def bedtime(person):
    """The same, for the hour to go to bed."""
    screen, computer, t = person.screen, person.computer, person.t
    minute = sum(int(part) * unit for part, unit in zip(computer.does("date +%H:%M").split(":"), (60, 1)))
    hours = {"start": (minute + 6) % 1440, "end": (minute + 246) % 1440}
    child_has(person, bedtime={"enabled": True, "start_weekend": hours["start"], **hours})
    person.switches_user()
    person.logs_in(CHILD_NAME, CHILD, CHILD_PASSWORD)
    screen.see(*closing(t), within=90)
    screen.shot("bedtime-warning")
    screen.see(t("{} left", "1 min"), within=360)
    clock = f"{hours['end'] // 60:02}:{hours['end'] % 60:02}"
    child_is_sent_away(person, t("It is bedtime."), t("You can log in again at {}.", clock))


def next_morning(person):
    """The screen time that was over starts anew with the day. (the last one
    of its evening: the clock stays ahead)"""
    screen, computer, t = person.screen, person.computer, person.t
    child_has(person, limit={"enabled": True, "weekdays": 60, "weekend": 60})
    has_used(computer, 3600)
    person.switches_user()
    child_is_refused(person, t("Screen time is over for today."), t("You can log in again tomorrow."))
    computer.does("timedatectl set-ntp false && date -s 'tomorrow 10:00'")
    person.logs_in(CHILD_NAME, CHILD, CHILD_PASSWORD)
    screen.shot("next-morning")
    computer.expects("the day before still counts",
                     f"/usr/libexec/sterenn-parental-daemon status | grep -q '^{CHILD}: used [0-9]\\{{1,3\\}}s, allowed 3600s'")


# --- Another version of the system, and back


def tool(person, title):
    """A page of Control Center, found by its name."""
    screen, t = person.screen, person.t
    person.opens(f"{OURS}.Tools")
    screen.click(t("What do you want to do?"))
    screen.type(title.lower())
    screen.press("ret")
    screen.see(title)


def waits_for_the_download(person, image, minutes=40):
    """Until that image waits for the restart. (someone moves the mouse now
    and then: the screen stays on)"""
    ready = (f"{STATUS} | jq -e '.status.staged.image.image.image // \"\" | endswith(\"/{image}\")'"
             " && ! pgrep -f ^/usr/bin/bash./usr/libexec/sterenn-updates-helper")
    for minute in range(1, minutes + 1):
        person.screen.move(900 + minute % 2, 1000)
        try:
            return person.computer.expects(f"{image} is not ready after {minute} min", ready, within=60)
        except Wrong:
            if minute == minutes:
                raise


def restarts_from_there(person, name, meanwhile=None):
    """"Restart", in the window. Then the same person logs in again."""
    screen, computer, t = person.screen, person.computer, person.t
    screen.shot(f"{name}-ready")
    screen.click(t("Restart"))
    screen.see(start(t("The computer restarts now. Save your work first.")))
    computer.restarts(lambda: screen.click(t("Restart now")), meanwhile)
    # (it is chosen already: the last one who logged in)
    screen.see(PARENT_NAME, within=120)
    screen.still()
    screen.type(PARENT_PASSWORD)
    screen.press("ret")
    computer.expects("no session after the restart", f"pgrep -u {PARENT} -x cosmic-panel", 120)
    screen.shot(f"{name}-started")


def family_is_whole(person, when, *folders):
    if not person.computer.calls("family_kept", when, *folders):
        raise Wrong(f"something that the family set up is lost {when}")


def family_moves_in(person):
    """What a family sets up on its computer (tests/vm-family.sh)."""
    if not person.computer.calls("family_arrives"):
        raise Wrong("the family is not set up")
    person.computer.came_with = person.computer.version()


def new_features_early(person):
    """The switch that follows the other channel."""
    screen, computer, t = person.screen, person.computer, person.t
    early = t("Get new features early")
    tool(person, early)
    screen.click(early)
    person.gives_password(f"{OURS}.updates.manage", early)
    screen.shot("early-download")
    waits_for_the_download(person, "sterenn:testing")
    screen.see(t("Takes effect at the next restart"))
    restarts_from_there(person, "early")
    if not computer.version()[0].endswith("/sterenn:testing"):
        raise Wrong(f"the computer runs {computer.version()[0]}, not testing")
    family_is_whole(person, "with new features early")


def goes_back(person):
    """Back to the version before, with the button."""
    screen, computer, t = person.screen, person.computer, person.t
    tool(person, t("Go back"))
    screen.shot("go-back")
    screen.click(t("Go back to it"))
    person.gives_password(f"{OURS}.updates.manage", start(t("Going back at the next restart")))
    restarts_from_there(person, "go-back")
    if computer.version() != computer.came_with:
        raise Wrong(f"the computer runs {computer.version()}, not {computer.came_with}")
    # (the rest of /etc goes back too, as the page says)
    family_is_whole(person, "after going back", "var/home/marie", "var/lib/sterenn/parental-rules")


def back_from_early(person):
    goes_back(person)


def back_from_nvidia(person):
    goes_back(person)


def allows_the_driver(person):
    """The firmware's blue screen, as the page tells: the key of the driver
    is accepted with the password that it gave."""
    screen = person.screen
    # (its menu waits: there is no time to miss)
    screen.see("Enroll MOK", within=180)
    screen.shot("driver-key")
    # (its small boxes are not read) "Enroll MOK", then "Continue" after the
    # one key, then "Yes"
    for _ in range(3):
        screen.press("down")
        screen.press("ret")
        time.sleep(3)
        screen.shot("driver-key")
    screen.type("sterennos")
    screen.press("ret")
    # "Reboot" comes first in the last menu
    screen.see("Perform MOK management")
    screen.shot("driver-key-accepted")
    screen.press("ret")


def nvidia_edition(person):
    """The edition with NVIDIA's driver, on a computer that has such a card
    in its list of devices."""
    screen, computer, t = person.screen, person.computer, person.t
    computer.does("d=/run/journeys-pci/0000:07:00.0 && mkdir -p $d && echo 0x10de > $d/vendor"
                  " && echo 0x030000 > $d/class && echo 0x2786 > $d/device"
                  " && mount --bind /run/journeys-pci /sys/bus/pci/devices")
    tool(person, t("NVIDIA driver"))
    screen.shot("nvidia")
    screen.click(t("Use it"))
    screen.click(t("Switch"))
    person.gives_password(f"{OURS}.updates.manage", t("NVIDIA driver"))
    waits_for_the_download(person, "sterenn-nvidia:stable")
    # (the page then shows the blue screens to come)
    screen.see(t("A blue screen asks for your OK first."))
    screen.shot("nvidia-downloaded")
    # (beside their pictures, the search is read less well)
    screen.click(t("The essentials"))
    tool(person, t("Update"))
    restarts_from_there(person, "nvidia", lambda: allows_the_driver(person))
    if not computer.version()[0].endswith("/sterenn-nvidia:stable"):
        raise Wrong(f"the computer runs {computer.version()[0]}, not the NVIDIA edition")
    computer.does("test -z \"$(mokutil --list-new)\" && mokutil --test-key /etc/pki/akmods/certs/akmods-ublue.der"
                  " | grep -q 'already enrolled'")
    family_is_whole(person, "in the NVIDIA edition")


PARTS = {
    "evening": [away_from_the_computer, blocked_site, end_of_screen_time, bedtime, next_morning],
    "versions": [family_moves_in, new_features_early, back_from_early, nvidia_edition, back_from_nvidia],
}
NEEDS = {
    new_features_early: [family_moves_in],
    back_from_early: [family_moves_in, new_features_early],
    nvidia_edition: [family_moves_in],
    back_from_nvidia: [family_moves_in, nvidia_edition],
}
IMAGES = "https://ghcr.io/token?scope=repository:sterenn-os/sterenn:pull"
SITES = {
    blocked_site: f"https://{BLOCKED_SITE}/",
    new_features_early: IMAGES,
    nvidia_edition: IMAGES,
}
