// Upstream DNS for the proxy. Every connection the proxy opens resolves the
// target host here, so the DNS server chosen in Protection > DNS protection
// decides which addresses sites resolve to (the browser itself does no DNS
// for proxied traffic). Supported: DNS-over-HTTPS, DNS-over-TLS and plain
// DNS (UDP, TCP on truncation). "System DNS" uses the operating system.
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub enum Upstream {
    System,
    Udp(Vec<SocketAddr>),
    Doh { host: String, path: String, addrs: Vec<SocketAddr> },
    Dot { host: String, addrs: Vec<SocketAddr> },
}

type TlsConn = rustls::StreamOwned<rustls::ClientConnection, TcpStream>;

struct Resolver {
    upstream: Arc<Upstream>,
    generation: u64,
    note: Option<String>,
    last_error: Option<String>,
    cache: HashMap<String, (Vec<IpAddr>, Instant)>,
    idle: Vec<(u64, TlsConn)>,
}

fn resolver() -> &'static Mutex<Resolver> {
    static R: OnceLock<Mutex<Resolver>> = OnceLock::new();
    R.get_or_init(|| {
        Mutex::new(Resolver {
            upstream: Arc::new(Upstream::System),
            generation: 0,
            note: None,
            last_error: None,
            cache: HashMap::new(),
            idle: Vec::new(),
        })
    })
}

fn guard() -> std::sync::MutexGuard<'static, Resolver> {
    resolver().lock().unwrap_or_else(|p| p.into_inner())
}

struct Known {
    name: &'static str,
    doh: &'static str,
    dot: &'static str,
    ips: &'static [&'static str],
}

const KNOWN: &[Known] = &[
    Known { name: "AdGuard DNS", doh: "dns.adguard-dns.com", dot: "dns.adguard-dns.com", ips: &["94.140.14.14", "94.140.15.15"] },
    Known { name: "AdGuard DNS Family Protection", doh: "family.adguard-dns.com", dot: "family.adguard-dns.com", ips: &["94.140.14.15", "94.140.15.16"] },
    Known { name: "AdGuard DNS Non-filtering", doh: "unfiltered.adguard-dns.com", dot: "unfiltered.adguard-dns.com", ips: &["94.140.14.140", "94.140.14.141"] },
    Known { name: "Google DNS", doh: "dns.google", dot: "dns.google", ips: &["8.8.8.8", "8.8.4.4"] },
    Known { name: "Cloudflare DNS", doh: "cloudflare-dns.com", dot: "cloudflare-dns.com", ips: &["1.1.1.1", "1.0.0.1"] },
    Known { name: "Cloudflare for Families – Malware Blocking", doh: "security.cloudflare-dns.com", dot: "security.cloudflare-dns.com", ips: &["1.1.1.2", "1.0.0.2"] },
    Known { name: "Cloudflare for Families – Malware and Adult Content", doh: "family.cloudflare-dns.com", dot: "family.cloudflare-dns.com", ips: &["1.1.1.3", "1.0.0.3"] },
    Known { name: "OpenDNS", doh: "doh.opendns.com", dot: "dns.opendns.com", ips: &["208.67.222.222", "208.67.220.220"] },
    Known { name: "OpenDNS with Family Shield", doh: "doh.familyshield.opendns.com", dot: "familyshield.opendns.com", ips: &["208.67.222.123", "208.67.220.123"] },
    Known { name: "Quad9", doh: "dns.quad9.net", dot: "dns.quad9.net", ips: &["9.9.9.9", "149.112.112.112"] },
];

fn addrs(ips: &[&str], port: u16) -> Vec<SocketAddr> {
    ips.iter()
        .filter_map(|ip| ip.parse::<IpAddr>().ok())
        .map(|ip| SocketAddr::new(ip, port))
        .collect()
}

