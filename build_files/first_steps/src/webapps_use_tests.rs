// Web apps, used as a person does (use_check.rs)

use super::*;
use crate::use_check::{self, Person, gives, on_a_new_account};
use crate::{App, SIZE, i18n, tool_list::Tool, tools_start};
use cosmic::iced::keyboard::key::Named;

/// The network, once the file `online` is there: Wikipedia's page and its
/// icon, Netflix's logo. The other sites answer nothing
const CURL: &str = r#"
    [ -e "$ROOT/online" ] || exit 6
    case "$*" in
        *https://wikipedia.org/)
            echo '<title>Wikipedia, the free encyclopedia</title>'
            echo '<meta property="og:site_name" content="Wikipedia">'
            echo '<link rel="icon" type="image/svg+xml" href="/w.svg">'
            printf 'https://www.wikipedia.org/' ;;
        */w.svg|*gstatic.com*netflix*) echo '<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"/>' ;;
        *write-out*) printf '\nhttps://example.org/' ;;
        *) exit 22 ;;
    esac"#;

#[test]
fn a_site_becomes_an_app() {
    let test = "webapps::use_tests::a_site_becomes_an_app";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::TOOLS);
        use_check::gives_all(host);
        gives(host, "curl", CURL);
        gives(
            host,
            "nmcli",
            r#"[ -e "$ROOT/online" ] && echo full || echo none"#,
        );
        let opens = || {
            let start = tools_start::Start {
                tool: Some(Tool::WebApps),
                then: None,
            };
            Person::<App>::opens(start, SIZE)
        };
        let mut lea = opens();
        lea.clicks("Netflix");
        lea.sees("Firefox is missing. Put it back in Repair.");
        let firefox = ".local/share/flatpak/app/org.mozilla.firefox";
        std::fs::create_dir_all(crate::system::home().join(firefox)).expect("Firefox");
        lea.clicks("Close");

        // What is not an address, then a site without a connection
        lea.fills("Another site", "my bank");
        lea.presses(Named::Enter);
        lea.sees("This address does not look right. Type it as in the address bar, for example wikipedia.org.");
        lea.presses(Named::Escape);
        lea.fills("Another site", "wikipedia.org");
        lea.presses(Named::Enter);
        lea.sees("“Add wikipedia.org” did not work");
        host.write("/online", "");
        lea.clicks("Try again");
        lea.sees("Wikipedia");
        lea.clicks_in_message();
        let app = installed().pop().expect("a web app");
        let file = launcher(&app.id);
        let entry = std::fs::read_to_string(&file).expect("its launcher");
        assert!(
            entry.contains("\nName=Wikipedia\n") && entry.contains(" \"https://wikipedia.org/\"\n")
        );
        assert!(icon_file(&app.id).is_some() && profile(&app.id).is_dir());
        let opened = format!("gio launch {}", file.display());
        lea.until(|_| host.calls().contains(&opened));
        drop(lea);

        // The logos of the sites come once there is a connection
        const NETFLIX: &str = "https://www.netflix.com/";
        assert_eq!(cached_icon(NETFLIX), None);
        let mut lea = opens();
        lea.until(|_| cached_icon(NETFLIX).is_some());
        lea.clicks("Also add to the dock");
        lea.clicks("Netflix");
        lea.sees("Added");
        let dock =
            crate::system::config_dir().join("cosmic/com.system76.CosmicAppList/v1/favorites");
        let in_dock = || std::fs::read_to_string(&dock).is_ok_and(|apps| apps.contains("netflix"));
        assert!(in_dock());

        // Removing one asks first: its sign-ins go too
        lea.clicks("Netflix");
        lea.sees("Remove Netflix?");
        lea.clicks("Cancel");
        lea.clicks("Netflix");
        lea.clicks("Remove");
        lea.until(|lea| !lea.shows("Added"));
        lea.until(|_| !in_dock());
        lea.clicks("Wikipedia");
        lea.clicks("Remove");
        lea.until(|lea| !lea.shows("Wikipedia"));
        lea.until(|_| !profile(&app.id).exists() && !file.exists());
        assert!(installed().is_empty());
    });
}
