// Your phone and Help from someone close, used as a person does
// (use_check.rs)

use super::*;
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
                run) : > "$ROOT/runs" ;;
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
    });
}