/// Split "host[:port]" (with optional [v6] brackets).
fn host_port(text: &str, default_port: u16) -> Option<(String, u16)> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(rest) = text.strip_prefix('[') {
        let (h, tail) = rest.split_once(']')?;
        let port = tail.strip_prefix(':').map(|p| p.parse().ok()).unwrap_or(Some(default_port))?;
        return Some((h.to_string(), port));
    }
    if text.matches(':').count() > 1 {
        return Some((text.to_string(), default_port)); // bare IPv6
    }
    match text.split_once(':') {
        Some((h, p)) => Some((h.to_string(), p.parse().ok()?)),
        None => Some((text.to_string(), default_port)),
    }
}

/// Addresses for an upstream server's own hostname: IP literals directly,
/// otherwise through the bootstrap servers (plain DNS) or, without any, the
/// operating system.
fn bootstrap(host: &str, port: u16, bootstrap: &[String]) -> Result<Vec<SocketAddr>, String> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    let servers: Vec<SocketAddr> = bootstrap
        .iter()
        .filter_map(|b| host_port(b, 53))
        .filter_map(|(h, p)| h.parse::<IpAddr>().ok().map(|ip| SocketAddr::new(ip, p)))
        .collect();
    let ips = if servers.is_empty() {
        (host, port)
            .to_socket_addrs()
            .map_err(|e| format!("could not resolve {host}: {e}"))?
            .map(|a| a.ip())
            .collect::<Vec<_>>()
    } else {
        lookup_with(&Upstream::Udp(servers), host, 0)
            .map_err(|e| format!("could not resolve {host} through the bootstrap servers: {e}"))?
            .0
    };
    if ips.is_empty() {
        return Err(format!("{host} has no address"));
    }
    Ok(ips.into_iter().map(|ip| SocketAddr::new(ip, port)).collect())
}

/// Build the upstream for a DNS server choice. `address` is used for custom
/// servers (https://…, tls://…, udp://…, or a plain IP).
pub fn upstream_for(name: &str, protocol: &str, address: &str, boot: &[String]) -> Result<(Upstream, Option<String>), String> {
    if name.is_empty() || name == "System DNS" {
        return Ok((Upstream::System, None));
    }
    let unsupported = matches!(protocol, "DNSCrypt" | "DNS-over-QUIC");
    if let Some(k) = KNOWN.iter().find(|k| k.name == name) {
        let note = unsupported.then(|| format!("{protocol} is not supported; using DNS-over-HTTPS"));
        let up = match protocol {
            "Regular" => Upstream::Udp(addrs(k.ips, 53)),
            "DNS-over-TLS" => Upstream::Dot { host: k.dot.to_string(), addrs: addrs(k.ips, 853) },
            _ => Upstream::Doh { host: k.doh.to_string(), path: "/dns-query".to_string(), addrs: addrs(k.ips, 443) },
        };
        return Ok((up, note));
    }
    let address = address.trim();
    if address.is_empty() {
        return Err(format!("no address is known for the DNS server \"{name}\""));
    }
    let lower = address.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("https://") {
        let (authority, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &address["https://".len() + i..]),
            None => (rest, "/dns-query"),
        };
        let (host, port) = host_port(authority, 443).ok_or("bad DNS-over-HTTPS address")?;
        let addrs = bootstrap(&host, port, boot)?;
        return Ok((Upstream::Doh { host, path: path.to_string(), addrs }, None));
    }
    if let Some(rest) = lower.strip_prefix("tls://") {
        let (host, port) = host_port(rest.trim_end_matches('/'), 853).ok_or("bad DNS-over-TLS address")?;
        let addrs = bootstrap(&host, port, boot)?;
        return Ok((Upstream::Dot { host, addrs }, None));
    }
    if lower.starts_with("quic://") || lower.starts_with("sdns://") || lower.starts_with("h3://") {
        return Err("DNS-over-QUIC and DNSCrypt servers are not supported; use an https:// or tls:// address".to_string());
    }
    let mut servers = Vec::new();
    for part in lower.trim_start_matches("udp://").trim_start_matches("tcp://").split([',', ' ']) {
        if part.is_empty() {
            continue;
        }
        let (h, p) = host_port(part, 53).ok_or("bad DNS server address")?;
        let ip: IpAddr = h.parse().map_err(|_| format!("\"{part}\" is not an IP address; use https://, tls:// or an IP"))?;
        servers.push(SocketAddr::new(ip, p));
    }
    if servers.is_empty() {
        return Err("bad DNS server address".to_string());
    }
    Ok((Upstream::Udp(servers), None))
}

