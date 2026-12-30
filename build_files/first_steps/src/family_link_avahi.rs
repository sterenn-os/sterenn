// The link service and Avahi (family_link.rs), over D-Bus: a linked
// computer announces _sterenn-link._tcp under its random link id, which
// says nothing of the family. The other finds it by that id. While a code
// shows, _sterenn-pair._tcp carries the computer's name and the run's id
// (TXT "s=<hex>"), for the computer where the code is typed.

use std::net::{IpAddr, Ipv6Addr, SocketAddr, SocketAddrV6};
use std::pin::pin;
use std::time::Duration;

use futures_util::StreamExt;
use futures_util::future::select;
use zbus::message::Type;
use zbus::{Connection, MatchRule, MessageStream, OwnedObjectPath};

const AVAHI: &str = "org.freedesktop.Avahi";
const SERVER: &str = "org.freedesktop.Avahi.Server";
const ENTRY_GROUP: &str = "org.freedesktop.Avahi.EntryGroup";
const BROWSER: &str = "org.freedesktop.Avahi.ServiceBrowser";
/// Any network interface, any protocol (IPv4 or IPv6)
const ANY: i32 = -1;
const IPV4: i32 = 0;
const IPV6: i32 = 1;

pub const LINK_TYPE: &str = "_sterenn-link._tcp";
pub const PAIR_TYPE: &str = "_sterenn-pair._tcp";

/// The home network, as the service announces and finds computers on it
#[derive(Clone)]
pub enum Network {
    Avahi(Connection),
    /// No system bus: only the last addresses known will do
    None,
    /// A test's: what its services announce, on the loopback
    #[cfg(test)]
    Table(tests::Table),
}

impl Network {
    pub async fn announce(
        &self,
        name: &str,
        kind: &str,
        port: u16,
        txt: Vec<Vec<u8>>,
    ) -> zbus::Result<Announced> {
        match self {
            Network::Avahi(bus) => Group::new(bus, name, kind, port, txt)
                .await
                .map(Announced::Avahi),
            Network::None => Err(zbus::Error::Unsupported),
            #[cfg(test)]
            Network::Table(table) => Ok(table.announce(name, kind, port, txt)),
        }
    }

    /// Where the service of this name is now (Avahi gives up after a few
    /// seconds when nobody answers)
    pub async fn resolve(&self, name: &str, kind: &str) -> Option<Found> {
        match self {
            Network::Avahi(bus) => at_home(|over, wanted| ask(bus, name, kind, over, wanted)).await,
            Network::None => None,
            #[cfg(test)]
            Network::Table(table) => table.resolve(name, kind),
        }
    }

    /// The names announced for this type, as Avahi finds them in `wait`
    pub async fn browse(&self, kind: &str, wait: Duration) -> Vec<String> {
        match self {
            Network::Avahi(bus) => browse(bus, kind, wait).await,
            Network::None => Vec::new(),
            #[cfg(test)]
            Network::Table(table) => table.browse(kind),
        }
    }
}

/// A service announced, until it is removed
pub enum Announced {
    Avahi(Group),
    #[cfg(test)]
    Table(tests::Table, String),
}

impl Announced {
    /// Still announced (Avahi may have restarted)
    pub async fn alive(&self) -> bool {
        match self {
            Announced::Avahi(group) => group.alive().await,
            #[cfg(test)]
            Announced::Table(table, name) => table.knows(name),
        }
    }

    pub async fn remove(self) {
        match self {
            Announced::Avahi(group) => {
                let _ = group.call("Free").await;
            }
            #[cfg(test)]
            Announced::Table(table, name) => table.remove(&name),
        }
    }
}

/// Avahi's group of one service, announced while it lives
pub struct Group {
    bus: Connection,
    group: OwnedObjectPath,
}

impl Group {
    async fn new(
        bus: &Connection,
        name: &str,
        kind: &str,
        port: u16,
        txt: Vec<Vec<u8>>,
    ) -> zbus::Result<Group> {
        let reply = bus
            .call_method(Some(AVAHI), "/", Some(SERVER), "EntryGroupNew", &())
            .await?;
        let group: OwnedObjectPath = reply.body().deserialize()?;
        let at = group.as_str();
        bus.call_method(
            Some(AVAHI),
            at,
            Some(ENTRY_GROUP),
            "AddService",
            &(ANY, ANY, 0u32, name, kind, "", "", port, txt),
        )
        .await?;
        bus.call_method(Some(AVAHI), at, Some(ENTRY_GROUP), "Commit", &())
            .await?;
        Ok(Group {
            bus: bus.clone(),
            group,
        })
    }

    async fn call(&self, method: &str) -> zbus::Result<zbus::Message> {
        self.bus
            .call_method(
                Some(AVAHI),
                self.group.as_str(),
                Some(ENTRY_GROUP),
                method,
                &(),
            )
            .await
    }

