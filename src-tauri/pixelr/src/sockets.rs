// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.
// Изменено в CorpaIs: см. README.md рядом.

//! Which program talks to whom: open connections and ports.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, GetExtendedUdpTable, MIB_TCPROW_LH, MIB_TCPROW_LH_0, SetTcpEntry, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID, MIB_UDP6ROW_OWNER_PID, MIB_UDPROW_OWNER_PID, TCP_TABLE_OWNER_PID_CONNECTIONS, TCP_TABLE_OWNER_PID_LISTENER, UDP_TABLE_OWNER_PID,
};
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// Waits for others to connect.
    Listening,
    Connected,
    /// Opening or closing.
    Passing,
    /// UDP knows no connections.
    Open,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Socket {
    pub tcp: bool,
    pub local: SocketAddr,
    pub remote: Option<SocketAddr>,
    pub state: State,
    pub pid: u32,
}

/// The rows of one of Windows' tables: how many, then one after the other.
fn table<R: Copy>(ask: impl Fn(*mut std::ffi::c_void, *mut u32) -> u32) -> Vec<R> {
    const TOO_SMALL: u32 = 122;
    let mut size = 64 * 1024u32;
    for _ in 0..6 {
        let mut buf = vec![0u64; (size as usize).div_ceil(8)];
        size = (buf.len() * 8) as u32;
        match ask(buf.as_mut_ptr().cast(), &mut size) {
            0 => {
                // SAFETY: a count, then as many rows of this kind; all are made of u32.
                let n = unsafe { *buf.as_ptr().cast::<u32>() } as usize;
                let room = (buf.len() * 8 - 4) / size_of::<R>();
                return unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<u8>().add(4).cast::<R>(), n.min(room)) }.to_vec();
            }
            // More came in meanwhile.
            TOO_SMALL => size += 16 * 1024,
            _ => return Vec::new(),
        }
    }
    Vec::new()
}

/// Ports are in network order in the lower half.
fn port(raw: u32) -> u16 {
    u16::from_be(raw as u16)
}

fn v4(addr: u32, p: u32) -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::from(addr.to_ne_bytes())), port(p))
}

fn v6(addr: [u8; 16], p: u32) -> SocketAddr {
    SocketAddr::new(IpAddr::V6(Ipv6Addr::from(addr)), port(p))
}

fn state(raw: u32) -> State {
    const ESTABLISHED: u32 = 5;
    if raw == ESTABLISHED { State::Connected } else { State::Passing }
}

/// Every open connection and port. Ports that wait and connections come from a
/// table each: in Windows' table of both, some builds of Windows 11 give a wrong
/// state for one connection in eight, and for nearly every port that waits.
pub fn all() -> Vec<Socket> {
    let (four, six) = (u32::from(AF_INET.0), u32::from(AF_INET6.0));
    let waits = |local, pid| Socket { tcp: true, local, remote: None, state: State::Listening, pid };
    let connected = |local, remote, raw, pid| Socket { tcp: true, local, remote: Some(remote), state: state(raw), pid };
    let udp = |local, pid| Socket { tcp: false, local, remote: None, state: State::Open, pid };
    let tcp4 = |class| table::<MIB_TCPROW_OWNER_PID>(|p, n| unsafe { GetExtendedTcpTable(Some(p), n, false, four, class, 0) });
    let tcp6 = |class| table::<MIB_TCP6ROW_OWNER_PID>(|p, n| unsafe { GetExtendedTcpTable(Some(p), n, false, six, class, 0) });
    let u4 = table::<MIB_UDPROW_OWNER_PID>(|p, n| unsafe { GetExtendedUdpTable(Some(p), n, false, four, UDP_TABLE_OWNER_PID, 0) });
    let u6 = table::<MIB_UDP6ROW_OWNER_PID>(|p, n| unsafe { GetExtendedUdpTable(Some(p), n, false, six, UDP_TABLE_OWNER_PID, 0) });
    let listening4 = tcp4(TCP_TABLE_OWNER_PID_LISTENER).into_iter().map(|r| waits(v4(r.dwLocalAddr, r.dwLocalPort), r.dwOwningPid));
    let listening6 = tcp6(TCP_TABLE_OWNER_PID_LISTENER).into_iter().map(|r| waits(v6(r.ucLocalAddr, r.dwLocalPort), r.dwOwningPid));
    let open4 = tcp4(TCP_TABLE_OWNER_PID_CONNECTIONS).into_iter().map(|r| connected(v4(r.dwLocalAddr, r.dwLocalPort), v4(r.dwRemoteAddr, r.dwRemotePort), r.dwState, r.dwOwningPid));
    let open6 = tcp6(TCP_TABLE_OWNER_PID_CONNECTIONS).into_iter().map(|r| connected(v6(r.ucLocalAddr, r.dwLocalPort), v6(r.ucRemoteAddr, r.dwRemotePort), r.dwState, r.dwOwningPid));
    listening4
        .chain(listening6)
        .chain(open4)
        .chain(open6)
        .chain(u4.into_iter().map(|r| udp(v4(r.dwLocalAddr, r.dwLocalPort), r.dwOwningPid)))
        .chain(u6.into_iter().map(|r| udp(v6(r.ucLocalAddr, r.dwLocalPort), r.dwOwningPid)))
        .collect()
}

