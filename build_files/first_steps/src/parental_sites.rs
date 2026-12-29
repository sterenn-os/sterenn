// Parental controls: the websites a parent blocks or allows for a child,
// and each child's own web filter, which applies them. Shared by the app
// (the lists, the sites refused lately) and the service (the filter).
//
// Each child account with a filter has its own dnsmasq
// (sterenn-family-dns@<uid>.service) on an address of its own, where
// nftables sends the account's DNS queries. It forwards them to the family
// filter or to systemd-resolved, answers "no such name" for blocked sites
// and, with "Only allowed sites", answers only for those, adds their
// addresses to the nftables sets the account may connect to, and logs the
// names it refused for "Recently blocked".

use std::collections::BTreeSet;
use std::net::Ipv4Addr;
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::parental_rules::Rules;

/// The nftables table of the parental controls (parental_daemon.rs)
pub const TABLE: &str = "sterenn_parental";

/// CleanBrowsing's family filter: adult content, malicious
/// sites. Safe search forced in search engines and YouTube
pub const FAMILY_SERVERS: &[&str] = &[
    "185.228.168.168",
    "185.228.169.168",
    "2a0d:2a00:1::",
    "2a0d:2a00:2::",
];
/// The computer's usual DNS: systemd-resolved's stub (dnsmasq runs as its
/// own user: its queries are not sent back to itself)
pub const USUAL_SERVER: &str = "127.0.0.53";

/// The most sites a list may hold (the helper keeps the first ones)
pub const MAX_SITES: usize = 500;

/// Whether a child's allowed sites have room for this one, or hold it
/// already
pub fn takes(rules: &Rules, site: &str) -> bool {
    rules.allowed_sites.len() < MAX_SITES || rules.allowed_sites.contains(site)
}

/// "Social networks": their websites, and the addresses their applications
/// use
pub const SOCIAL: &[&str] = &[
    "tiktok.com",
    "tiktokv.com",
    "tiktokcdn.com",
    "tiktokcdn-us.com",
    "byteoversea.com",
    "ibytedtos.com",
    "musical.ly",
    "lemon8-app.com",
    "instagram.com",
    "cdninstagram.com",
    "snapchat.com",
    "sc-cdn.net",
    "snapkit.com",
    "facebook.com",
    "facebook.net",
    "fbcdn.net",
    "fbsbx.com",
    "fb.com",
    "fb.me",
    "messenger.com",
    "x.com",
    "twitter.com",
    "twimg.com",
    "t.co",
    "discord.com",
    "discord.gg",
    "discord.media",
    "discordapp.com",
    "discordapp.net",
    "reddit.com",
    "redd.it",
    "redditmedia.com",
    "redditstatic.com",
    "pinterest.com",
    "pinterest.fr",
    "pinterest.de",
    "pinterest.es",
    "pinterest.it",
    "pinterest.ch",
    "pinterest.com.br",
    "pinimg.com",
    "threads.net",
    "threads.com",
    "bere.al",
    "bereal.com",
    "bereal.network",
    "tumblr.com",
    "yubo.live",
    "bsky.app",
    "bsky.social",
    "mastodon.social",
    "linkedin.com",
    "licdn.com",
];

/// With "Only allowed sites", always allowed: the guide, which the "?" of
/// the apps opens, then the fonts and libraries many sites load from
/// elsewhere, so that the allowed sites show in full. A site that a parent
/// blocked is not among them (reachable)
const TECHNICAL: &[&str] = &[
    "sterenn-os.org",
    "fonts.googleapis.com",
    "fonts.gstatic.com",
    "ajax.googleapis.com",
    "cdnjs.cloudflare.com",
    "cdn.jsdelivr.net",
    "unpkg.com",
    "code.jquery.com",
    "use.fontawesome.com",
    "kit.fontawesome.com",
    "ka-f.fontawesome.com",
];

/// Those of them where anyone can put a page: the browsers' rules load what
/// a site takes from them, and open nothing there (parental_browser_rules.rs)
pub const LOADED_ONLY: [&str; 2] = ["cdn.jsdelivr.net", "unpkg.com"];

/// The other addresses a well-known site needs, allowed with it
const COMPANIONS: &[(&str, &[&str])] = &[
    ("wikipedia.org", &["wikimedia.org"]),
    ("wiktionary.org", &["wikimedia.org"]),
    ("wikibooks.org", &["wikimedia.org"]),
    ("wikisource.org", &["wikimedia.org"]),
    ("wikiversity.org", &["wikimedia.org"]),
    ("wikivoyage.org", &["wikimedia.org"]),
    (
        "youtube.com",
        &[
            "ytimg.com",
            "googlevideo.com",
            "ggpht.com",
            "youtube-nocookie.com",
            "youtu.be",
        ],
    ),
    ("google.com", &["gstatic.com", "googleusercontent.com"]),
    ("khanacademy.org", &["kastatic.org", "kasandbox.org"]),
];

