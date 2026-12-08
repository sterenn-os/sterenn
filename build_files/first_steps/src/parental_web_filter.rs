// Parental controls' service: the web filter of the child accounts, as the
// service applies it. Each filtered account has a DNS filter of its own
// (sterenn-family-dns@<uid>.service; its options are in parental_sites.rs),
// nftables sends the account's DNS queries to it and refuses the ways
// around it, and with "Only allowed sites" the sites it refused are kept
// for the parents. The child is told when a site is refused, or a site the
// parents blocked.

use super::*;

/// The web filter of a child account (dnsmasq, see
/// sterenn-family-dns@.service and parental_sites.rs), on port 53 of an
/// address of its own: systemd-resolved only listens on 127.0.0.53 and
/// 127.0.0.54, and SELinux lets dnsmasq bind the DNS port
const FILTER_UNIT: &str = "sterenn-family-dns@";
/// Its options (a configuration file the unit gives dnsmasq), and the log
/// of its queries with "Only allowed sites" or a list of blocked sites
const FILTER_DIR: &str = "/run/sterenn/parental-dns";
/// The log is read in pieces of this size at most, and emptied once read
/// to its end, or past LOG_MAX (dnsmasq appends to it)
const LOG_READ: u64 = 256 * 1024;
const LOG_MAX: u64 = 1024 * 1024;
/// systemd-resolved's socket, used by glibc's name lookups (nss-resolve)
/// before DNS: closed to the filtered accounts, whose lookups then go
/// through DNS (/etc/resolv.conf), which nftables sends to the filter
const RESOLVE_SOCKET: &str = "/run/systemd/resolve/io.systemd.Resolve";

/// Public resolvers that answer DNS over HTTPS (port 443): a browser set to
/// use one of them would skip the family filter. CleanBrowsing, the filter
/// itself, is not in the list.
const DOH_V4: &str = "1.1.1.1, 1.0.0.1, 1.1.1.2, 1.0.0.2, 1.1.1.3, 1.0.0.3, \
    8.8.8.8, 8.8.4.4, 9.9.9.9, 149.112.112.112, 9.9.9.10, 149.112.112.10, \
    9.9.9.11, 149.112.112.11, 94.140.14.14, 94.140.15.15, 94.140.14.140, \
    94.140.14.141, 208.67.222.222, 208.67.220.220, 208.67.222.123, \
    208.67.220.123, 45.90.28.0/24, 45.90.30.0/24, 76.76.2.0/24, 76.76.10.0/24, \
    194.242.2.0/24, 101.101.101.101, 223.5.5.5, 223.6.6.6";
const DOH_V6: &str = "2606:4700:4700::1111, 2606:4700:4700::1001, \
    2606:4700:4700::1112, 2606:4700:4700::1002, 2606:4700:4700::1113, \
    2606:4700:4700::1003, 2001:4860:4860::8888, 2001:4860:4860::8844, \
    2620:fe::fe, 2620:fe::9, 2620:fe::10, 2620:fe::fe:10, 2620:fe::11, \
    2620:fe::fe:11, 2a10:50c0::ad1:ff, 2a10:50c0::ad2:ff, 2620:119:35::35, \
    2620:119:53::53, 2a07:a8c0::/32, 2a07:e340::/32";
/// Ports of the usual VPN protocols (WireGuard, OpenVPN, IPsec, L2TP,
/// PPTP), refused to the filtered accounts' own programs. Connections made
/// by NetworkManager run as root: polkit keeps children from adding them
/// (10-sterenn-parental.rules).
const VPN_UDP: &str = "51820, 1194, 500, 4500, 1701";
const VPN_TCP: &str = "1194, 1723";