/// Apply a DNS server choice. Returns a note when the protocol had to change.
pub fn configure(name: &str, protocol: &str, address: &str, boot: &[String]) -> Result<Option<String>, String> {
    let (up, note) = upstream_for(name, protocol, address, boot)?;
    let mut r = guard();
    if *r.upstream != up {
        r.upstream = Arc::new(up);
        r.generation += 1;
        r.cache.clear();
        r.idle.clear();
        r.last_error = None;
    }
    r.note = note.clone();
    Ok(note)
}

pub fn describe() -> serde_json::Value {
    let r = guard();
    let (kind, server) = match &*r.upstream {
        Upstream::System => ("system", String::new()),
        Upstream::Udp(a) => ("udp", a.first().map(|a| a.to_string()).unwrap_or_default()),
        Upstream::Doh { host, path, .. } => ("https", format!("https://{host}{path}")),
        Upstream::Dot { host, .. } => ("tls", format!("tls://{host}")),
    };
    serde_json::json!({ "kind": kind, "server": server, "note": r.note, "lastError": r.last_error })
}

/// Resolve `host:port` for an outgoing connection.
pub fn resolve(host: &str, port: u16) -> std::io::Result<Vec<SocketAddr>> {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    let (up, generation) = {
        let mut r = guard();
        let key = host.to_ascii_lowercase();
        if let Some((ips, until)) = r.cache.get(&key) {
            if *until > Instant::now() {
                return Ok(ips.iter().map(|ip| SocketAddr::new(*ip, port)).collect());
            }
            r.cache.remove(&key);
        }
        (Arc::clone(&r.upstream), r.generation)
    };
    // Names that only make sense locally always go to the OS resolver.
    let local = !host.contains('.') || host.ends_with(".local") || host.ends_with(".lan") || host.ends_with(".internal") || host.ends_with(".home.arpa");
    if matches!(*up, Upstream::System) || local {
        return (host, port).to_socket_addrs().map(|a| a.collect());
    }
    match lookup_with(&up, host, generation) {
        Ok((ips, ttl)) => {
            if ips.iter().all(|ip| ip.is_unspecified()) && !ips.is_empty() {
                return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "blocked by the DNS server"));
            }
            if ips.is_empty() {
                return Err(std::io::Error::new(std::io::ErrorKind::NotFound, format!("{host}: no such host")));
            }
            let mut r = guard();
            if r.generation == generation {
                if r.cache.len() > 4096 {
                    let now = Instant::now();
                    r.cache.retain(|_, (_, until)| *until > now);
                    if r.cache.len() > 4096 {
                        r.cache.clear();
                    }
                }
                let ttl = ttl.clamp(30, 3600);
                r.cache.insert(host.to_ascii_lowercase(), (ips.clone(), Instant::now() + Duration::from_secs(ttl as u64)));
                r.last_error = None;
            }
            Ok(ips.into_iter().map(|ip| SocketAddr::new(ip, port)).collect())
        }
        Err(err) => {
            // The chosen server is unreachable: keep the network working
            // through the system resolver and report the failure.
            guard().last_error = Some(err.clone());
            (host, port).to_socket_addrs().map(|a| a.collect())
        }
    }
}