/// Names a browser or the system look up on their own, and advertising or
/// statistics: refused with "Only allowed sites", but neither told to the
/// child nor listed under "Recently blocked" (nobody asked for them). Those
/// of Firefox and Thunderbird: tests/system/network.toml, compared by
/// tests/system/network.py
const BACKGROUND: &[&str] = &[
    "mozilla.com",
    "mozilla.org",
    "mozilla.net",
    "firefox.com",
    "firefox-portal-detection.com",
    "mozaws.net",
    "mozgcp.net",
    "use-application-dns.net",
    "cloudflare-dns.com",
    "example.org",
    "openh264.org",
    "dl.google.com",
    "thunderbird.net",
    // (uBlock Origin's lists)
    "publicsuffix.org",
    "pgl.yoyo.org",
    "curbengh.github.io",
    "malware-filter.gitlab.io",
    "malware-filter.pages.dev",
    "ublockorigin.github.io",
    "ublockorigin.pages.dev",
    // (those of each language)
    "adtidy.org",
    "adblockplus.org",
    "easylist.to",
    "hole.cert.pl",
    "raw.githubusercontent.com",
    "googleapis.com",
    "gstatic.com",
    "gvt1.com",
    "gvt2.com",
    "flathub.org",
    "fedoraproject.org",
    "lencr.org",
    "digicert.com",
    "pki.goog",
    "sectigo.com",
    "globalsign.com",
    "amazontrust.com",
    "doubleclick.net",
    "google-analytics.com",
    "googletagmanager.com",
    "googlesyndication.com",
    "googleadservices.com",
    "scorecardresearch.com",
    "hotjar.com",
    "criteo.com",
    "criteo.net",
    "taboola.com",
    "outbrain.com",
    "amazon-adsystem.com",
    "adnxs.com",
    "smartadserver.com",
    "xiti.com",
    "sentry.io",
    "nr-data.net",
    "segment.io",
    "mixpanel.com",
    // Local names
    "arpa",
    "local",
    "lan",
    "home",
    "internal",
    "localdomain",
    "localhost",
];

/// Domains under which each site is someone else's (github.io: one site
/// per account), and second-level domains of country codes (co.uk,
/// gouv.fr): the site is one label more
const SHARED_SUFFIXES: &[&str] = &[
    "github.io",
    "gitlab.io",
    "blogspot.com",
    "wordpress.com",
    "wixsite.com",
    "netlify.app",
    "vercel.app",
    "pages.dev",
    "web.app",
    "firebaseapp.com",
    "herokuapp.com",
    "cloudfront.net",
    "azurewebsites.net",
    "appspot.com",
];
const SECOND_LEVELS: &[&str] = &[
    "ac", "asso", "co", "com", "edu", "go", "gob", "gouv", "gov", "ltd", "ne", "net", "nom", "or",
    "org", "plc", "sch",
];

/// How long a refused site stays under "Recently blocked", and how many
/// are kept
pub const ATTEMPTS_FOR: u64 = 24 * 3600;
const ATTEMPTS_KEPT: usize = 20;

/// The site of what a parent typed: "https://www.Roblox.com/games?x" ->
/// "roblox.com". None for what is not a website's name (an IP address, a
/// single word, other characters).
pub fn site(input: &str) -> Option<String> {
    let mut text = input.trim().to_ascii_lowercase();
    if let Some((_, rest)) = text.split_once("://") {
        text = rest.to_owned();
    }
    text.truncate(text.find(['/', '?', '#']).unwrap_or(text.len()));
    if let Some((_, host)) = text.rsplit_once('@') {
        text = host.to_owned();
    }
    if let Some((host, port)) = text.rsplit_once(':')
        && !port.is_empty()
        && port.chars().all(|c| c.is_ascii_digit())
    {
        text = host.to_owned();
    }
    let name = text.trim_end_matches('.').trim_start_matches("*.");
    let name = match name.strip_prefix("www.") {
        Some(rest) if rest.contains('.') => rest,
        _ => name,
    };
    let labels: Vec<&str> = name.split('.').collect();
    let valid = name.len() <= 253
        && labels.len() >= 2
        && labels.iter().all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
        && !labels
            .last()
            .is_some_and(|tld| tld.chars().all(|c| c.is_ascii_digit()));
    valid.then(|| name.to_owned())
}

/// Whether a name is a domain or one of its subdomains
pub fn under(name: &str, domain: &str) -> bool {
    name == domain
        || name
            .strip_suffix(domain)
            .is_some_and(|start| start.ends_with('.'))
}

/// The site a name belongs to: "upload.wikimedia.org" -> "wikimedia.org",
/// "www.bbc.co.uk" -> "bbc.co.uk", "lea.github.io" -> "lea.github.io"
pub fn base(name: &str) -> String {
    let labels: Vec<&str> = name.split('.').collect();
    let count = labels.len();
    let keep = if let Some(shared) = SHARED_SUFFIXES
        .iter()
        .find(|suffix| name != **suffix && under(name, suffix))
    {
        shared.split('.').count() + 1
    } else if count >= 3
        && labels[count - 1].len() == 2
        && SECOND_LEVELS.contains(&labels[count - 2])
    {
        3
    } else {
        2
    };
    labels[count.saturating_sub(keep)..].join(".")
}

