// Parental controls: the people's accounts on this computer, as the
// parent's window lists them (parental.rs), and the user name made for a
// new child's account.

use super::*;

#[derive(Clone, Debug, Default)]
pub(super) struct Account {
    pub(super) user: String,
    /// The full name, or the user name
    pub(super) name: String,
    pub(super) admin: bool,
    pub(super) rules: Option<Rules>,
    /// The file of the rules is damaged: those of a new child apply
    pub(super) damaged: bool,
    pub(super) usage: Usage,
    pub(super) extra: Vec<parental_rules::Grant>,
    /// A child's requests waiting, and the answers of the last two days
    pub(super) requests: parental_requests::Requests,
    pub(super) avatar: Option<widget::image::Handle>,
    /// A child's explorer's missions done, as the parental service keeps them
    pub(super) missions: sterenn_apps::missions_progress::Progress,
}

/// The people's accounts (user ids 1000 and up, with a login shell):
/// administrators (group wheel) first, then the others
pub(super) fn accounts() -> Vec<Account> {
    let getent = |args: &[&str]| {
        std::process::Command::new("getent")
            .args(args)
            .output()
            .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
            .unwrap_or_default()
    };
    let wheel: BTreeSet<String> = getent(&["group", "wheel"])
        .split(':')
        .nth(3)
        .unwrap_or_default()
        .trim()
        .split(',')
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect();
    let mut accounts: Vec<Account> = getent(&["passwd"])
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split(':').collect();
            let (user, uid, gecos, shell) = (
                fields.first()?,
                fields.get(2)?,
                fields.get(4)?,
                fields.get(6)?,
            );
            let uid: u32 = uid.parse().ok()?;
            if !(1000..60000).contains(&uid)
                || shell.ends_with("nologin")
                || shell.ends_with("false")
            {
                return None;
            }
            let name = gecos.split(',').next().unwrap_or_default().trim();
            let avatar = Path::new(AVATARS).join(user);
            let rules = Rules::load(user);
            Some(Account {
                user: (*user).to_owned(),
                name: if name.is_empty() {
                    (*user).to_owned()
                } else {
                    name.to_owned()
                },
                admin: wheel.contains(*user),
                requests: if rules.is_some() {
                    parental_requests::Requests::load(user)
                } else {
                    parental_requests::Requests::default()
                },
                missions: if rules.is_some() {
                    sterenn_apps::missions_progress::summary(user)
                } else {
                    Default::default()
                },
                damaged: rules.is_some() && Rules::damaged(user),
                rules,
                usage: Usage::load(user),
                extra: parental_rules::load_extra(user),
                // No picture of their own: COSMIC's default one (our
                // planet), as on the login screen
                // (shown at 96 px at most, sharp at twice the scale)
                avatar: style::round_picture(&avatar, 192)
                    .or_else(|| style::round_picture(&Path::new(FACES).join(DEFAULT_FACE), 192)),
            })
        })
        .collect();
    accounts.sort_by_key(|a| crate::i18n::fold(&a.name));
    accounts
}

/// A user name from a person's name: "Léa Martin" -> "lea-martin", with a
/// number after it when an account has that name already: one of `taken`
/// (the accounts shown), or any other account of the computer
pub(super) fn user_from_name(name: &str, taken: &[String]) -> String {
    free_user_name(name, |user| {
        taken.iter().any(|taken| taken == user)
            || std::process::Command::new("getent")
                .args(["passwd", user])
                .status()
                .is_ok_and(|status| status.success())
    })
}

/// The user name made from a person's name, numbered until `taken` says
/// that no account has it
fn free_user_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut base = String::new();
    for c in name.to_lowercase().chars() {
        let c = match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ą' => 'a',
            'ç' | 'ć' => 'c',
            'è' | 'é' | 'ê' | 'ë' | 'ę' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ł' => 'l',
            'ñ' | 'ń' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            'ß' | 'ś' => 's',
            'ź' | 'ż' => 'z',
            c if c.is_ascii_alphanumeric() => c,
            _ => '-',
        };
        if c != '-' || !base.ends_with('-') {
            base.push(c);
        }
    }
    let mut base = base.trim_matches('-').to_owned();
    base.truncate(24);
    if !base.starts_with(|c: char| c.is_ascii_lowercase()) {
        base = format!("child{base}");
    }
    let base = base.trim_end_matches('-').to_owned();
    let mut user = base.clone();
    let mut n = 2;
    while taken(&user) {
        user = format!("{base}{n}");
        n += 1;
    }
    user
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the helper accepts as an account name (sterenn-parental-helper)
    fn accepted(user: &str) -> bool {
        let mut chars = user.chars();
        chars
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
            && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
            && user.len() <= 32
    }

    #[test]
    fn makes_a_user_name_from_a_name() {
        let user = |name: &str| free_user_name(name, |_| false);
        assert_eq!(user("Léa Martin"), "lea-martin");
        assert_eq!(user("  Zoé  "), "zoe");
        assert_eq!(user("Łucja Wąż"), "lucja-waz");
        assert_eq!(user("Jean--Luc O'Neil"), "jean-luc-o-neil");
        assert_eq!(user("Strauß"), "straus");
        assert_eq!(user("Ñandú Çelik"), "nandu-celik");
        // A name must start with a letter
        assert_eq!(user("3 petits"), "child3-petits");
        // Nothing left of it (another alphabet, no name)
        assert_eq!(user("张伟"), "child");
        assert_eq!(user(""), "child");
        assert_eq!(user("---"), "child");
        // Cut short, never on a dash
        assert_eq!(
            user("Maximilian Alexander von Hohenzollern"),
            "maximilian-alexander-von"
        );
        assert_eq!(
            user("abcdefghijklmnopqrstuvw xyz"),
            "abcdefghijklmnopqrstuvw"
        );
    }

    #[test]
    fn numbers_a_user_name_already_taken() {
        // The accounts are given: the computer's own are not looked at
        let user = |taken: &[&str]| free_user_name("Léa", |user| taken.contains(&user));
        assert_eq!(user(&["lea"]), "lea2");
        assert_eq!(user(&["lea", "lea2", "lea3"]), "lea4");
        assert_eq!(user(&["leo"]), "lea");
    }

    /// Whatever is typed, the helper accepts the name made from it
    #[test]
    fn makes_names_the_helper_accepts() {
        let long = "x".repeat(200);
        for name in [
            "Léa Martin",
            "",
            " ",
            "张伟",
            "3 petits",
            "Jean--Luc O'Neil",
            "root; reboot",
            "../../etc/passwd",
            "$(id)",
            "-rf",
            "A\tB\nC",
            "Émile 🚀",
            long.as_str(),
        ] {
            let user = free_user_name(name, |_| false);
            assert!(accepted(&user), "the name made from {name:?} is refused");
        }
    }
}
