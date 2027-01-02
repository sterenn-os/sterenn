// Your phone and Help from someone close, used as a person does
// (use_check.rs)

use super::*;
use cosmic::iced::keyboard::key::Named;
use sterenn_apps::host::Host;
use use_check::{Person, gives, on_a_new_account};

fn on(tool: Tool) -> Person<App> {
    let start = tools_start::Start {
        tool: Some(tool),
        then: None,
    };
    Person::<App>::opens(start, SIZE)
}

/// KDE Connect's service, which sees Tom's phone nearby. Whether it is
/// linked is in the file `pair`: 0 no, 1 asked here, 2 asked by the phone,
/// 3 yes
const KDE_CONNECT: &str = r#"
    shift 2
    [ -e "$ROOT/pair" ] || echo 0 > "$ROOT/pair"
    says() { echo "{\"data\":$1}"; }
    case "$*" in
        *announcedName) says '["Office"]' ;;
        *deviceNames*) says '[{"a1":"Tom’s phone"}]' ;;
        *DEVICE\ type|*device\ type) says '"smartphone"' ;;
        *isReachable) says true ;;
        *pairState) says "$(cat "$ROOT/pair")" ;;
        *verificationKey) says '"4F9A12C0"' ;;
        *charge) says 80 ;;
        *isPluginEnabled*) says "[$(cat "$ROOT/notifies" 2> /dev/null || echo true)]" ;;
        *setPluginEnabled*) echo "${*##* }" > "$ROOT/notifies" ;;
        *requestPairing) echo 1 > "$ROOT/pair" ;;
        *acceptPairing) echo 3 > "$ROOT/pair" ;;
        *cancelPairing|*unpair) echo 0 > "$ROOT/pair" ;;
        *mountAndWait) says '[true]' ;;
        *mountPoint) says '["/run/phone"]' ;;
        *getDirectories) says '[{"/run/phone/DCIM/Camera":"Camera"}]' ;;
    esac"#;

/// Waits until a program was started with words that end with `end`
fn waits_for(lea: &mut Person<App>, host: &Host, end: &str) {
    let asked = || host.calls().iter().any(|call| call.ends_with(end));
    let found = (0..use_check::LATE).any(|_| asked() || lea.waits::<()>().is_some());
    assert!(found, "{end} is not in {:#?}", host.calls());
}

/// The time a person takes before the next click
fn rests(lea: &mut Person<App>) {
    for _ in 0..30 {
        lea.waits::<()>();
    }
}

#[test]
fn a_phone_is_linked_then_unlinked() {
    let test = "help_use_tests::a_phone_is_linked_then_unlinked";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::TOOLS);
        use_check::gives_all(host);
        gives(host, "busctl", KDE_CONNECT);
        let mut lea = on(Tool::Phone);
        lea.clicks("iPhone");
        lea.sees("Install LocalSend on the iPhone");
        lea.clicks("Android");
        lea.sees("On the phone, this computer is called “Office”.");
        lea.clicks("Link…");
        lea.sees("Link “Tom’s phone”");
        lea.sees("4F9A 12C0");
        // Not this one after all, then yes, accepted on the phone
        lea.clicks("Cancel");
        rests(&mut lea);
        lea.clicks("Link…");
        lea.sees("4F9A 12C0");
        // (refused on the phone at once)
        host.write("/pair", "0");
        lea.sees("Which phone?");
        rests(&mut lea);
        lea.clicks("Link…");
        lea.sees("4F9A 12C0");
        host.write("/pair", "3");
        lea.sees("Connected. Battery 80%.");

        lea.clicks("Ring");
        lea.clicks_in("Photos of the phone", "Open");
        waits_for(&mut lea, host, "cosmic-files /run/phone/DCIM/Camera");
        waits_for(&mut lea, host, "findmyphone ring");

        lea.clicks("Unlink…");
        lea.sees("It will no longer see this computer. You can link it again later.");
        lea.clicks("Cancel");
        lea.clicks("Unlink…");
        lea.clicks("Unlink");
        lea.sees("Which phone?");

        // The phone asks, and again at once after a no
        host.write("/pair", "2");
        lea.sees("“Tom’s phone” asks to be linked");
        lea.clicks("Refuse");
        lea.sees("Which phone?");
        host.write("/pair", "2");
        lea.sees("“Tom’s phone” asks to be linked");
        lea.clicks("Link");
        lea.sees("Connected. Battery 80%.");
    });
}