/// Look up A and AAAA records (IPv4 first). Returns the addresses and the
/// smallest TTL.
fn lookup_with(up: &Upstream, host: &str, generation: u64) -> Result<(Vec<IpAddr>, u32), String> {
    let mut ips = Vec::new();
    let mut ttl = u32::MAX;
    let mut nx = false;
    for qtype in [1u16, 28u16] {
        let id = query_id();
        let query = build_query(id, host, qtype);
        let reply = match up {
            Upstream::System => return Err("system".to_string()),
            Upstream::Udp(servers) => exchange_udp(servers, &query)?,
            Upstream::Doh { host: h, path, addrs } => exchange_tls(h, addrs, generation, |s| doh_exchange(s, h, path, &query))?,
            Upstream::Dot { host: h, addrs } => exchange_tls(h, addrs, generation, |s| dot_exchange(s, &query))?,
        };
        match parse_reply(&reply, id) {
            Ok((found, t)) => {
                ttl = ttl.min(t);
                ips.extend(found);
            }
            Err(ReplyError::NxDomain) => nx = true,
            Err(ReplyError::Bad(e)) => {
                if qtype == 1 {
                    return Err(e);
                }
            }
        }
        if nx {
            break;
        }
    }
    if ttl == u32::MAX {
        ttl = 60;
    }
    Ok((ips, ttl))
}

fn query_id() -> u16 {
    let mut b = [0u8; 2];
    let _ = ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut b);
    u16::from_be_bytes(b)
}

pub(crate) fn build_query(id: u16, host: &str, qtype: u16) -> Vec<u8> {
    let mut q = Vec::with_capacity(32 + host.len());
    q.extend_from_slice(&id.to_be_bytes());
    q.extend_from_slice(&[0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0]); // RD, 1 question
    for label in host.trim_end_matches('.').split('.') {
        let l = &label.as_bytes()[..label.len().min(63)];
        q.push(l.len() as u8);
        q.extend_from_slice(l);
    }
    q.push(0);
    q.extend_from_slice(&qtype.to_be_bytes());
    q.extend_from_slice(&[0, 1]);
    q
}

#[derive(Debug)]
pub(crate) enum ReplyError {
    NxDomain,
    Bad(String),
}

fn skip_name(msg: &[u8], mut pos: usize) -> Option<usize> {
    loop {
        let len = *msg.get(pos)? as usize;
        if len == 0 {
            return Some(pos + 1);
        }
        if len & 0xC0 == 0xC0 {
            return Some(pos + 2);
        }
        pos += 1 + len;
    }
}

pub(crate) fn parse_reply(msg: &[u8], id: u16) -> Result<(Vec<IpAddr>, u32), ReplyError> {
    let bad = |s: &str| ReplyError::Bad(s.to_string());
    if msg.len() < 12 {
        return Err(bad("short DNS reply"));
    }
    if u16::from_be_bytes([msg[0], msg[1]]) != id {
        return Err(bad("DNS reply id mismatch"));
    }
    let rcode = msg[3] & 0x0F;
    if rcode == 3 {
        return Err(ReplyError::NxDomain);
    }
    if rcode != 0 {
        return Err(ReplyError::Bad(format!("DNS server error {rcode}")));
    }
    let qd = u16::from_be_bytes([msg[4], msg[5]]) as usize;
    let an = u16::from_be_bytes([msg[6], msg[7]]) as usize;
    let mut pos = 12;
    for _ in 0..qd {
        pos = skip_name(msg, pos).ok_or_else(|| bad("bad DNS question"))? + 4;
    }
    let mut ips = Vec::new();
    let mut ttl = u32::MAX;
    for _ in 0..an {
        pos = skip_name(msg, pos).ok_or_else(|| bad("bad DNS answer"))?;
        let h = msg.get(pos..pos + 10).ok_or_else(|| bad("bad DNS answer"))?;
        let rtype = u16::from_be_bytes([h[0], h[1]]);
        let rttl = u32::from_be_bytes([h[4], h[5], h[6], h[7]]);
        let rlen = u16::from_be_bytes([h[8], h[9]]) as usize;
        let data = msg.get(pos + 10..pos + 10 + rlen).ok_or_else(|| bad("bad DNS answer"))?;
        match (rtype, rlen) {
            (1, 4) => {
                ips.push(IpAddr::V4(Ipv4Addr::new(data[0], data[1], data[2], data[3])));
                ttl = ttl.min(rttl);
            }
            (28, 16) => {
                let mut b = [0u8; 16];
                b.copy_from_slice(data);
                ips.push(IpAddr::from(b));
                ttl = ttl.min(rttl);
            }
            _ => {}
        }
        pos += 10 + rlen;
    }
    Ok((ips, ttl))
}