/// The nftables rules for the accounts with a web filter (user id -> its
/// ids with those of its containers, "Only allowed sites"): their DNS
/// queries to systemd-resolved's stub go to their filter, and DNS straight
/// to other servers, DNS over TLS, DNS over HTTPS to the public resolvers
/// and the usual VPN ports are refused. With "Only allowed sites", every
/// connection but to the addresses the filter put in the account's sets is
/// refused too (direct IP addresses, Tor, VPN).
fn filter_rules(filters: &BTreeMap<u32, (Ids, bool)>) -> String {
    let all: Vec<Ids> = filters.values().map(|(ids, _)| ids.clone()).collect();
    let set = parental_ids::nft_set(&all);
    let (mut sets, mut nat, mut only) = (String::new(), String::new(), String::new());
    for (&id, (ids, only_allowed)) in filters {
        let address = parental_sites::address(id);
        let ids = ids.nft();
        nat += &format!(
            "        meta skuid {ids} ip daddr {{ 127.0.0.53, 127.0.0.54 }} meta l4proto {{ tcp, udp }} th dport 53 dnat ip to {address}:53\n"
        );
        if *only_allowed {
            let (v4, v6) = parental_sites::address_sets(id);
            sets += &format!(
                "    set {v4} {{\n        type ipv4_addr\n    }}\n    set {v6} {{\n        type ipv6_addr\n    }}\n"
            );
            only += &format!(
                "        meta skuid {ids} ip daddr != 127.0.0.0/8 ip daddr != @{v4} reject\n        meta skuid {ids} ip6 daddr != ::1 ip6 daddr != @{v6} reject\n"
            );
        }
    }
    format!(
        "table inet {TABLE}
delete table inet {TABLE}
table inet {TABLE} {{
{sets}    chain dns_nat {{
        type nat hook output priority dstnat; policy accept;
{nat}    }}
    chain dns_filter {{
        type filter hook output priority filter; policy accept;
        meta skuid {set} ip daddr != 127.0.0.0/8 meta l4proto {{ tcp, udp }} th dport {{ 53, 853 }} reject
        meta skuid {set} ip6 daddr != ::1 meta l4proto {{ tcp, udp }} th dport {{ 53, 853 }} reject
        meta skuid {set} ip daddr {{ {DOH_V4} }} meta l4proto {{ tcp, udp }} th dport 443 reject
        meta skuid {set} ip6 daddr {{ {DOH_V6} }} meta l4proto {{ tcp, udp }} th dport 443 reject
        meta skuid {set} udp dport {{ {VPN_UDP} }} reject
        meta skuid {set} tcp dport {{ {VPN_TCP} }} reject
{only}    }}
}}
"
    )
}

/// The children with a web filter: user id -> account, rules, its ids
pub(super) type Filtered = BTreeMap<u32, (String, Rules, Ids)>;

fn log_path(uid: u32) -> String {
    format!("{FILTER_DIR}/{uid}.log")
}

/// The filter's options (sterenn-family-dns@.service), root's only: the
/// sites lists of a child are not for the other accounts, so they are not
/// on dnsmasq's command line either
fn conf_path(uid: u32) -> String {
    format!("{FILTER_DIR}/{uid}.conf")
}

impl Applied {
    /// Whether the filter's rules are in place for the children who have
    /// one (they are tried again at each tick)
    pub(super) fn filter_working(&self) -> bool {
        self.filtered.as_ref().is_none_or(BTreeSet::is_empty) || self.nft.is_some()
    }

