//! The address that is bound, and the links that are printed for it.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

/// Without `--host`.
pub(super) const OWN_COMPUTER: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

/// The addresses under which the server is reached when it is bound to `host`.
/// Only an address that stands for all needs a look at the network interfaces.
pub(super) fn reachable(host: IpAddr) -> Vec<IpAddr> {
    if !host.is_unspecified() {
        return vec![host];
    }
    let interfaces = if_addrs::get_if_addrs().unwrap_or_else(|error| {
        tracing::warn!("The network addresses of this computer cannot be read: {error}");
        Vec::new()
    });
    let all = interfaces.into_iter().map(|interface| interface.addr.ip());
    let mut found = of_open_host(host, all);
    if found.is_empty() {
        found.push(match host {
            IpAddr::V4(_) => OWN_COMPUTER,
            IpAddr::V6(_) => IpAddr::from([0, 0, 0, 0, 0, 0, 0, 1]),
        });
    }
    found
}

/// Those of `all` that belong to `0.0.0.0` or `::`, each once. The address that
/// works on this computer comes first, because it is opened in the browser.
fn of_open_host(host: IpAddr, all: impl IntoIterator<Item = IpAddr>) -> Vec<IpAddr> {
    let mut found = Vec::new();
    for address in all {
        let fits = match address {
            IpAddr::V4(_) => host.is_ipv4(),
            // An address of a link works only together with the name of the
            // interface, which no `Host` has.
            IpAddr::V6(address) => host.is_ipv6() && !address.is_unicast_link_local(),
        };
        if fits && !found.contains(&address) {
            found.push(address);
        }
    }
    found.sort_by_key(|address| !address.is_loopback());
    found
}

/// The link for one address.
pub(super) fn link(address: IpAddr, port: u16, token: &str) -> String {
    // This puts an IPv6 address into brackets.
    let host = SocketAddr::new(address, port);
    format!("http://{host}/?t={token}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_of_an_open_host() {
        let all = ["127.0.0.1", "192.0.2.7", "::1", "2001:db8::7", "fe80::1"];
        let links = |host: &str| -> Vec<String> {
            let all = all.map(|address| address.parse().expect("an address"));
            of_open_host(host.parse().expect("an address"), all)
                .into_iter()
                .map(|address| link(address, 4190, "ab"))
                .collect()
        };
        assert_eq!(
            links("0.0.0.0"),
            ["http://127.0.0.1:4190/?t=ab", "http://192.0.2.7:4190/?t=ab"]
        );
        assert_eq!(
            links("::"),
            ["http://[::1]:4190/?t=ab", "http://[2001:db8::7]:4190/?t=ab"]
        );
    }

    #[test]
    fn a_single_host_has_one_link() {
        let host = IpAddr::from([192, 0, 2, 7]);
        assert_eq!(reachable(host), [host]);
    }
}
