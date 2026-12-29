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

/// The name of a site in what a parent typed, whatever its characters:
/// "https://www.Roblox.com/games?x" -> "roblox.com"
pub fn name_in(input: &str) -> String {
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
    match name.strip_prefix("www.") {
        Some(rest) if rest.contains('.') => rest,
        _ => name,
    }
    .to_owned()
}

/// The site of what a parent typed (name_in). None for what is not a
/// website's name (an IP address, a single word, other characters)
pub fn site(input: &str) -> Option<String> {
    let name = name_in(input);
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
        && labels
            .last()
            .is_some_and(|ending| ending.starts_with(|c: char| c.is_ascii_lowercase()));
    valid.then_some(name)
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
#[path = "parental_sites_tests.rs"]
mod tests;