/// Cuts a connection off, for both ends. It takes an administrator, and
/// Windows can do it only for the older kind of address.
pub fn cut(local: SocketAddr, remote: SocketAddr) -> windows::core::Result<()> {
    const DELETE: u32 = 12;
    let (SocketAddr::V4(l), SocketAddr::V4(r)) = (local, remote) else { return Err(windows::Win32::Foundation::ERROR_NOT_SUPPORTED.into()) };
    let raw = |a: std::net::SocketAddrV4| (u32::from_ne_bytes(a.ip().octets()), u32::from(a.port().to_be()));
    let (from, to) = (raw(l), raw(r));
    let row = MIB_TCPROW_LH { Anonymous: MIB_TCPROW_LH_0 { dwState: DELETE }, dwLocalAddr: from.0, dwLocalPort: from.1, dwRemoteAddr: to.0, dwRemotePort: to.1 };
    windows::Win32::Foundation::WIN32_ERROR(unsafe { SetTcpEntry(&row) }).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{TcpListener, TcpStream, UdpSocket};

    /// Many times over: one of Windows' tables is right only most of the time.
    #[test]
    fn our_own_sockets_are_in_the_list() {
        let me = std::process::id();
        for round in 0..200 {
            for home in ["127.0.0.1:0", "[::1]:0"] {
                let server = TcpListener::bind(home).unwrap();
                let at = server.local_addr().unwrap();
                let client = TcpStream::connect(at).unwrap();
                let from = client.local_addr().unwrap();
                let udp = UdpSocket::bind(home).unwrap();
                let all = all();
                for ours in [
                    Socket { tcp: true, local: at, remote: None, state: State::Listening, pid: me },
                    Socket { tcp: true, local: from, remote: Some(at), state: State::Connected, pid: me },
                    Socket { tcp: true, local: at, remote: Some(from), state: State::Connected, pid: me },
                    Socket { tcp: false, local: udp.local_addr().unwrap(), remote: None, state: State::Open, pid: me },
                ] {
                    let there: Vec<_> = all.iter().filter(|o| o.local == ours.local).collect();
                    assert!(there.contains(&&ours), "round {round}: no {ours:?} in {} rows, but {there:?}", all.len());
                }
            }
        }
    }

    #[test]
    fn a_closing_connection_is_not_a_connected_one() {
        const TIME_WAIT: u32 = 11;
        assert_eq!((state(5), state(TIME_WAIT)), (State::Connected, State::Passing));
    }

    #[test]
    fn a_port_is_turned_around() {
        assert_eq!(port(0x5000), 80);
        assert_eq!(v4(u32::from_ne_bytes([192, 168, 1, 2]), 0xBB01).to_string(), "192.168.1.2:443");
    }
}