    /// 1 registering, 2 established
    async fn alive(&self) -> bool {
        match self.call("GetState").await {
            Ok(reply) => reply
                .body()
                .deserialize::<i32>()
                .is_ok_and(|state| state == 1 || state == 2),
            Err(_) => false,
        }
    }
}

/// Where a service is, and its TXT records
pub struct Found {
    pub address: SocketAddr,
    pub txt: Vec<Vec<u8>>,
}

/// Avahi's answer: the interface, the address, the port, the TXT records
type Answer = (i32, String, u16, Vec<Vec<u8>>);

/// The first address that the service may connect to. `ask`: over which
/// protocol, and for which kind of address. IPv4 and IPv6 apart, as Avahi
/// gives one address, and tells an IPv4 one over IPv4 only.
async fn at_home<F>(ask: impl Fn(i32, i32) -> F) -> Option<Found>
where
    F: Future<Output = Option<Answer>>,
{
    let find = async |protocol| {
        let (interface, address, port, txt) = ask(protocol, protocol).await?;
        let address = socket_address(&address, port, interface)?;
        is_home(address.ip()).then_some(Found { address, txt })
    };
    let ipv4 = pin!(find(IPV4));
    let ipv6 = pin!(find(IPV6));
    match select(ipv4, ipv6).await.factor_first() {
        (Some(found), _) => Some(found),
        (None, other) => other.await,
    }
}

async fn ask(bus: &Connection, name: &str, kind: &str, over: i32, wanted: i32) -> Option<Answer> {
    let reply = tokio::time::timeout(
        Duration::from_secs(8),
        bus.call_method(
            Some(AVAHI),
            "/",
            Some(SERVER),
            "ResolveService",
            &(ANY, over, name, kind, "local", wanted, 0u32),
        ),
    )
    .await
    .ok()?
    .ok()?;
    #[allow(clippy::type_complexity, reason = "what Avahi answers, in its order")]
    let (interface, _, _, _, _, _, _, address, port, txt, _): (
        i32,
        i32,
        String,
        String,
        String,
        String,
        i32,
        String,
        u16,
        Vec<Vec<u8>>,
        u32,
    ) = reply.body().deserialize().ok()?;
    Some((interface, address, port, txt))
}

/// The other computers' addresses that sterenn-family-link.service lets
/// this service connect to (IPAddressAllow=)
fn is_home(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_unique_local() || is_link_local(&v6),
    }
}

/// Where to connect: a link-local address needs its interface
fn socket_address(address: &str, port: u16, interface: i32) -> Option<SocketAddr> {
    Some(match address.parse().ok()? {
        IpAddr::V6(v6) if is_link_local(&v6) => SocketAddr::V6(SocketAddrV6::new(
            v6,
            port,
            0,
            u32::try_from(interface).ok()?,
        )),
        ip => SocketAddr::new(ip, port),
    })
}

fn is_link_local(address: &Ipv6Addr) -> bool {
    (address.segments()[0] & 0xffc0) == 0xfe80
}