/// The sites blocked for a child: its list, and the social networks
pub fn blocked(rules: &Rules) -> BTreeSet<String> {
    let mut sites = rules.blocked_sites.clone();
    if rules.block_social {
        sites.extend(SOCIAL.iter().map(|s| (*s).to_owned()));
    }
    sites
}

/// Whether a child's rules keep a site closed: on its blocked list, a
/// social network while those are blocked, or not on the list of "Only
/// allowed sites", where the longest name wins, as in dnsmasq
pub fn closed(rules: &Rules, name: &str) -> bool {
    let longest = |sites: BTreeSet<String>| {
        let on = sites.iter().filter(|site| under(name, site));
        on.map(String::len).max()
    };
    let blocked = longest(blocked(rules));
    if rules.only_allowed {
        let allowed = longest(reachable(rules));
        allowed.is_none() || blocked > allowed
    } else {
        blocked.is_some()
    }
}

/// What a child may reach with "Only allowed sites": the allowed sites,
/// then the other addresses they need, our guide, and the usual fonts and
/// libraries, without those a parent blocked
pub fn reachable(rules: &Rules) -> BTreeSet<String> {
    let blocked = blocked(rules);
    let needed = COMPANIONS
        .iter()
        .filter(|(site, _)| rules.allowed_sites.iter().any(|name| under(name, site)))
        .flat_map(|(_, others)| *others)
        .chain(TECHNICAL)
        .filter(|name| !blocked.iter().any(|site| under(name, site)));
    let mut sites = rules.allowed_sites.clone();
    sites.extend(needed.map(|site| (*site).to_owned()));
    sites
}

/// The best-known public servers of DNS over HTTPS, which would answer in
/// place of the child's filter
const ENCRYPTED_DNS: &[&str] = &[
    "cloudflare-dns.com",
    "dns.google",
    "dns.quad9.net",
    "dns9.quad9.net",
    "dns10.quad9.net",
    "dns11.quad9.net",
    "dns.nextdns.io",
    "adguard-dns.com",
    "dns.adguard.com",
    "dns.controld.com",
    "freedns.controld.com",
    "doh.opendns.com",
    "doh.familyshield.opendns.com",
    "doh.sandbox.opendns.com",
    "doh.cleanbrowsing.org",
    "dns.mullvad.net",
    "doh.mullvad.net",
    "dns.sb",
    "dns0.eu",
    "joindns4.eu",
    "ordns.he.net",
    "openbld.net",
    "rethinkdns.com",
    "dns.surfsharkdns.com",
    "dns.decloudus.com",
    "doh.libredns.gr",
    "dns.digitale-gesellschaft.ch",
    "doh.applied-privacy.net",
    "dnsforge.de",
    "uncensoreddns.org",
    "wikimedia-dns.org",
    "dns.alidns.com",
    "dns.pub",
    "doh.pub",
    "doh.360.cn",
    "dns.twnic.tw",
];

/// The address of a child's filter: 127.100.x.y, from its user id (any
/// address of 127.0.0.0/8 is the computer's own)
pub fn address(uid: u32) -> Ipv4Addr {
    let [_, high, middle, low] = uid.to_be_bytes();
    Ipv4Addr::new(127, 100 + (high & 0x7f), middle, low)
}

/// The nftables sets of the addresses a child may connect to with "Only
/// allowed sites" (IPv4, IPv6), which its filter fills
pub fn address_sets(uid: u32) -> (String, String) {
    (format!("allowed4_{uid}"), format!("allowed6_{uid}"))
}

/// dnsmasq refuses an option of more than 1,023 characters: a long list of
/// sites is given in several, with room for the rest of the option
const SITES_IN_ONE: usize = 700;

/// The sites as dnsmasq reads them, "one.org/two.org", in as many pieces as
/// it takes
fn joined(sites: &BTreeSet<String>) -> Vec<String> {
    let mut pieces: Vec<String> = Vec::new();
    for site in sites {
        match pieces.last_mut() {
            Some(piece) if piece.len() + site.len() < SITES_IN_ONE => {
                piece.push('/');
                piece.push_str(site);
            }
            _ => pieces.push(site.clone()),
        }
    }
    pieces
}

/// The options that answer "no such name" for these sites
fn refused(sites: &BTreeSet<String>) -> impl Iterator<Item = String> {
    joined(sites)
        .into_iter()
        .map(|sites| format!("--address=/{sites}/"))
}

