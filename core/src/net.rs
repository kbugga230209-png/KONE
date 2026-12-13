//! Ping, DNS timing and adapter listing.
use crate::system::{powershell_json, run_any};
use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::net::{Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

#[derive(Debug, Serialize)]
pub struct Stats {
    pub sent: u32,
    pub received: u32,
    pub loss_pct: f64,
    pub min_ms: Option<f64>,
    pub avg_ms: Option<f64>,
    pub max_ms: Option<f64>,
    /// Mean difference between consecutive replies.
    pub jitter_ms: Option<f64>,
}

pub fn stats(sent: u32, times: &[f64]) -> Stats {
    let n = times.len();
    Stats {
        sent,
        received: n as u32,
        loss_pct: if sent == 0 {
            0.0
        } else {
            100.0 * f64::from(sent - n as u32) / f64::from(sent)
        },
        min_ms: times.iter().copied().reduce(f64::min),
        avg_ms: (n > 0).then(|| times.iter().sum::<f64>() / n as f64),
        max_ms: times.iter().copied().reduce(f64::max),
        jitter_ms: (n > 1).then(|| times.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f64>() / (n - 1) as f64),
    }
}

/// Accepts comma or space separated IPv4 addresses; rejects anything else.
pub fn parse_dns_list(s: &str) -> Result<Vec<String>> {
    s.split([',', ' '])
        .filter(|p| !p.is_empty())
        .map(|p| {
            Ok(p.parse::<Ipv4Addr>()
                .with_context(|| format!("Not an IPv4 address: {p}"))?
                .to_string())
        })
        .collect()
}

/// Reply time from one line of Windows `ping`. Keys on TTL= and "ms", which are not translated.
fn reply_ms(output: &str) -> Option<f64> {
    let line = output.lines().find(|l| l.contains("TTL="))?;
    let before_ms = &line[..line.find("ms")?];
    let digits = before_ms.rsplit(['=', '<']).next()?;
    digits.trim().replace(',', ".").parse().ok()
}

pub fn ping(host: &str, count: u32) -> Result<Stats> {
    if host.is_empty() || host.starts_with('-') || !host.chars().all(|c| c.is_ascii_alphanumeric() || ".-:".contains(c))
    {
        bail!("Invalid host name");
    }
    let count = count.clamp(1, 50);
    let mut times = Vec::new();
    for _ in 0..count {
        let out = run_any("ping", &["-4", "-n", "1", "-w", "1000", host])?;
        times.extend(reply_ms(&out));
    }
    Ok(stats(count, &times))
}

/// Times real system name resolution — the DNS step every game and browser
/// runs before connecting, deliberately separate from ICMP ping. Three
/// samples; an unresolvable name is an error, not packet loss.
pub fn lookup(domain: &str) -> Result<Stats> {
    if domain.is_empty() || !domain.chars().all(|c| c.is_ascii_alphanumeric() || ".-:".contains(c)) {
        bail!("Invalid host name");
    }
    let mut times = Vec::new();
    for _ in 0..3 {
        let start = Instant::now();
        let addrs = (domain, 0u16).to_socket_addrs().collect::<Result<Vec<_>, _>>()?;
        if !addrs.is_empty() {
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
    }
    if times.is_empty() {
        bail!("Could not resolve {domain}");
    }
    Ok(stats(3, &times))
}

fn dns_query(domain: &str, id: u16) -> Vec<u8> {
    let mut p = id.to_be_bytes().to_vec();
    p.extend([1, 0, 0, 1, 0, 0, 0, 0, 0, 0]); // recursion desired, one question
    for label in domain.split('.') {
        p.push(label.len() as u8);
        p.extend(label.bytes());
    }
    p.extend([0, 0, 1, 0, 1]); // type A, class IN
    p
}

/// Times real DNS lookups against one resolver.
pub fn dns_test(server: SocketAddr) -> Result<Stats> {
    let socket = UdpSocket::bind("0.0.0.0:0")?;
    socket.set_read_timeout(Some(Duration::from_secs(1)))?;
    socket.connect(server)?;
    let domains = [
        "example.com",
        "wikipedia.org",
        "microsoft.com",
        "github.com",
        "cloudflare.com",
    ];
    let mut times = Vec::new();
    for (i, domain) in domains.iter().enumerate() {
        let id = 0x4b00 + i as u16;
        let start = Instant::now();
        socket.send(&dns_query(domain, id))?;
        let mut buf = [0u8; 512];
        while let Ok(n) = socket.recv(&mut buf) {
            // Match the id (ignore late replies) and require a successful response.
            if n >= 12 && buf[..2] == id.to_be_bytes() {
                if buf[3] & 0x0f == 0 {
                    times.push(start.elapsed().as_secs_f64() * 1000.0);
                }
                break;
            }
        }
    }
    Ok(stats(domains.len() as u32, &times))
}

pub fn adapters() -> Result<serde_json::Value> {
    // An adapter can exist without an IPv4 interface (or without any IP
    // configuration at all); Get-NetIPConfiguration then throws from inside
    // its module, which -ErrorAction SilentlyContinue does not suppress.
    // Each optional query is guarded so one odd adapter cannot fail the list.
    powershell_json(
        "@(Get-NetAdapter -Physical | ForEach-Object { \
           $idx = $_.ifIndex; $c = $null; \
           try { $c = Get-NetIPConfiguration -InterfaceIndex $idx -ErrorAction Stop } catch {}; \
           $gw = $null; if ($c) { $gw = $c.IPv4DefaultGateway.NextHop }; \
           $dns = @(); \
           try { $dns = @((Get-DnsClientServerAddress -InterfaceIndex $idx -AddressFamily IPv4).ServerAddresses) } catch {}; \
           [pscustomobject]@{ name=$_.Name; description=$_.InterfaceDescription; status=\"$($_.Status)\"; speed=$_.LinkSpeed; \
             guid=\"$($_.InterfaceGuid)\".Trim('{}'); gateway=$gw; dns=$dns } })",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ping_lines() {
        assert_eq!(reply_ms("Reply from 1.1.1.1: bytes=32 time=14ms TTL=58"), Some(14.0));
        assert_eq!(reply_ms("Antwort von 1.1.1.1: Bytes=32 Zeit<1ms TTL=58"), Some(1.0));
        assert_eq!(reply_ms("Request timed out."), None);
    }

    #[test]
    fn loss_and_jitter() {
        let s = stats(4, &[10.0, 14.0, 12.0]);
        assert_eq!((s.loss_pct, s.jitter_ms, s.avg_ms), (25.0, Some(3.0), Some(12.0)));
    }

    #[test]
    fn dns_list_rejects_injection() {
        assert_eq!(parse_dns_list("1.1.1.1, 8.8.8.8").unwrap().len(), 2);
        assert!(parse_dns_list("1.1.1.1'; calc; '").is_err());
    }

    #[test]
    #[test]
    fn lookup_times_name_resolution_not_icmp() {
        // localhost resolves from the hosts file: no network needed.
        let s = lookup("localhost").unwrap();
        assert_eq!(s.received, 3);
        assert!(s.avg_ms.is_some());
        assert!(lookup("").is_err());
    }

    fn dns_test_times_replies_from_a_local_server() {
        let server = UdpSocket::bind("127.0.0.1:0").unwrap();
        let addr = server.local_addr().unwrap();
        std::thread::spawn(move || {
            let mut buf = [0u8; 512];
            for _ in 0..5 {
                let (n, from) = server.recv_from(&mut buf).unwrap();
                buf[2] = 0x81;
                buf[3] = 0x80;
                server.send_to(&buf[..n], from).unwrap();
            }
        });
        assert_eq!(dns_test(addr).unwrap().received, 5);
    }
}
