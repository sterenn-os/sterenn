// The link service and Avahi (family_link.rs), over D-Bus: a linked
// computer announces _sterenn-link._tcp under its random link id, which
// says nothing of the family; the other finds it by that id. While a code
// shows, _sterenn-pair._tcp carries the computer's name and the run's id
// (TXT "s=<hex>"), for the computer where the code is typed.

use std::net::{IpAddr, Ipv6Addr, SocketAddr, SocketAddrV6};
use std::time::Duration;

use futures_util::StreamExt;
use zbus::message::Type;
use zbus::{Connection, MatchRule, MessageStream, OwnedObjectPath};

const AVAHI: &str = "org.freedesktop.Avahi";
const SERVER: &str = "org.freedesktop.Avahi.Server";
const ENTRY_GROUP: &str = "org.freedesktop.Avahi.EntryGroup";
const BROWSER: &str = "org.freedesktop.Avahi.ServiceBrowser";
/// Any network interface, any protocol (IPv4 or IPv6)
const ANY: i32 = -1;

pub const LINK_TYPE: &str = "_sterenn-link._tcp";
pub const PAIR_TYPE: &str = "_sterenn-pair._tcp";

/// A service announced, while the group lives
pub struct Announced {
    bus: Connection,
    group: OwnedObjectPath,
}

impl Announced {
    pub async fn new(
        bus: &Connection,
        name: &str,
        kind: &str,
        port: u16,
        txt: Vec<Vec<u8>>,
    ) -> zbus::Result<Announced> {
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
        Ok(Announced {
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

    /// Still announced (Avahi may have restarted): 1 registering, 2
    /// established
    pub async fn alive(&self) -> bool {
        match self.call("GetState").await {
            Ok(reply) => reply
                .body()
                .deserialize::<i32>()
                .is_ok_and(|state| state == 1 || state == 2),
            Err(_) => false,
        }
    }

    pub async fn remove(self) {
        let _ = self.call("Free").await;
    }
}

/// Where a service is, and its TXT records
pub struct Found {
    pub address: SocketAddr,
    pub txt: Vec<Vec<u8>>,
}

/// Where the service of this name is now (Avahi gives up after a few
/// seconds when nobody answers)
pub async fn resolve(bus: &Connection, name: &str, kind: &str) -> Option<Found> {
    let reply = tokio::time::timeout(
        Duration::from_secs(8),
        bus.call_method(
            Some(AVAHI),
            "/",
            Some(SERVER),
            "ResolveService",
            &(ANY, ANY, name, kind, "local", ANY, 0u32),
        ),
    )
    .await
    .ok()?
    .ok()?;
    #[allow(clippy::type_complexity)]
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
    Some(Found {
        address: socket_address(&address, port, interface)?,
        txt,
    })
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

/// The names announced for this type, as Avahi finds them in `wait`
pub async fn browse(bus: &Connection, kind: &str, wait: Duration) -> Vec<String> {
    let mut names = Vec::new();
    // The browsers' signals are asked for before this browser exists, so
    // none is missed (Avahi 0.8 has no ServiceBrowserPrepare); its own are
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
mod tests {
    use super::*;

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