/// The options of a child's dnsmasq (sterenn-family-dns@.service gives the
/// others), with the log of its queries for "Only allowed sites"
pub fn dnsmasq_args(rules: &Rules, uid: u32, log: &str) -> Vec<String> {
    let mut args = vec![
        format!("--listen-address={}", address(uid)),
        // Firefox's canary: "no such name" keeps it from using DNS over
        // HTTPS of its own
        "--address=/use-application-dns.net/".to_owned(),
        // ... and a browser set to another one does not find it
        format!("--address=/{}/", ENCRYPTED_DNS.join("/")),
    ];
    let servers: &[&str] = if rules.web_filter {
        FAMILY_SERVERS
    } else {
        &[USUAL_SERVER]
    };
    if rules.only_allowed {
        // "No such name" for everything but the allowed sites, which go
        // through the family filter when it is on (safe search)
        args.push("--address=/#/".to_owned());
        let (v4, v6) = address_sets(uid);
        let reachable = reachable(rules);
        for sites in joined(&reachable) {
            args.extend(
                servers
                    .iter()
                    .map(|server| format!("--server=/{sites}/{server}")),
            );
            args.push(format!(
                "--nftset=/{sites}/4#inet#{TABLE}#{v4},6#inet#{TABLE}#{v6}"
            ));
        }
        // A part of an allowed site that a parent blocked: dnsmasq follows
        // the longest name
        let parts = blocked(rules)
            .into_iter()
            .filter(|site| !reachable.contains(site))
            .filter(|site| reachable.iter().any(|allowed| under(site, allowed)))
            .collect();
        args.extend(refused(&parts));
        args.push("--log-queries".to_owned());
        args.push(format!("--log-facility={log}"));
    } else {
        args.extend(servers.iter().map(|server| format!("--server={server}")));
        let blocked = blocked(rules);
        if !blocked.is_empty() {
            args.extend(refused(&blocked));
            // The child is told when one of them is asked for
            args.push("--log-queries".to_owned());
            args.push(format!("--log-facility={log}"));
        }
        // The filter's exceptions skip it (a site it blocks by mistake).
        // One also blocked stays blocked. The allowed sites only count with
        // "Only allowed sites"
        let exceptions: BTreeSet<String> = rules
            .exception_sites
            .difference(&blocked)
            .cloned()
            .collect();
        if rules.web_filter && !exceptions.is_empty() {
            args.extend(
                joined(&exceptions)
                    .iter()
                    .map(|sites| format!("--server=/{sites}/{USUAL_SERVER}")),
            );
        }
    }
    args
}

/// The names a child's filter was asked for (A and AAAA queries), from its
/// log, with the second of the day: "Nov 30 16:42:01 dnsmasq[812]:
/// query[A] upload.wikimedia.org from 127.0.0.1"
pub fn queries(log: &str) -> Vec<(Option<u32>, String)> {
    log.lines()
        .filter_map(|line| {
            let rest = &line[line.find("query[")? + "query[".len()..];
            let (kind, rest) = rest.split_once("] ")?;
            let (name, _) = rest.split_once(" from ")?;
            matches!(kind, "A" | "AAAA").then(|| (second_of_day(line), name.to_ascii_lowercase()))
        })
        .collect()
}

/// "Nov 30 16:42:01 dnsmasq..." -> 60121
fn second_of_day(line: &str) -> Option<u32> {
    let mut parts = line
        .get(7..15)?
        .split(':')
        .map(|part| part.parse::<u32>().ok());
    let (hours, minutes, seconds) = (parts.next()??, parts.next()??, parts.next()??);
    Some(hours * 3600 + minutes * 60 + seconds)
}

/// A refused name asked for this close to an allowed site is most likely
/// a part of its page (an advert, a video, statistics), not a site the
/// child tried to open
const NEAR_SECONDS: u32 = 5;

/// Sites that say nothing of what is near them: Firefox's add-ons ask for
/// them on their own as it starts (our Downloads, uBlock Origin)
const ADD_ONS: &[&str] = &["sterenn-os.org", "cdn.jsdelivr.net"];

/// The same: the address bar asks a search engine for suggestions as the
/// address of another site is typed, and connects to its page ahead
const SUGGESTIONS: &[&str] = &[
    "www.google.com",
    "www.bing.com",
    "ac.duckduckgo.com",
    "duckduckgo.com",
    "api.qwant.com",
    "www.qwant.com",
    "ac.ecosia.org",
    "www.ecosia.org",
    "www.startpage.com",
];

fn among(name: &str, sites: &[&str]) -> bool {
    sites.iter().any(|site| under(name, site))
}

/// The refused sites the child most likely tried to open, the first one
/// first
pub fn asked_for(queries: &[(Option<u32>, String)], reachable: &BTreeSet<String>) -> Vec<String> {
    let allowed = |name: &str| reachable.iter().any(|domain| under(name, domain));
    opened(queries, allowed, |name| refused_site(name, reachable))
}

/// The blocked sites the child most likely tried to open, the first one
/// first: a blocked name asked for on its own, rather than with the other
/// names of a page that holds a part of it (a "Like" button, a video)
pub fn asked_blocked(queries: &[(Option<u32>, String)], blocked: &BTreeSet<String>) -> Vec<String> {
    let is_blocked = |name: &str| blocked.iter().any(|domain| under(name, domain));
    let other = |name: &str| !is_blocked(name) && !among(name, BACKGROUND);
    let closed = |name: &str| site(name).filter(|name| is_blocked(name));
    opened(queries, other, |name| closed(name).map(|name| base(&name)))
}