async fn browse(bus: &Connection, kind: &str, wait: Duration) -> Vec<String> {
    let mut names = Vec::new();
    // The browsers' signals are asked for before this browser exists, so
    // none is missed (Avahi 0.8 has no ServiceBrowserPrepare). Its own are
    // picked out by its path
    let Ok(rule) = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(BROWSER)
        .build()
    else {
        return names;
    };
    let Ok(mut signals) = MessageStream::for_match_rule(rule, bus, None).await else {
        return names;
    };
    let Ok(reply) = bus
        .call_method(
            Some(AVAHI),
            "/",
            Some(SERVER),
            "ServiceBrowserNew",
            &(ANY, ANY, kind, "local", 0u32),
        )
        .await
    else {
        return names;
    };
    let Ok(browser) = reply.body().deserialize::<OwnedObjectPath>() else {
        return names;
    };
    let deadline = tokio::time::Instant::now() + wait;
    while let Ok(Some(Ok(message))) = tokio::time::timeout_at(deadline, signals.next()).await {
        let header = message.header();
        let ours = header
            .path()
            .is_some_and(|path| path.as_str() == browser.as_str());
        if ours
            && header
                .member()
                .is_some_and(|member| member.as_str() == "ItemNew")
            && let Ok((_, _, name, _, _, _)) = message
                .body()
                .deserialize::<(i32, i32, String, String, String, u32)>()
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    let _ = bus
        .call_method(Some(AVAHI), browser.as_str(), Some(BROWSER), "Free", &())
        .await;
    names
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};

    type Services = BTreeMap<(String, String), (u16, Vec<Vec<u8>>)>;

    /// What the services of a test announce, by type and name: on the
    /// loopback, whoever asks
    #[derive(Clone, Default)]
    pub struct Table(Arc<Mutex<Services>>);

    impl Table {
        pub fn announce(&self, name: &str, kind: &str, port: u16, txt: Vec<Vec<u8>>) -> Announced {
            let key = (kind.to_owned(), name.to_owned());
            self.0.lock().unwrap().insert(key, (port, txt));
            Announced::Table(self.clone(), name.to_owned())
        }

        pub fn resolve(&self, name: &str, kind: &str) -> Option<Found> {
            let services = self.0.lock().unwrap();
            let (port, txt) = services.get(&(kind.to_owned(), name.to_owned()))?;
            Some(Found {
                address: SocketAddr::from(([127, 0, 0, 1], *port)),
                txt: txt.clone(),
            })
        }

        pub fn browse(&self, kind: &str) -> Vec<String> {
            let services = self.0.lock().unwrap();
            services
                .keys()
                .filter(|(of, _)| of == kind)
                .map(|(_, name)| name.clone())
                .collect()
        }

        pub fn knows(&self, name: &str) -> bool {
            self.0.lock().unwrap().keys().any(|(_, of)| of == name)
        }

        pub fn remove(&self, name: &str) {
            self.0.lock().unwrap().retain(|(_, of), _| of != name);
        }
    }

    /// Avahi's answer on a network with a computer that has these addresses
    /// ("": none of that kind). Asked over any protocol, it goes by the
    /// first reply, the one over IPv6.
    fn avahi(ipv4: &str, ipv6: &str, over: i32, wanted: i32) -> Option<Answer> {
        let first = if ipv6.is_empty() { IPV4 } else { IPV6 };
        let over = if over == ANY { first } else { over };
        let wanted = if wanted == ANY { over } else { wanted };
        let address = match (over, wanted) {
            (IPV4, IPV4) => ipv4,
            (_, IPV6) => ipv6,
            _ => "",
        };
        (!address.is_empty()).then(|| (2, address.to_owned(), 48621, vec![b"s=01".to_vec()]))
    }

    #[tokio::test]
    async fn an_address_on_the_home_network() {
        for (ipv4, ipv6, expected) in [
            ("192.168.1.20", "", Some("192.168.1.20:48621")),
            ("192.168.1.20", "2001:db8::20", Some("192.168.1.20:48621")),
            ("", "fe80::1", Some("[fe80::1%2]:48621")),
            ("", "fd00::1", Some("[fd00::1]:48621")),
            // None on the home network, nobody there
            ("203.0.113.20", "2001:db8::20", None),
            ("", "", None),
        ] {
            let found =
                at_home(|over, wanted| std::future::ready(avahi(ipv4, ipv6, over, wanted))).await;
            let address = found.as_ref().map(|found| found.address.to_string());
            assert_eq!(address.as_deref(), expected, "{ipv4:?} {ipv6:?}");
            assert!(found.is_none_or(|found| found.txt == [b"s=01"]));
        }
    }

    /// is_home() says what the service's unit allows
    #[test]
    fn the_unit_s_addresses() {
        let unit = include_str!(
            "../../../system_files/usr/lib/systemd/system/sterenn-family-link.service"
        );
        assert!(unit.contains("\nIPAddressDeny=any\n"));
        assert!(unit.contains(
            "\nIPAddressAllow=localhost link-local multicast 10.0.0.0/8 172.16.0.0/12 192.168.0.0/16 fc00::/7\n"
        ));
        let home = |address: &str| is_home(address.parse().unwrap());
        for address in [
            "10.0.0.2",
            "172.16.0.2",
            "172.31.255.2",
            "192.168.1.2",
            "169.254.3.4",
            "fe80::1",
            "fc00::1",
            "fd12:3456::1",
        ] {
            assert!(home(address), "{address}");
        }
        for address in [
            "9.9.9.9",
            "100.64.0.2",
            "172.32.0.2",
            "192.169.1.2",
            "2001:db8::1",
            "2a02:1::1",
            "fec0::1",
            "::ffff:9.9.9.9",
        ] {
            assert!(!home(address), "{address}");
        }
    }

    #[test]
    fn a_link_local_address_keeps_its_interface() {
        let at = |address: &str, interface: i32| {
            socket_address(address, 48621, interface).map(|address| address.to_string())
        };
        assert_eq!(at("192.168.1.20", 2).as_deref(), Some("192.168.1.20:48621"));
        assert_eq!(at("fe80::1", 3).as_deref(), Some("[fe80::1%3]:48621"));
        assert_eq!(at("fd00::1", 3).as_deref(), Some("[fd00::1]:48621"));
        assert_eq!(at("fe80::1", -1), None);
        assert_eq!(at("office.local", 2), None);
    }
}