/// RustDesk is installed at the first press, then runs until it is stopped
#[test]
fn someone_helps_from_afar() {
    let test = "help_use_tests::someone_helps_from_afar";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::TOOLS);
        use_check::gives_all(host);
        gives(
            host,
            "flatpak",
            r#"app="$HOME/.local/share/flatpak/app/com.rustdesk.RustDesk"
            case $1 in
                install)
                    [ -e "$ROOT/online" ] || { echo "Could not resolve host" >&2; exit 1; }
                    mkdir -p "$app" ;;
                run)
                    while [ -e "$ROOT/held" ]; do sleep 0.1; done
                    [ ! -e "$ROOT/broken" ] || exit 1
                    [ ! -e "$ROOT/slow" ] || : > "$ROOT/opened"
                    : > "$ROOT/runs"
                    [ -e "$ROOT/slow" ] || exit 0
                    while [ -e "$ROOT/runs" ]; do sleep 0.1; done
                    : > "$ROOT/killed"
                    exit 137 ;;
                ps) [ ! -e "$ROOT/runs" ] || echo com.rustdesk.RustDesk ;;
                kill) rm "$ROOT/runs" ;;
            esac"#,
        );
        let mut lea = on(Tool::RemoteHelp);
        lea.sees("Only with someone you know");
        lea.clicks("Start");
        lea.sees("Try again");
        host.write("/online", "");
        lea.clicks("Try again");
        lea.sees("RustDesk is open");
        lea.sees("Accept sharing the screen");
        lea.clicks("Stop the help");
        lea.sees("Receive help");
        waits_for(&mut lea, host, "flatpak kill com.rustdesk.RustDesk");

        // Stopped before RustDesk is there: it does not open afterwards,
        // and its end is not a failure to start
        host.write("/slow", "");
        let held = host.write("/held", "");
        lea.clicks("Start");
        lea.clicks("Stop the help");
        assert!(!host.exists("/opened"));
        std::fs::remove_file(&held).expect("the file");
        lea.sees("Receive help");
        assert!(host.exists("/opened") && !host.exists("/runs"));
        lea.until(|_| host.exists("/killed"));
        let ended = std::time::Instant::now();
        lea.until(|_| ended.elapsed() > std::time::Duration::from_secs(1));
        assert!(!lea.shows("Try again"));

        // One that never comes is not waited for. A machine with much to do
        // can be slow, not three times
        host.write("/broken", "");
        let mut at_once = || {
            rests(&mut lea);
            host.write("/held", "");
            lea.clicks("Start");
            lea.clicks("Stop the help");
            std::fs::remove_file(&held).expect("the file");
            let asked = std::time::Instant::now();
            lea.sees("Receive help");
            asked.elapsed() < std::time::Duration::from_secs(8)
        };
        assert!((0..3).any(|_| at_once()));
        assert!(!lea.shows("Try again"));
    });
}

/// The window closed while RustDesk is installed: it does not open by itself
/// then, and that is what will be said
#[test]
fn no_help_without_the_window() {
    let test = "help_use_tests::no_help_without_the_window";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::TOOLS);
        use_check::gives_all(host);
        let installs = r#"[ "$1" != install ] ||
            while [ -d "$ROOT" ] && [ ! -e "$ROOT/go" ]; do sleep 0.01; done"#;
        gives(host, "flatpak", installs);
        let mut lea = on(Tool::RemoteHelp);
        lea.clicks("Start");
        lea.until(|_| host.calls().iter().any(|call| call.contains("install")));
        let left = lea.leaves_running(host);
        assert!(left.contains("\"more\":true"), "{left}");
        assert!(left.contains("\"title\":\"Get help from someone close\""));
        host.write("/go", "");
    });
}