/// The sites that `closed` gives, without the parts of a page: a name is one
/// when a name of `page` was asked for near it
fn opened(
    queries: &[(Option<u32>, String)],
    page: impl Fn(&str) -> bool,
    closed: impl Fn(&str) -> Option<String>,
) -> Vec<String> {
    let suggests = |name: &str| SUGGESTIONS.contains(&name);
    let pages: Vec<u32> = queries
        .iter()
        .filter(|(_, name)| page(name) && !among(name, ADD_ONS) && !suggests(name))
        .filter_map(|(when, _)| *when)
        .collect();
    let (mut sites, mut searched) = (Vec::new(), Vec::new());
    for (when, name) in queries {
        let near = when.is_none_or(|when| {
            pages
                .iter()
                .any(|other| other.abs_diff(when) <= NEAR_SECONDS)
        });
        let Some(site) = closed(name).filter(|_| !near) else {
            continue;
        };
        let sites = if suggests(name) {
            &mut searched
        } else {
            &mut sites
        };
        if !sites.contains(&site) {
            sites.push(site);
        }
    }
    // (alone, the child searched for something)
    if sites.is_empty() { searched } else { sites }
}

/// The site to show under "Recently blocked" for a name refused with "Only
/// allowed sites": None for an allowed one, or one nobody asked for
pub fn refused_site(name: &str, reachable: &BTreeSet<String>) -> Option<String> {
    let name = site(name)?;
    let skipped = reachable
        .iter()
        .map(String::as_str)
        .chain(BACKGROUND.iter().copied());
    (!skipped.into_iter().any(|domain| under(&name, domain))).then(|| base(&name))
}

/// A site refused to a child with "Only allowed sites", and when
#[derive(Clone, Debug, PartialEq)]
pub struct Attempt {
    pub site: String,
    /// Seconds since 1970
    pub unix: u64,
}

/// The sites refused to a child lately (written by the service, readable by
/// the parents only)
pub fn attempts_path(user: &str) -> PathBuf {
    crate::parental_rules::state_dir().join(format!("{user}.refused"))
}

pub fn load_attempts(user: &str) -> Vec<Attempt> {
    crate::parental_files::read(&attempts_path(user))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|value| value.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|entry| {
            Some(Attempt {
                site: site(entry["site"].as_str()?)?,
                unix: entry["unix"].as_u64()?,
            })
        })
        .take(ATTEMPTS_KEPT)
        .collect()
}

pub fn attempts_json(attempts: &[Attempt]) -> String {
    Value::Array(
        attempts
            .iter()
            .map(|a| json!({"site": a.site, "unix": a.unix}))
            .collect(),
    )
    .to_string()
}

