use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use formremote_proto::Result;

fn private_v4(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_loopback() || ip.is_link_local()
}

fn private_v6(ip: Ipv6Addr) -> bool {
    match ip.to_ipv4_mapped() {
        Some(v4) => private_v4(v4),
        None => ip.is_loopback() || (ip.segments()[0] & 0xfe00) == 0xfc00 || (ip.segments()[0] & 0xffc0) == 0xfe80,
    }
}

/// True for an address that no router carries over the internet: RFC 1918,
/// RFC 3927 and RFC 4193 addresses, IPv6 link-local ones, and this computer.
pub fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => private_v4(v4),
        IpAddr::V6(v6) => private_v6(v6),
    }
}

/// The private addresses of this computer that another one can reach. IPv6
/// link-local addresses are left out, because they mean nothing without the
/// name of a network card.
pub fn private_addresses() -> Result<Vec<IpAddr>> {
    let mut found: Vec<IpAddr> = if_addrs::get_if_addrs()?
        .into_iter()
        .filter(|card| card.is_oper_up())
        .map(|card| card.ip())
        .filter(|ip| is_private(*ip) && !ip.is_loopback())
        .filter(|ip| !matches!(ip, IpAddr::V6(v6) if (v6.segments()[0] & 0xffc0) == 0xfe80))
        .collect();
    found.sort_by_key(|ip| (ip.is_ipv6(), matches!(ip, IpAddr::V4(v4) if v4.is_link_local()), *ip));
    found.dedup();
    Ok(found)
}