/// A computer with 32 GB of memory and an AMD card of 8 GB, where Homebrew
/// is Léa's
fn a_strong_computer(host: &Host) {
    host.write(crate::devtools::BREW, "");
    host.write("/proc/meminfo", "MemTotal:       32594324 kB\n");
    let card = "/sys/class/drm/card1/device";
    host.write(&format!("{card}/vendor"), "0x1002\n");
    host.write(&format!("{card}/mem_info_vram_total"), "8573157376\n");
}

/// The AI assistant, from the choice of a model to its removal. Its setup
/// goes on beside the window, which reads how far it is
#[test]
#[cfg_attr(
    not(target_arch = "x86_64"),
    ignore = "the assistant is for x86_64 only"
)]
fn an_assistant_is_set_up_and_removed() {
    let test = "help_use_tests::an_assistant_is_set_up_and_removed";
    on_a_new_account(test, |host| {
        const GRANITE: &str = crate::ai::MODELS[1].reference;
        i18n::init(&i18n::TOOLS);
        use_check::gives_all(host);
        a_strong_computer(host);
        gives(
            host,
            "systemd-run",
            "echo 'Failed to connect to bus' >&2; exit 1",
        );
        let state = crate::system::home().join(".local/state/sterenn-ai/state");
        std::fs::create_dir_all(state.parent().expect("a folder")).expect("its folder");
        // (1: a program that is there for as long as the test)
        let says = |step: &str| {
            let text = format!("pid=1\nmodel={GRANITE}\nstep={step}\n");
            std::fs::write(&state, text).expect("its state");
        };
        // For those who ask for the technical details
        let mut lea = on(Tool::Advanced);
        lea.clicks("Show technical details");
        assert!(lea.presses_named("When something is wrong"));
        lea.clicks("Get help");
        lea.clicks_in("AI assistant", "Set up…");
        lea.sees("Pick a model.");
        lea.sees("Recommended for this computer’s memory (32 GB) and graphics card (8 GB).");
        let slow = |text: &String| text.ends_with("Slow here: quick with a 12 GB graphics card.");
        assert_eq!(lea.texts().iter().filter(|text| slow(text)).count(), 1);
        lea.clicks("Granite 4.2 8B");
        lea.sees("To download: Granite 4.2 8B (5.3\u{a0}GB) and the assistant.");
        // It does not start: the model can be chosen again
        lea.clicks("Install");
        lea.sees("“Install” did not work");
        lea.clicks("Close");
        lea.clicks("Ministral 3 14B");
        lea.sees("To download: Ministral 3 14B (9.1\u{a0}GB) and the assistant.");
        lea.clicks("Granite 4.2 8B");
        gives(host, "systemd-run", "");
        lea.clicks("Install");
        lea.sees("Installing the assistant");
        waits_for(
            &mut lea,
            host,
            &format!("sterenn-ai-assistant setup {GRANITE}"),
        );
        says("tools");
        lea.sees("Goose, llmman and the read-only tools, with Homebrew.");
        says("model\ndone=2200000000\ntotal=5350000000");
        lea.sees("Downloading Granite 4.2 8B");
        lea.sees("41% · 2.2\u{a0}GB of 5.3\u{a0}GB");
        says("failed\nerror=download");
        lea.sees("The download did not finish. Check the connection, then try again.");
        lea.clicks("Install");
        says("engine");
        lea.sees("Starting Granite 4.2 8B");
        says("ready");
        lea.sees("Ready, with Granite 4.2 8B");
        lea.sees("In use. Pick another model to change.");
        lea.clicks("Open");
        waits_for(&mut lea, host, "sterenn-ai-assistant open");

        // Its removal asks first, and says when it does not work
        gives(
            host,
            "sterenn-ai-assistant",
            "echo 'Permission denied' >&2; exit 1",
        );
        lea.clicks("Remove…");
        lea.sees("Remove the AI assistant?");
        lea.clicks("Cancel");
        lea.clicks("Remove…");
        lea.clicks("Remove");
        lea.sees("“Remove” did not work");
        std::fs::remove_file(&state).expect("its state");
        gives(host, "sterenn-ai-assistant", "");
        lea.clicks("Try again");
        lea.sees("To download: Granite 4.2 8B (5.3\u{a0}GB) and the assistant.");
        lea.presses(Named::Escape);
        lea.sees("An AI on this computer. Nothing you type leaves it.");
    });
}