fn exchange_udp(servers: &[SocketAddr], query: &[u8]) -> Result<Vec<u8>, String> {
    let mut last = "no DNS server".to_string();
    for attempt in 0..2 {
        for server in servers {
            let bind = if server.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
            let sock = match UdpSocket::bind(bind) {
                Ok(s) => s,
                Err(e) => {
                    last = e.to_string();
                    continue;
                }
            };
            let _ = sock.set_read_timeout(Some(Duration::from_millis(1500 + attempt * 1000)));
            if let Err(e) = sock.send_to(query, server) {
                last = e.to_string();
                continue;
            }
            let mut buf = [0u8; 4096];
            loop {
                match sock.recv_from(&mut buf) {
                    Ok((n, from)) if from == *server && n >= 4 && buf[..2] == query[..2] => {
                        if buf[2] & 0x02 != 0 {
                            // Truncated: repeat over TCP.
                            return exchange_tcp(server, query);
                        }
                        return Ok(buf[..n].to_vec());
                    }
                    Ok(_) => continue,
                    Err(e) => {
                        last = format!("{server}: {e}");
                        break;
                    }
                }
            }
        }
    }
    Err(last)
}

fn exchange_tcp(server: &SocketAddr, query: &[u8]) -> Result<Vec<u8>, String> {
    let mut s = TcpStream::connect_timeout(server, Duration::from_secs(4)).map_err(|e| e.to_string())?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    dot_exchange(&mut s, query)
}

fn dot_exchange<S: Read + Write>(s: &mut S, query: &[u8]) -> Result<Vec<u8>, String> {
    let mut msg = (query.len() as u16).to_be_bytes().to_vec();
    msg.extend_from_slice(query);
    s.write_all(&msg).map_err(|e| e.to_string())?;
    s.flush().map_err(|e| e.to_string())?;
    let mut len = [0u8; 2];
    s.read_exact(&mut len).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; u16::from_be_bytes(len) as usize];
    s.read_exact(&mut buf).map_err(|e| e.to_string())?;
    Ok(buf)
}