/// Adds the sites refused now, forgets those now allowed and those older
/// than a day: the most recent first. Whether the list changed.
pub fn record(
    attempts: &mut Vec<Attempt>,
    refused: &BTreeSet<String>,
    reachable: &BTreeSet<String>,
    unix: u64,
) -> bool {
    let before = attempts.clone();
    attempts.retain(|a| {
        !refused.contains(&a.site)
            && a.unix + ATTEMPTS_FOR > unix
            && !reachable.iter().any(|domain| under(&a.site, domain))
    });
    attempts.extend(refused.iter().map(|site| Attempt {
        site: site.clone(),
        unix,
    }));
    attempts.sort_by(|a, b| b.unix.cmp(&a.unix).then_with(|| a.site.cmp(&b.site)));
    attempts.truncate(ATTEMPTS_KEPT);
    *attempts != before
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(json: &str) -> Rules {
        Rules::from_json(json).unwrap()
    }

    #[test]
    fn sites() {
        for (typed, expected) in [
            ("roblox.com", Some("roblox.com")),
            ("  https://www.Roblox.com/games?x=1 ", Some("roblox.com")),
            (
                "http://user@m.youtube.com:8080/watch",
                Some("m.youtube.com"),
            ),
            ("*.tiktok.com.", Some("tiktok.com")),
            ("www.com", Some("www.com")),
            ("fr.wikipedia.org#top", Some("fr.wikipedia.org")),
            ("roblox", None),
            ("192.168.1.10", None),
            ("[::1]", None),
            ("-bad.com", None),
            ("exa mple.com", None),
            ("élysée.fr", None),
            ("a.com/x\n--server=1.2.3.4", Some("a.com")),
            ("a.com\n--server=1.2.3.4", None),
            ("", None),
        ] {
            assert_eq!(site(typed).as_deref(), expected, "{typed}");
        }
        assert!(under("m.youtube.com", "youtube.com"));
        assert!(under("youtube.com", "youtube.com"));
        assert!(!under("notyoutube.com", "youtube.com"));
        for (name, expected) in [
            ("upload.wikimedia.org", "wikimedia.org"),
            ("www.bbc.co.uk", "bbc.co.uk"),
            ("lea.github.io", "lea.github.io"),
            ("a.b.lea.github.io", "lea.github.io"),
            ("github.io", "github.io"),
            ("youtube.com", "youtube.com"),
            ("service-public.gouv.fr", "service-public.gouv.fr"),
            ("www.lumni.fr", "lumni.fr"),
        ] {
            assert_eq!(base(name), expected, "{name}");
        }
        // Five labels: the country's second level is two from the end
        assert_eq!(base("a.b.example.co.uk"), "example.co.uk");
        assert_eq!(address(1000), Ipv4Addr::new(127, 100, 3, 232));
        assert_eq!(address(70000), Ipv4Addr::new(127, 101, 17, 112));
    }

    #[test]
    fn filter_options() {
        let log = "/run/sterenn/parental-dns/1001.log";
        // The family filter, a blocked site, the social networks, an
        // exception to the filter (and one also blocked). The allowed sites
        // only count with "Only allowed sites"
        let normal = dnsmasq_args(
            &rules(
                r#"{"web_filter":true,"sites":{"blocked":["roblox.com","twitch.tv"],"exceptions":["vikidia.org","twitch.tv"],"allowed":["google.com"],"social":true}}"#,
            ),
            1001,
            log,
        );
        assert_eq!(normal[0], "--listen-address=127.100.3.233");
        assert!(normal.contains(&"--server=185.228.168.168".to_owned()));
        let address = normal
            .iter()
            .find(|a| a.starts_with("--address=/") && a.contains("/roblox.com/"))
            .unwrap();
        assert!(address.contains("/tiktok.com/") && address.contains("/twitch.tv/"));
        assert!(normal.contains(&"--server=/vikidia.org/127.0.0.53".to_owned()));
        assert!(!normal.iter().any(|a| a.contains("google.com")));
        // No other filter by its name
        assert!(normal.iter().any(|a| a.contains("/dns.quad9.net/")));
        assert!(!normal.iter().any(|a| a.contains("#")));
        // Its queries are logged, to tell the child about a blocked site.
        // Without a list of blocked sites, they are not
        assert!(normal.contains(&format!("--log-facility={log}")));
        let filter_only = dnsmasq_args(&rules(r#"{"web_filter":true}"#), 1001, log);
        assert!(!filter_only.iter().any(|a| a.contains("log")));
        // Without the family filter: the usual DNS, no exceptions needed
        let unfiltered = dnsmasq_args(
            &rules(
                r#"{"web_filter":false,"sites":{"blocked":["roblox.com"],"exceptions":["vikidia.org"]}}"#,
            ),
            1001,
            log,
        );
        assert!(unfiltered.contains(&"--server=127.0.0.53".to_owned()));
        assert!(!unfiltered.iter().any(|a| a.contains("vikidia")));
        // Only allowed sites: nothing else answered, the allowed ones (and
        // what they need) through the filter, into the sets
        let strict = dnsmasq_args(
            &rules(
                r#"{"web_filter":true,"sites":{"blocked":["roblox.com"],"exceptions":["vikidia.org"],"allowed":["fr.wikipedia.org"],"only_allowed":true}}"#,
            ),
            1001,
            log,
        );
        assert!(strict.contains(&"--address=/#/".to_owned()));
        assert!(
            !strict
                .iter()
                .any(|a| a.contains("roblox") || a.contains("vikidia"))
        );
        let server = strict
            .iter()
            .find(|a| a.ends_with("/185.228.169.168"))
            .unwrap();
        assert!(server.contains("/fr.wikipedia.org/") && server.contains("/wikimedia.org/"));
        assert!(server.contains("/fonts.gstatic.com/"));
        assert!(strict.iter().any(|a| a.starts_with("--nftset=/")
            && a.ends_with(
                "/4#inet#sterenn_parental#allowed4_1001,6#inet#sterenn_parental#allowed6_1001"
            )));
        assert!(strict.contains(&format!("--log-facility={log}")));
        // No option of a parent's list can be anything but a site's name
        let odd = rules(r#"{"sites":{"blocked":["a.com --server=1.2.3.4","b.com/c"]}}"#);
        assert!(odd.blocked_sites.is_empty());
    }

    /// "Only allowed sites", once the time for school too: what a parent
    /// blocked stays so, among what opens with every list as well
    #[test]
    fn what_a_child_cannot_open() {
        let blocked = rules(r#"{"sites":{"blocked":["roblox.com"],"social":true}}"#);
        assert!(closed(&blocked, "www.roblox.com") && closed(&blocked, "tiktok.com"));
        assert!(!closed(&blocked, "vikidia.org"));
        let only = rules(
            r#"{"sites":{"blocked":["roblox.com","games.vikidia.org"],
                "allowed":["vikidia.org"],"only_allowed":true}}"#,
        );
        assert!(!closed(&only, "fr.vikidia.org"));
        assert!(closed(&only, "www.games.vikidia.org"));
        assert!(closed(&only, "example.org") && closed(&only, "roblox.com"));
        assert!(!closed(&rules("{}"), "example.org"));
        // Five labels: the country's second level is two from the end
        assert_eq!(base("a.b.example.co.uk"), "example.co.uk");
    }

    #[test]
    fn a_blocked_site_stays_blocked_with_only_allowed_sites() {
        let sites = r#""blocked":["unpkg.com","jsdelivr.net","wikimedia.org","games.lumni.fr","fr.vikidia.org"]"#;
        let youngest = rules(&format!(
            r#"{{"sites":{{{sites},"allowed":["lumni.fr","wikipedia.org","fr.vikidia.org"],"only_allowed":true}}}}"#
        ));
        let school = rules(&format!(
            r#"{{"sites":{{{sites}}},"school":{{"sites":["lumni.fr","wikipedia.org","fr.vikidia.org"]}}}}"#
        ))
        .for_school();
        for rules in [youngest, school] {
            let reachable = reachable(&rules);
            for closed in ["unpkg.com", "cdn.jsdelivr.net", "wikimedia.org"] {
                assert!(!reachable.contains(closed), "{closed}");
            }
            // On both lists: the one of the sites that open decides
            for open in ["lumni.fr", "fr.vikidia.org", "code.jquery.com"] {
                assert!(reachable.contains(open), "{open}");
            }
            let args = dnsmasq_args(&rules, 1001, "log");
            let refused: Vec<_> = args
                .iter()
                .filter(|arg| arg.starts_with("--address=/") && arg.contains("lumni"))
                .collect();
            assert_eq!(refused, ["--address=/games.lumni.fr/"]);
            assert!(!args.iter().any(|arg| arg.contains("unpkg")));
        }
        assert!(LOADED_ONLY.iter().all(|site| TECHNICAL.contains(site)));
    }

    #[test]
    fn long_lists_of_sites() {
        // The most a parent can add, for each kind of list
        let sites: Vec<String> = (0..500)
            .map(|i| format!("a-rather-long-name-{i}.example.org"))
            .collect();
        let list = serde_json::to_string(&sites).unwrap();
        for (kind, more, lists) in [
            ("blocked", "", 1),
            ("exceptions", "", 1),
            // One for each server and one for the firewall
            (
                "allowed",
                r#","only_allowed":true"#,
                FAMILY_SERVERS.len() + 1,
            ),
        ] {
            let args = dnsmasq_args(
                &rules(&format!(
                    r#"{{"web_filter":true,"sites":{{"{kind}":{list}{more}}}}}"#
                )),
                4_294_967_294,
                "/run/sterenn/parental-dns/4294967294.log",
            );
            // dnsmasq's limit for a line
            assert!(args.iter().all(|arg| arg.len() < 1000), "{kind}");
            for site in &sites {
                let name = format!("/{site}/");
                let given = args.iter().filter(|arg| arg.contains(&name)).count();
                assert_eq!(given, lists, "{kind}: {site}");
            }
        }
    }

    #[test]
    fn blocked_asked() {
        // A blocked site typed alone. Blocked parts of two other pages. Two
        // next to the lookups of the browser, of its add-ons and of its
        // address bar only
        let log = "Dec  6 10:00:00 dnsmasq[812]: query[A] www.roblox.com from 127.0.0.1\n\
            Dec  6 10:00:00 dnsmasq[812]: config www.roblox.com is NXDOMAIN\n\
            Dec  6 10:05:00 dnsmasq[812]: query[A] www.lemonde.fr from 127.0.0.1\n\
            Dec  6 10:05:01 dnsmasq[812]: query[A] connect.facebook.net from 127.0.0.1\n\
            Dec  6 10:06:00 dnsmasq[812]: query[A] firefox.settings.services.mozilla.com from 127.0.0.1\n\
            Dec  6 10:06:01 dnsmasq[812]: query[AAAA] www.tiktok.com from 127.0.0.1\n\
            Dec  6 10:06:59 dnsmasq[812]: query[A] cdn.jsdelivr.net from 127.0.0.1\n\
            Dec  6 10:07:00 dnsmasq[812]: query[A] www.google.com from 127.0.0.1\n\
            Dec  6 10:07:00 dnsmasq[812]: query[A] www.twitch.tv from 127.0.0.1\n\
            Dec  6 10:07:30 dnsmasq[812]: query[A] accounts.google.com from 127.0.0.1\n\
            Dec  6 10:07:31 dnsmasq[812]: query[A] accounts.youtube.com from 127.0.0.1\n\
            Dec  6 10:08:00 dnsmasq[812]: query[A] roblox.com from 127.0.0.1";
        let blocked = "roblox.com facebook.net tiktok.com twitch.tv youtube.com";
        let blocked: BTreeSet<String> = blocked.split(' ').map(str::to_owned).collect();
        assert_eq!(
            asked_blocked(&queries(log), &blocked),
            ["roblox.com", "tiktok.com", "twitch.tv"]
        );
        // The search engine blocked too
        let both = ["google.com", "twitch.tv"].map(str::to_owned).into();
        assert_eq!(asked_blocked(&queries(log), &both), ["twitch.tv"]);
    }

    #[test]
    fn refused() {
        let log = "Nov 30 16:42:01 dnsmasq[812]: query[A] upload.wikimedia.org from 127.0.0.1\n\
            Nov 30 16:42:01 dnsmasq[812]: config upload.wikimedia.org is NXDOMAIN\n\
            Nov 30 16:42:02 dnsmasq[812]: 7 127.0.0.1/40112 query[AAAA] WWW.YouTube.com from 127.0.0.1\n\
            Nov 30 16:42:02 dnsmasq[812]: query[HTTPS] www.youtube.com from 127.0.0.1\n\
            Nov 30 16:42:03 dnsmasq[812]: query[A] firefox.settings.services.mozilla.com from 127.0.0.1\n\
            Nov 30 16:42:03 dnsmasq[812]: query[A] ciscobinary.openh264.org from 127.0.0.1\n\
            Nov 30 16:42:03 dnsmasq[812]: query[A] vikidia.org from 127.0.0.1\n\
            Nov 30 16:42:04 dnsmasq[812]: query[A] 4.3.2.1.in-addr.arpa from 127.0.0.1";
        let names: Vec<String> = queries(log).into_iter().map(|(_, name)| name).collect();
        assert_eq!(names.len(), 6);
        let reachable = reachable(&rules(
            r#"{"sites":{"allowed":["vikidia.org"],"only_allowed":true}}"#,
        ));
        let refused: BTreeSet<String> = names
            .iter()
            .filter_map(|name| refused_site(name, &reachable))
            .collect();
        assert_eq!(
            refused,
            ["wikimedia.org".to_owned(), "youtube.com".to_owned()].into()
        );
        let mut attempts = vec![
            Attempt {
                site: "old.com".into(),
                unix: 1000,
            },
            Attempt {
                site: "youtube.com".into(),
                unix: 90_000,
            },
            Attempt {
                site: "vikidia.org".into(),
                unix: 90_000,
            },
        ];
        assert!(record(&mut attempts, &refused, &reachable, 100_000));
        assert_eq!(
            attempts,
            vec![
                Attempt {
                    site: "wikimedia.org".into(),
                    unix: 100_000
                },
                Attempt {
                    site: "youtube.com".into(),
                    unix: 100_000
                },
            ]
        );
        assert!(!record(
            &mut attempts,
            &BTreeSet::new(),
            &reachable,
            100_001
        ));
        let json = attempts_json(&attempts);
        assert!(json.contains("wikimedia.org") && json.contains("100000"));
    }

    #[test]
    fn refused_lately() {
        let host = crate::host::Host::new("parental-sites-attempts");
        assert!(load_attempts("lea").is_empty());
        host.write(
            &format!("{}/lea.refused", crate::parental_rules::STATE_DIR),
            r#"[{"site": "roblox.com", "unix": 5}, {"site": "not a site", "unix": 6}, {"site": "a.org"}]"#,
        );
        assert_eq!(
            load_attempts("lea"),
            [Attempt {
                site: "roblox.com".into(),
                unix: 5
            }]
        );
        // Kept a day: two hours old stays, a day old goes
        let at = |site: &str, unix: u64| Attempt {
            site: site.into(),
            unix,
        };
        let mut attempts = vec![
            at("hours.org", 100_000 - 7200),
            at("day.org", 100_000 - ATTEMPTS_FOR),
        ];
        assert!(record(
            &mut attempts,
            &BTreeSet::new(),
            &BTreeSet::new(),
            100_000
        ));
        assert_eq!(attempts, [at("hours.org", 100_000 - 7200)]);
    }

    #[test]
    fn tells_the_child_about_a_site_it_tried_to_open() {
        let log = "Nov 30 16:42:01 dnsmasq[812]: query[A] vikidia.org from 127.0.0.1\n\
            Nov 30 16:42:03 dnsmasq[812]: query[A] cdn.adverts.net from 127.0.0.1\n\
            Nov 30 16:50:00 dnsmasq[812]: query[A] www.roblox.com from 127.0.0.1\n\
            Nov 30 16:50:00 dnsmasq[812]: query[AAAA] roblox.com from 127.0.0.1\n\
            Nov 30 16:51:08 dnsmasq[812]: query[A] cdn.jsdelivr.net from 127.0.0.1\n\
            Nov 30 16:51:10 dnsmasq[812]: query[A] youtube.com from 127.0.0.1\n\
            Nov 30 16:51:12 dnsmasq[812]: query[A] sterenn-os.org from 127.0.0.1\n\
            query[A] odd.com from 127.0.0.1";
        let queries = queries(log);
        assert_eq!(queries[0], (Some(60_121), "vikidia.org".to_owned()));
        let reachable = reachable(&rules(
            r#"{"sites":{"allowed":["vikidia.org"],"only_allowed":true}}"#,
        ));
        // The advert of an allowed page, and a line without a time, are not
        // told about
        let asked = asked_for(&queries, &reachable);
        assert_eq!(asked, ["roblox.com", "youtube.com"]);
        // What the address bar asks as an address is typed hides nothing, and
        // is told alone only. Another page of the same site explains its parts
        let typed = |names: &[&str], allowed: &str| {
            let names = names.iter().map(|name| (Some(60_121), (*name).to_owned()));
            let reachable = BTreeSet::from([allowed.to_owned()]);
            asked_for(&names.collect::<Vec<_>>(), &reachable)
        };
        for engine in SUGGESTIONS {
            let names = [engine, "www.roblox.com"];
            assert_eq!(typed(&names, "vikidia.org"), ["roblox.com"]);
            assert_eq!(typed(&names, &base(engine)), ["roblox.com"]);
        }
        let names = ["www.google.com", "filters.adtidy.org"];
        assert_eq!(typed(&names[..1], "vikidia.org"), ["google.com"]);
        let names = ["docs.google.com", "www.youtube.com"];
        assert!(typed(&names, "google.com").is_empty());
    }
}