    pub(super) fn web_filter(&mut self, children: Filtered, now: &Now) {
        let uids: BTreeSet<u32> = children.keys().copied().collect();
        // Re-applied every time: systemd-resolved makes a new socket when it
        // restarts, and the rules must survive a firewall reload
        let first = self.filtered.is_none();
        let previous = self.filtered.take().unwrap_or_default();
        for uid in previous.difference(&uids) {
            run_quiet("setfacl", &["-x", &format!("u:{uid}"), RESOLVE_SOCKET]);
        }
        let gone: Vec<u32> = self
            .filters
            .keys()
            .filter(|uid| !uids.contains(uid))
            .copied()
            .collect();
        for uid in gone {
            run_quiet(
                "systemctl",
                &["stop", &format!("{FILTER_UNIT}{uid}.service")],
            );
            let _ = std::fs::remove_file(conf_path(uid));
            let _ = std::fs::remove_file(log_path(uid));
            self.filters.remove(&uid);
            self.logs.remove(&uid);
            self.told.remove(&uid);
        }
        if uids.is_empty() {
            if !previous.is_empty() || first {
                run_quiet("nft", &["delete", "table", "inet", TABLE]);
            }
            self.nft = None;
            self.filtered = Some(uids);
            return;
        }
        // nftables first: the sets exist before the filters fill them
        let modes = children
            .iter()
            .map(|(uid, (_, rules, ids))| (*uid, (ids.clone(), rules.only_allowed)))
            .collect();
        let rules = filter_rules(&modes);
        let present = run_quiet("nft", &["list", "table", "inet", TABLE]);
        let mut renewed = false;
        if self.nft.as_deref() != Some(rules.as_str()) || !present {
            if apply_nft(&rules) {
                self.nft = Some(rules);
                renewed = true;
            } else {
                eprintln!("Could not apply the web filter rules");
                self.nft = None;
            }
        }
        for (uid, (user, rules, _)) in &children {
            self.child_filter(*uid, user, rules, renewed);
            if rules.only_allowed {
                self.refused_sites(*uid, user, rules, now);
            } else {
                let _ = std::fs::remove_file(parental_sites::attempts_path(user));
                if !parental_sites::blocked(rules).is_empty() {
                    self.blocked_sites(*uid, user, rules, now);
                }
            }
        }
        for uid in &uids {
            run_quiet("setfacl", &["-m", &format!("u:{uid}:---"), RESOLVE_SOCKET]);
        }
        self.filtered = Some(uids);
    }

    /// Starts a child's filter, or starts it again with new options. Its
    /// sets emptied (new nftables rules), a filter with "Only allowed
    /// sites" starts again: the names it keeps would not fill them.
    fn child_filter(&mut self, uid: u32, user: &str, rules: &Rules, renewed: bool) {
        let unit = format!("{FILTER_UNIT}{uid}.service");
        let log = log_path(uid);
        let args = parental_sites::dnsmasq_args(rules, uid, &log).join(" ");
        let changed = self.filters.get(&uid) != Some(&args);
        if !changed
            && !(renewed && rules.only_allowed)
            && run_quiet("systemctl", &["is-active", "--quiet", &unit])
        {
            return;
        }
        if changed {
            // The lists that count: the allowed sites with "Only allowed
            // sites", else the blocked ones and the filter's exceptions
            if rules.only_allowed {
                println!(
                    "{user}: web filter {}, only {} allowed site(s)",
                    if rules.web_filter { "on" } else { "off" },
                    rules.allowed_sites.len(),
                );
            } else {
                println!(
                    "{user}: web filter {}, {} site(s) blocked{}, {} exception(s) to the filter",
                    if rules.web_filter { "on" } else { "off" },
                    rules.blocked_sites.len(),
                    if rules.block_social {
                        " and social networks"
                    } else {
                        ""
                    },
                    rules.exception_sites.len(),
                );
            }
        }
        // A configuration file holds the options without their dashes
        let conf: String = parental_sites::dnsmasq_args(rules, uid, &log)
            .iter()
            .map(|arg| format!("{}\n", arg.trim_start_matches("--")))
            .collect();
        if let Err(error) = write_root_only(Path::new(&conf_path(uid)), &conf) {
            eprintln!("{user}: could not write the web filter's options: {error}");
            return;
        }
        // dnsmasq runs in its own SELinux domain, which reads only its own
        // files in /run: the options get the type of dnsmasq's runtime files
        if Path::new("/sys/fs/selinux/enforce").exists()
            && !run_quiet("chcon", &["-t", "dnsmasq_var_run_t", &conf_path(uid)])
        {
            eprintln!("{user}: could not give the web filter's options to dnsmasq (SELinux)");
        }
        // Written by the versions before, readable by everyone
        let _ = std::fs::remove_file(format!("{FILTER_DIR}/{uid}.env"));
        let _ = std::fs::remove_file(&log);
        self.logs.insert(uid, 0);
        if run_quiet("systemctl", &["restart", &unit]) {
            self.filters.insert(uid, args);
        } else {
            eprintln!("{user}: could not start the web filter");
            self.filters.remove(&uid);
        }
    }