fn doh_exchange<S: Read + Write>(s: &mut S, host: &str, path: &str, query: &[u8]) -> Result<Vec<u8>, String> {
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: CleanNet\r\nContent-Type: application/dns-message\r\nAccept: application/dns-message\r\nContent-Length: {}\r\n\r\n",
        query.len()
    );
    let mut req = head.into_bytes();
    req.extend_from_slice(query);
    s.write_all(&req).map_err(|e| e.to_string())?;
    s.flush().map_err(|e| e.to_string())?;
    // Read the response head.
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > 16384 {
            return Err("DoH response head too large".to_string());
        }
        let n = s.read(&mut byte).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("DoH server closed the connection".to_string());
        }
        head.push(byte[0]);
    }
    let text = String::from_utf8_lossy(&head).to_string();
    let status = text.split_whitespace().nth(1).unwrap_or("");
    let mut length: Option<usize> = None;
    let mut chunked = false;
    for line in text.lines().skip(1) {
        if let Some((k, v)) = line.split_once(':') {
            let k = k.trim().to_ascii_lowercase();
            if k == "content-length" {
                length = v.trim().parse().ok();
            } else if k == "transfer-encoding" && v.to_ascii_lowercase().contains("chunked") {
                chunked = true;
            }
        }
    }
    let body = if chunked {
        let mut body = Vec::new();
        loop {
            let mut line = Vec::new();
            while !line.ends_with(b"\r\n") {
                let n = s.read(&mut byte).map_err(|e| e.to_string())?;
                if n == 0 {
                    return Err("DoH chunked body ended early".to_string());
                }
                line.push(byte[0]);
            }
            let size_text = String::from_utf8_lossy(&line[..line.len() - 2]).to_string();
            let size = usize::from_str_radix(size_text.split(';').next().unwrap_or("").trim(), 16)
                .map_err(|_| "bad DoH chunk".to_string())?;
            let mut chunk = vec![0u8; size + 2];
            s.read_exact(&mut chunk).map_err(|e| e.to_string())?;
            if size == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..size]);
            if body.len() > 65535 {
                return Err("DoH body too large".to_string());
            }
        }
        body
    } else {
        let len = length.ok_or("DoH response has no length")?;
        if len > 65535 {
            return Err("DoH body too large".to_string());
        }
        let mut body = vec![0u8; len];
        s.read_exact(&mut body).map_err(|e| e.to_string())?;
        body
    };
    if status != "200" {
        return Err(format!("DoH server answered HTTP {status}"));
    }
    Ok(body)
}

fn tls_connect(host: &str, addrs: &[SocketAddr]) -> Result<TlsConn, String> {
    crate::certs::install_tls_provider();
    static CONFIG: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    let config = Arc::clone(CONFIG.get_or_init(|| {
        let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let mut cfg = rustls::ClientConfig::builder().with_root_certificates(roots).with_no_client_auth();
        cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
        Arc::new(cfg)
    }));
    let name = rustls_pki_types::ServerName::try_from(host.to_string()).map_err(|_| format!("bad DNS server name {host}"))?;
    let mut last = format!("{host}: no address");
    for addr in addrs {
        match TcpStream::connect_timeout(addr, Duration::from_secs(4)) {
            Ok(tcp) => {
                let _ = tcp.set_read_timeout(Some(Duration::from_secs(6)));
                let _ = tcp.set_write_timeout(Some(Duration::from_secs(6)));
                let _ = tcp.set_nodelay(true);
                let conn = rustls::ClientConnection::new(Arc::clone(&config), name.clone()).map_err(|e| e.to_string())?;
                return Ok(rustls::StreamOwned::new(conn, tcp));
            }
            Err(e) => last = format!("{addr}: {e}"),
        }
    }
    Err(last)
}

/// Run one exchange over a pooled TLS connection; a stale pooled connection
/// is retried once on a fresh one.
fn exchange_tls<F>(host: &str, addrs: &[SocketAddr], generation: u64, mut f: F) -> Result<Vec<u8>, String>
where
    F: FnMut(&mut TlsConn) -> Result<Vec<u8>, String>,
{
    let pooled = {
        let mut r = guard();
        let i = r.idle.iter().position(|(g, _)| *g == generation);
        i.map(|i| r.idle.swap_remove(i).1)
    };
    if let Some(mut conn) = pooled {
        if let Ok(reply) = f(&mut conn) {
            put_back(generation, conn);
            return Ok(reply);
        }
    }
    let mut conn = tls_connect(host, addrs)?;
    let reply = f(&mut conn).map_err(|e| format!("{host}: {e}"))?;
    put_back(generation, conn);
    Ok(reply)
}

