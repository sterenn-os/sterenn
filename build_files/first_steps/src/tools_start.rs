// What Control Center opens on, from its command line: a tool's page
// (`--tool NAME`), and what the quick menu found inside a page (`--found`):
// a kind of apps, its list open, or the computer's name, its Rename dialog
// open (quick.rs).

use crate::overview;
use crate::tool_list::Tool;

/// Where the window opens
#[derive(Debug, Default)]
pub struct Start {
    pub tool: Option<Tool>,
    /// Then this, once the window is there
    pub then: Option<overview::Message>,
}

/// The option for a kind of apps of Install apps: `--found apps:N`, N its
/// index in apps::CATEGORIES
pub fn apps_option(n: usize) -> String {
    format!("apps:{n}")
}

/// The option for the computer's name
pub const NAME_OPTION: &str = "name";

pub fn from_args(args: &[String]) -> Start {
    let options = args.get(1..).unwrap_or_default();
    let found = options
        .iter()
        .position(|arg| arg == "--found")
        .and_then(|at| options.get(at + 1))
        .and_then(|found| {
            if found == NAME_OPTION {
                return Some(overview::Message::Rename);
            }
            let n = found.strip_prefix("apps:")?.parse().ok()?;
            (n < crate::apps::CATEGORIES.len()).then_some(overview::Message::Apps(n))
        });
    match found {
        // (tools.rs opens the page they are on)
        Some(then) => Start {
            tool: None,
            then: Some(then),
        },
        None => Start {
            tool: first_tool(args),
            then: None,
        },
    }
}

/// The tool the window opens on (None: The essentials), from its options
fn first_tool(args: &[String]) -> Option<Tool> {
    // Run as /usr/libexec/sterenn-updates (a link): Update
    if args
        .first()
        .is_some_and(|name| name.ends_with("sterenn-updates"))
    {
        return Some(Tool::Update);
    }
    let options = args.get(1..).unwrap_or_default();
    if let Some(name) = options
        .iter()
        .position(|arg| arg == "--tool")
        .and_then(|at| options.get(at + 1))
    {
        // (Parental controls is an app of its own, not a page)
        return Tool::ALL
            .into_iter()
            .find(|tool| tool.name() == name && *tool != Tool::Parental);
    }
    // The Updates launcher's option, and the tour's "Bring your things"
    // (Change computers, choosing a settings file: more.rs)
    options.iter().find_map(|arg| match arg.as_str() {
        "--updates" => Some(Tool::Update),
        "--restore" => Some(Tool::Transfer),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(options: &[&str]) -> Start {
        let args: Vec<String> = std::iter::once("sterenn-tools")
            .chain(options.iter().copied())
            .map(str::to_owned)
            .collect();
        from_args(&args)
    }

    #[test]
    fn opens_what_was_asked() {
        assert_eq!(start(&["--tool", "update"]).tool, Some(Tool::Update));
        assert_eq!(start(&["--tool", "parental"]).tool, None);
        assert_eq!(start(&["--restore"]).tool, Some(Tool::Transfer));
        assert!(matches!(
            start(&["--found", NAME_OPTION]).then,
            Some(overview::Message::Rename)
        ));
        assert!(matches!(
            start(&["--found", &apps_option(2)]).then,
            Some(overview::Message::Apps(2))
        ));
        // An index that is not there: the window opens as usual
        assert!(start(&["--found", "apps:999"]).then.is_none());
        assert!(start(&[]).then.is_none() && start(&[]).tool.is_none());
    }
}