    /// The names the child's filter was asked for since the last time, from
    /// its log
    fn new_queries(&mut self, uid: u32) -> Vec<(Option<u32>, String)> {
        let Ok(mut file) = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(log_path(uid))
        else {
            return Vec::new();
        };
        let (bytes, offset) = read_log(&mut file, self.logs.get(&uid).copied().unwrap_or(0));
        self.logs.insert(uid, offset);
        parental_sites::queries(&String::from_utf8_lossy(&bytes))
    }

    /// A site of the parents' block list: the child is told, or it looks
    /// like the internet is down (nothing is kept)
    fn blocked_sites(&mut self, uid: u32, user: &str, rules: &Rules, now: &Now) {
        let queries = self.new_queries(uid);
        let asked = parental_sites::asked_blocked(&queries, &parental_sites::blocked(rules));
        let unix = u64::try_from(now.unix).unwrap_or(0);
        if let Some(site) = parental_sites::to_tell(self.told.entry(uid).or_default(), &asked, unix)
        {
            parental_watch::notify_child(
                user,
                uid,
                &tr("The site {} is blocked").replacen("{}", &site, 1),
                tr("A parent blocked it. Ask a parent if you need it."),
            );
        }
    }

    /// "Only allowed sites": the sites the child's filter refused since the
    /// last time, from its log, kept for a day for "Recently blocked"
    fn refused_sites(&mut self, uid: u32, user: &str, rules: &Rules, now: &Now) {
        let queries = self.new_queries(uid);
        let reachable = parental_sites::reachable(rules);
        let refused: BTreeSet<String> = queries
            .iter()
            .filter_map(|(_, name)| parental_sites::refused_site(name, &reachable))
            .collect();
        let unix = u64::try_from(now.unix).unwrap_or(0);
        // The child is told, or a site refused looks like the internet is down.
        // It can ask a parent for it (not for the sites of school, once the
        // time is up): the session's agent tells it then, with a button.
        let asked = parental_sites::asked_for(&queries, &reachable);
        let school = SCHOOL
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(user);
        if let Some(site) = parental_sites::to_tell(self.told.entry(uid).or_default(), &asked, unix)
        {
            let agent_tells = parental_requests::Item::new("site", &site)
                .filter(|_| !school)
                .is_some_and(|item| parental_asks::note(user, uid, item, unix));
            if !agent_tells {
                parental_watch::notify_child(
                    user,
                    uid,
                    &tr("The site {} is not allowed").replacen("{}", &site, 1),
                    tr(
                        "This account only opens the sites a parent allowed. Ask a parent if you need it.",
                    ),
                );
            }
        }
        let mut attempts = parental_sites::load_attempts(user);
        if parental_sites::record(&mut attempts, &refused, &reachable, unix)
            && let Err(error) = write_private(
                &parental_sites::attempts_path(user),
                &parental_sites::attempts_json(&attempts),
            )
        {
            eprintln!("{user}: could not keep the sites refused: {error}");
        }
    }
}

fn apply_nft(rules: &str) -> bool {
    Command::new("nft")
        .args(["-f", "-"])
        .stdin(Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            child.stdin.take().unwrap().write_all(rules.as_bytes())?;
            child.wait()
        })
        .is_ok_and(|status| status.success())
}