fn put_back(generation: u64, conn: TlsConn) {
    let mut r = guard();
    if r.generation == generation && r.idle.len() < 4 {
        r.idle.push((generation, conn));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_and_parses_messages() {
        let q = build_query(0x1234, "example.com", 1);
        assert_eq!(&q[12..], b"\x07example\x03com\x00\x00\x01\x00\x01");
        // Reply: question + CNAME (compressed) + A record.
        let mut r = q.clone();
        r[2] = 0x81;
        r[3] = 0x80;
        r[7] = 2; // ANCOUNT
        r.extend_from_slice(&[0xC0, 12, 0, 5, 0, 1, 0, 0, 0, 50, 0, 2, 0xC0, 12]);
        r.extend_from_slice(&[0xC0, 12, 0, 1, 0, 1, 0, 0, 1, 0, 0, 4, 93, 184, 215, 14]);
        let (ips, ttl) = parse_reply(&r, 0x1234).unwrap();
        assert_eq!(ips, vec!["93.184.215.14".parse::<IpAddr>().unwrap()]);
        assert_eq!(ttl, 256);
        let mut nx = q.clone();
        nx[3] = 0x83;
        assert!(matches!(parse_reply(&nx, 0x1234), Err(ReplyError::NxDomain)));
        assert!(parse_reply(&r, 0x9999).is_err());
    }

    #[test]
    fn server_choices_map_to_upstreams() {
        let (up, note) = upstream_for("Cloudflare DNS", "DNS-over-HTTPS", "", &[]).unwrap();
        assert!(note.is_none());
        assert!(matches!(up, Upstream::Doh { ref host, .. } if host == "cloudflare-dns.com"));
        let (up, _) = upstream_for("Quad9", "Regular", "", &[]).unwrap();
        assert_eq!(up, Upstream::Udp(addrs(&["9.9.9.9", "149.112.112.112"], 53)));
        let (_, note) = upstream_for("Google DNS", "DNS-over-QUIC", "", &[]).unwrap();
        assert!(note.is_some());
        assert_eq!(upstream_for("System DNS", "Regular", "", &[]).unwrap().0, Upstream::System);
        let (up, _) = upstream_for("Mine", "Regular", "https://1.1.1.1/dns-query", &[]).unwrap();
        assert!(matches!(up, Upstream::Doh { ref path, ref addrs, .. } if path == "/dns-query" && addrs[0].port() == 443));
        let (up, _) = upstream_for("Mine", "Regular", "192.168.1.1:5353", &[]).unwrap();
        assert_eq!(up, Upstream::Udp(vec!["192.168.1.1:5353".parse().unwrap()]));
        assert!(upstream_for("Mine", "Regular", "sdns://abc", &[]).is_err());
        assert!(upstream_for("Mine", "Regular", "", &[]).is_err());
    }

    /// Live check against public resolvers (network needed).
    #[test]
    #[ignore]
    fn live_lookups() {
        for (name, proto) in [("Cloudflare DNS", "DNS-over-HTTPS"), ("Google DNS", "DNS-over-TLS"), ("Quad9", "Regular")] {
            let (up, _) = upstream_for(name, proto, "", &[]).unwrap();
            let t = Instant::now();
            let (ips, ttl) = lookup_with(&up, "pornhub.com", 7).unwrap();
            println!("{name}/{proto}: {ips:?} ttl={ttl} in {:?}", t.elapsed());
            assert!(!ips.is_empty());
        }
    }

    /// Parental control's family server blocks adult sites (network needed):
    /// cargo test --release --lib family_dns_blocks_adult -- --ignored --nocapture
    #[test]
    #[ignore]
    fn family_dns_blocks_adult() {
        configure("Cloudflare for Families – Malware and Adult Content", "DNS-over-HTTPS", "", &[]).unwrap();
        for host in ["pornhub.org", "xvideos.org", "xnxx.com"] {
            let r = resolve(host, 443);
            println!("{host}: {r:?}");
            assert!(r.is_err(), "{host} must be blocked");
        }
        for host in ["wikipedia.org", "example.com"] {
            assert!(resolve(host, 443).is_ok(), "{host} must resolve");
        }
        configure("System DNS", "Regular", "", &[]).unwrap();
    }
}
