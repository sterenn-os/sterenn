// Parental controls: the user ids a child's programs can run as. Besides
// its own, an account gets a range of subordinate ids (/etc/subuid) that
// its containers use (Podman, Distrobox): a program there runs as one of
// them, and the web filter and the applications check must see it too.

/// /etc/subuid: "name or uid:first id:count" a line
const SUBUID: &str = "/etc/subuid";
/// Accounts' own ids stay below this (UID_MAX is 60000 in login.defs): a
/// subordinate range that reaches into them is not one, and is left out
const FIRST_SUBORDINATE: u32 = 65_536;

/// An account's user id and its subordinate ids
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ids {
    pub uid: u32,
    /// Inclusive, sorted, none overlapping
    ranges: Vec<(u32, u32)>,
}

impl Ids {
    /// The ids of an account, as /etc/subuid gives them
    pub fn of(user: &str, uid: u32) -> Ids {
        Ids::parse(
            &std::fs::read_to_string(crate::host::file(SUBUID)).unwrap_or_default(),
            user,
            uid,
        )
    }

    pub fn parse(subuid: &str, user: &str, uid: u32) -> Ids {
        let own = uid.to_string();
        let ranges: Vec<(u32, u32)> = subuid
            .lines()
            .filter_map(|line| {
                let mut fields = line.trim().split(':');
                let (name, first, count) = (fields.next()?, fields.next()?, fields.next()?);
                if name != user && name != own {
                    return None;
                }
                let first: u32 = first.parse().ok()?;
                let count: u32 = count.parse().ok()?;
                let last = first.checked_add(count.checked_sub(1)?)?;
                (first >= FIRST_SUBORDINATE).then_some((first, last))
            })
            .collect();
        Ids {
            uid,
            ranges: merge(ranges),
        }
    }

    /// Whether a process of this id is one of the account's
    pub fn contains(&self, id: u32) -> bool {
        id == self.uid
            || self
                .ranges
                .iter()
                .any(|(first, last)| (*first..=*last).contains(&id))
    }

    /// For nftables' `meta skuid`: "1001", or "{ 1001, 524288-589823 }"
    pub fn nft(&self) -> String {
        if self.ranges.is_empty() {
            return self.uid.to_string();
        }
        nft_set(std::slice::from_ref(self))
    }
}

/// The ids of several accounts as one nftables set: "{ 1001, 1002,
/// 524288-589823 }". Ranges that overlap are joined: nftables refuses such
/// a set, and then the whole table.
pub fn nft_set(accounts: &[Ids]) -> String {
    let ranges = merge(
        accounts
            .iter()
            .flat_map(|ids| std::iter::once((ids.uid, ids.uid)).chain(ids.ranges.iter().copied()))
            .collect(),
    );
    let items: Vec<String> = ranges
        .iter()
        .map(|&(first, last)| match first == last {
            true => first.to_string(),
            false => format!("{first}-{last}"),
        })
        .collect();
    format!("{{ {} }}", items.join(", "))
}

/// Sorted ranges, those that overlap joined
fn merge(mut ranges: Vec<(u32, u32)>) -> Vec<(u32, u32)> {
    ranges.sort_unstable();
    let mut merged: Vec<(u32, u32)> = Vec::new();
    for (first, last) in ranges {
        match merged.last_mut() {
            Some(previous) if first <= previous.1 => {
                previous.1 = previous.1.max(last);
            }
            _ => merged.push((first, last)),
        }
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subordinate_ids() {
        let subuid = "demo:524288:65536\nlea:589824:65536\n1003:655360:65536\n\
            lea:720896:10\nlea:720906:6\nlea:1000:65536\nlea:x:1\nlea:4294967295:2\nlea:800000:0\n";
        let lea = Ids::parse(subuid, "lea", 1002);
        assert_eq!(
            lea.nft(),
            "{ 1002, 589824-655359, 720896-720905, 720906-720911 }"
        );
        assert!(lea.contains(1002) && lea.contains(600_000) && lea.contains(720_911));
        // Another account's range, and the accounts' own ids
        assert!(!lea.contains(524_288) && !lea.contains(1001) && !lea.contains(1000));
        // By user id
        assert_eq!(
            Ids::parse(subuid, "tom", 1003).nft(),
            "{ 1003, 655360-720895 }"
        );
        // None: the id alone
        let none = Ids::parse("", "lea", 1002);
        assert_eq!(none.nft(), "1002");
        assert!(none.contains(1002) && !none.contains(589_824));
        // Several accounts in one set: sorted, ranges that overlap joined
        // (nftables would refuse the table)
        let demo = Ids::parse(subuid, "demo", 1001);
        assert_eq!(
            nft_set(&[lea.clone(), demo, none]),
            "{ 1001, 1002, 524288-589823, 589824-655359, 720896-720905, 720906-720911 }"
        );
        let twice = Ids::parse("x:600000:10\nx:600005:10\n", "x", 600_003);
        assert_eq!(twice.nft(), "{ 600000-600014 }");
    }
}