/// The whole lines a log got since `offset`, and where to go on next time.
/// Read to its end, it is emptied: the names asked are not kept (the filter
/// appends, so it goes on from the start)
fn read_log(file: &mut std::fs::File, offset: u64) -> (Vec<u8>, u64) {
    use std::io::{Read, Seek, SeekFrom};
    let size = file.metadata().map_or(0, |m| m.len());
    let mut offset = if offset > size { 0 } else { offset };
    let mut bytes = Vec::new();
    if offset < size
        && file.seek(SeekFrom::Start(offset)).is_ok()
        && (&mut *file).take(LOG_READ).read_to_end(&mut bytes).is_ok()
    {
        // Whole lines only: the rest is read next time
        let whole = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        bytes.truncate(whole);
        offset += whole as u64;
    }
    if (offset >= size || offset >= LOG_MAX) && file.set_len(0).is_ok() {
        offset = 0;
    }
    (bytes, offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_is_read_once_then_emptied() {
        use std::io::Write;
        let path = std::env::temp_dir().join(format!("sterenn-filter-log-{}", std::process::id()));
        let open = || {
            std::fs::OpenOptions::new()
                .read(true)
                .append(true)
                .create(true)
                .open(&path)
                .expect("log")
        };
        let mut file = open();
        file.write_all(b"query[A] a.org from 10.0.0.1\nquery[A] b.o")
            .expect("write");
        // The whole lines; the cut one waits
        let (bytes, offset) = read_log(&mut file, 0);
        assert_eq!(bytes, b"query[A] a.org from 10.0.0.1\n");
        assert_eq!(offset, 29);
        assert_eq!(std::fs::metadata(&path).expect("log").len(), 41);
        // The rest of it: read to the end, the log is emptied
        file.write_all(b"rg from 10.0.0.1\n").expect("write");
        let (bytes, offset) = read_log(&mut file, offset);
        assert_eq!(bytes, b"query[A] b.org from 10.0.0.1\n");
        assert_eq!(offset, 0);
        assert_eq!(std::fs::metadata(&path).expect("log").len(), 0);
        // Emptied by someone else meanwhile: from the start again
        file.write_all(b"query[A] c.org from 10.0.0.1\n")
            .expect("write");
        let (bytes, _) = read_log(&mut open(), 500);
        assert_eq!(bytes, b"query[A] c.org from 10.0.0.1\n");
        let _ = std::fs::remove_file(&path);
    }

    /// The web filter's rules only ever apply to the filtered accounts:
    /// every rule that redirects or refuses starts with their ids, and each
    /// child's DNS goes to their own filter
    /// Children without subordinate ids, user id -> "Only allowed sites"
    fn children(list: &[(u32, bool)]) -> BTreeMap<u32, (Ids, bool)> {
        list.iter()
            .map(|&(id, only)| (id, (Ids::parse("", "", id), only)))
            .collect()
    }

    #[test]
    fn filters_only_the_chosen_accounts() {
        let rules = filter_rules(&children(&[(1002, false), (1001, false)]));
        let acting: Vec<&str> = rules
            .lines()
            .map(str::trim)
            .filter(|line| line.contains("reject") || line.contains("dnat"))
            .collect();
        assert_eq!(acting.len(), 8);
        for line in &acting {
            assert!(
                [
                    "meta skuid { 1001, 1002 } ",
                    "meta skuid 1001 ",
                    "meta skuid 1002 "
                ]
                .iter()
                .any(|start| line.starts_with(start)),
                "{line}"
            );
        }
        // Everything else goes through
        assert_eq!(rules.matches("policy accept;").count(), 2);
        assert!(!rules.contains("policy drop"));
        // The table is replaced in one go, whether it was there or not
        assert!(rules.starts_with(&format!(
            "table inet {TABLE}\ndelete table inet {TABLE}\ntable inet {TABLE} {{\n"
        )));
        assert_eq!(rules.matches('{').count(), rules.matches('}').count());
        // Each child's DNS goes to their own filter, and nowhere else
        for id in [1001, 1002] {
            let to = format!("th dport 53 dnat ip to {}:53", parental_sites::address(id));
            let start = format!("meta skuid {id} ");
            let redirected = acting
                .iter()
                .any(|line| line.starts_with(&start) && line.ends_with(&to));
            assert!(redirected, "child {id}");
        }
        assert!(rules.contains("ip daddr != 127.0.0.0/8"));
        assert!(rules.contains("th dport { 53, 853 } reject"));
        // Without "Only allowed sites", no other address is refused
        assert!(!rules.contains("@allowed"));
        // One account
        assert!(filter_rules(&children(&[(1001, false)])).contains("meta skuid { 1001 } "));
        // "Only allowed sites" for one of two: only the addresses their
        // filter gave are reachable, for them alone
        let strict = filter_rules(&children(&[(1001, false), (1002, true)]));
        assert!(strict.contains("    set allowed4_1002 {\n        type ipv4_addr\n    }\n"));
        assert!(strict.contains("    set allowed6_1002 {\n        type ipv6_addr\n    }\n"));
        assert!(strict.contains(
            "meta skuid 1002 ip daddr != 127.0.0.0/8 ip daddr != @allowed4_1002 reject\n"
        ));
        assert!(
            strict
                .contains("meta skuid 1002 ip6 daddr != ::1 ip6 daddr != @allowed6_1002 reject\n")
        );
        assert!(!strict.contains("_1001"));
        assert_eq!(strict.matches('{').count(), strict.matches('}').count());
        // The programs of a child's containers (subordinate ids) are
        // filtered as the child's own, with its filter
        let subuid = "lea:589824:65536\ntom:524288:65536\n";
        let mut filters = children(&[(1001, false)]);
        filters.insert(1002, (Ids::parse(subuid, "lea", 1002), true));
        filters.insert(1003, (Ids::parse(subuid, "tom", 1003), false));
        let with_ids = filter_rules(&filters);
        assert!(with_ids.contains(
            "meta skuid { 1001, 1002, 1003, 524288-589823, 589824-655359 } ip daddr != 127.0.0.0/8"
        ));
        assert!(with_ids.contains(&format!(
            "meta skuid {{ 1002, 589824-655359 }} ip daddr {{ 127.0.0.53, 127.0.0.54 }} meta l4proto {{ tcp, udp }} th dport 53 dnat ip to {}:53\n",
            parental_sites::address(1002)
        )));
        assert!(with_ids.contains("meta skuid { 1002, 589824-655359 } ip daddr != 127.0.0.0/8 ip daddr != @allowed4_1002 reject\n"));
        assert!(with_ids.contains("meta skuid { 1003, 524288-589823 } ip daddr { 127.0.0.53"));
        assert!(with_ids.contains("meta skuid 1001 ip daddr { 127.0.0.53"));
        assert_eq!(with_ids.matches('{').count(), with_ids.matches('}').count());
    }

    /// The lists of public resolvers and VPN ports are well formed (one
    /// mistake and nftables refuses the whole table: no filter at all), and
    /// the filter itself (CleanBrowsing) is not refused
    #[test]
    fn lists_addresses_nftables_accepts() {
        for address in DOH_V4.split(", ") {
            let (ip, prefix) = address.split_once('/').unwrap_or((address, "32"));
            assert!(ip.parse::<std::net::Ipv4Addr>().is_ok(), "{address}");
            assert!(
                prefix.parse::<u8>().is_ok_and(|bits| bits <= 32),
                "{address}"
            );
            assert!(!ip.starts_with("185.228."), "{address} is the filter's own");
        }
        for address in DOH_V6.split(", ") {
            let (ip, prefix) = address.split_once('/').unwrap_or((address, "128"));
            assert!(ip.parse::<std::net::Ipv6Addr>().is_ok(), "{address}");
            assert!(
                prefix.parse::<u8>().is_ok_and(|bits| bits <= 128),
                "{address}"
            );
            assert!(
                !ip.starts_with("2a0d:2a00:"),
                "{address} is the filter's own"
            );
        }
        for port in VPN_UDP.split(", ").chain(VPN_TCP.split(", ")) {
            assert!(port.parse::<u16>().is_ok_and(|port| port > 0), "{port}");
        }
    }
}
