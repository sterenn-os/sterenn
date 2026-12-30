// Which accounts are people's, not the system's, in the passwd database:
// those with a box on the family board, that write in the Family folder and
// whose files the backup copies. sterenn-migrate-defaults and
// sterenn-user-defaults go by the same user ids and homes, whatever the shell.

use std::ops::Range;

/// The user ids of people: login.defs' UID_MIN, and below its UID_MAX
pub const IDS: Range<u32> = 1000..60000;

/// A person's account
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Person {
    pub user: String,
    pub uid: u32,
    pub gid: u32,
    /// Its home folder
    pub home: String,
}

/// Whether someone logs in with the account: a person's id, and a real shell
pub fn logs_in(uid: u32, shell: &str) -> bool {
    IDS.contains(&uid) && !shell.ends_with("/nologin") && !shell.ends_with("/false")
}

/// The people's accounts in passwd's lines (`getent passwd`): those someone
/// logs in with, their home under /home
pub fn people(passwd: &str) -> Vec<Person> {
    passwd
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split(':').collect();
            let [user, _, uid, gid, _, home, shell] = fields[..] else {
                return None;
            };
            let uid = uid.parse().ok()?;
            let gid = gid.parse().ok()?;
            (logs_in(uid, shell) && (home.starts_with("/home/") || home.starts_with("/var/home/")))
                .then(|| Person {
                    user: user.to_owned(),
                    uid,
                    gid,
                    home: home.to_owned(),
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_are_told_from_the_system() {
        let passwd = "root:x:0:0:root:/root:/bin/bash\n\
            gdm:x:42:42::/var/lib/gdm:/sbin/nologin\n\
            lea:x:1001:1005:Léa:/var/home/lea:/bin/bash\n\
            tom:x:1000:1000:Tom:/home/tom:/usr/bin/zsh\n\
            gone:x:1002:1002::/var/home/gone:/usr/sbin/nologin\n\
            max:x:1003:1003::/home/max:/usr/bin/false\n\
            demo:x:1004:1004::/var/lib/demo:/bin/bash\n\
            zoe:x:60000:60000::/home/zoe:/bin/bash\n\
            nobody:x:65534:65534:Kernel Overflow User:/:/usr/sbin/nologin\n\
            max:x:1007:x::/home/max:/bin/bash\n\
            paul:x:1006:1006:/home/paul\n";
        let person = |user: &str, uid, gid, home: &str| Person {
            user: user.into(),
            uid,
            gid,
            home: home.into(),
        };
        assert_eq!(
            people(passwd),
            [
                person("lea", 1001, 1005, "/var/home/lea"),
                person("tom", 1000, 1000, "/home/tom"),
            ]
        );
    }

    #[test]
    fn an_account_someone_logs_in_with() {
        assert!(logs_in(1000, "/bin/bash") && logs_in(59_999, "/usr/bin/zsh"));
        assert!(!logs_in(999, "/bin/bash") && !logs_in(60_000, "/bin/bash"));
        assert!(!logs_in(1000, "/usr/sbin/nologin") && !logs_in(1000, "/bin/false"));
    }
}
