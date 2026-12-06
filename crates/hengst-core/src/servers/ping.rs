//! Server List Ping (1.7 and newer) with a fall back to the old ping (1.6 and older).
//!
//! Everything a server sends is untrusted: the answer is read with a time limit and at most
//! `MAX_ANSWER_BYTES`, every text is reduced to plain characters (formatting codes, control and
//! bidi characters removed, length cut) and the favicon is kept only as a checked PNG. Nothing
//! from an answer is used as a path, a command or a format string.

use super::srv::Target;
use super::{Address, Host, DEFAULT_PORT};
use crate::{Error, Result};
use std::net::SocketAddr;
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// Largest answer read (modern packet or legacy string).
pub const MAX_ANSWER_BYTES: usize = 256 * 1024;
/// Largest favicon kept (decoded PNG bytes).
pub const MAX_FAVICON_BYTES: usize = 64 * 1024;
/// Addresses of one host name tried, in the resolver's order.
const MAX_ADDRESSES: usize = 4;
const MOTD_LINES: usize = 2;
const MOTD_CHARS: usize = 128;
const VERSION_CHARS: usize = 64;
const PLAYER_NAMES: usize = 12;
const PLAYER_CHARS: usize = 32;
/// Text collected from a chat component before it is cut.
pub(super) const COMPONENT_CHARS: usize = 4096;
pub(super) const COMPONENT_DEPTH: usize = 16;
/// The protocol number sent in the handshake: "unknown", the server answers with its own.
const PROTOCOL: i32 = -1;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    /// For resolving the name and connecting, together.
    pub connect: Duration,
    /// For the whole answer after the connection stands.
    pub answer: Duration,
}

pub(crate) const LIMITS: Limits = Limits {
    connect: Duration::from_secs(5),
    answer: Duration::from_secs(5),
};

/// What a server said about itself, as plain text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PingResult {
    pub version: Option<String>,
    pub protocol: Option<i32>,
    pub online: Option<u32>,
    pub max: Option<u32>,
    /// Sample of player names (at most 12).
    pub players: Vec<String>,
    /// At most two lines.
    pub motd: Vec<String>,
    /// PNG bytes, only when the server sent a valid PNG of at most 64 KiB.
    pub favicon: Option<Vec<u8>>,
    pub latency_ms: u32,
    /// Answered the old ping of 1.6 and older.
    pub legacy: bool,
}

/// Pings `address` once. Only on request: nothing in the launcher pings by itself.
pub async fn ping(address: &Address) -> Result<PingResult> {
    ping_with(address, LIMITS).await
}

pub(crate) async fn ping_with(address: &Address, limits: Limits) -> Result<PingResult> {
    let (host, targets) = targets(address, limits).await?;
    let port = targets[0].port();
    let mut stream = connect(&targets, limits.connect).await?;
    match modern(&mut stream, &host, port, limits.answer).await {
        Err(e @ (Error::ServerAnswerInvalid(_) | Error::ServerAnswerTooLarge)) => {
            drop(stream);
            let old = async {
                let mut s = connect(&targets, limits.connect).await?;
                legacy(&mut s, limits.answer).await
            };
            old.await.map_err(|_| e)
        }
        other => other,
    }
}

/// The host name for the handshake and the socket addresses to try. A host without a port gets
/// its SRV record looked up first, like the game does.
async fn targets(address: &Address, limits: Limits) -> Result<(String, Vec<SocketAddr>)> {
    let name = match &address.host {
        Host::Ip(ip) => {
            let port = address.port.unwrap_or(DEFAULT_PORT);
            return Ok((ip.to_string(), vec![SocketAddr::new(*ip, port)]));
        }
        Host::Name(name) => name.clone(),
    };
    let deadline = tokio::time::Instant::now() + limits.connect;
    let (target, port) = match address.port {
        Some(port) => (name.clone(), port),
        None => {
            let lookup = name.clone();
            let records = tokio::time::timeout_at(
                deadline,
                tokio::task::spawn_blocking(move || super::srv::query(&lookup)),
            )
            .await
            .map_err(|_| Error::ServerTimeout)?
            .unwrap_or_default();
            match super::srv::pick(&super::srv::answers(&name, records)) {
                Target::Host(host, port) => (host, port),
                Target::None => (name.clone(), DEFAULT_PORT),
                // The domain says it offers no server (RFC 2782): no fall back to the default
                // port, which the game does not try either (see `Target::NoService`).
                Target::NoService => return Err(Error::ServerUnreachable),
            }
        }
    };
    let found = tokio::time::timeout_at(deadline, tokio::net::lookup_host((target.as_str(), port)))
        .await
        .map_err(|_| Error::ServerTimeout)?
        .map_err(|_| Error::ServerUnreachable)?;
    let addrs: Vec<SocketAddr> = found.take(MAX_ADDRESSES).collect();
    if addrs.is_empty() {
        return Err(Error::ServerUnreachable);
    }
    Ok((name, addrs))
}

async fn connect(targets: &[SocketAddr], limit: Duration) -> Result<TcpStream> {
    let deadline = tokio::time::Instant::now() + limit;
    for addr in targets {
        match tokio::time::timeout_at(deadline, TcpStream::connect(addr)).await {
            Ok(Ok(s)) => return Ok(s),
            Ok(Err(_)) => continue,
            Err(_) => return Err(Error::ServerTimeout),
        }
    }
    Err(Error::ServerUnreachable)
}

fn invalid(reason: &str) -> Error {
    Error::ServerAnswerInvalid(reason.to_string())
}

fn ended(_: std::io::Error) -> Error {
    invalid("the connection ended early")
}

fn varint(out: &mut Vec<u8>, v: i32) {
    let mut v = v as u32;
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

/// A VarInt of at most 5 bytes, from a stream.
async fn read_varint<R: AsyncRead + Unpin>(r: &mut R) -> Result<i32> {
    let mut value: u32 = 0;
    for i in 0..5 {
        let b = r.read_u8().await.map_err(ended)?;
        if i == 4 && b & 0xf0 != 0 {
            return Err(invalid("bad length"));
        }
        value |= ((b & 0x7f) as u32) << (7 * i);
        if b & 0x80 == 0 {
            return Ok(value as i32);
        }
    }
    Err(invalid("bad length"))
}

/// A VarInt of at most 5 bytes, from a buffer.
fn take_varint(b: &mut &[u8]) -> Result<i32> {
    let mut value: u32 = 0;
    for i in 0..5 {
        let (&byte, rest) = b.split_first().ok_or_else(|| invalid("bad packet"))?;
        *b = rest;
        if i == 4 && byte & 0xf0 != 0 {
            return Err(invalid("bad packet"));
        }
        value |= ((byte & 0x7f) as u32) << (7 * i);
        if byte & 0x80 == 0 {
            return Ok(value as i32);
        }
    }
    Err(invalid("bad packet"))
}

fn packet(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 5);
    varint(&mut out, body.len() as i32);
    out.extend(body);
    out
}

async fn modern(
    stream: &mut TcpStream,
    host: &str,
    port: u16,
    limit: Duration,
) -> Result<PingResult> {
    let deadline = tokio::time::Instant::now() + limit;
    let mut hello = vec![0x00];
    varint(&mut hello, PROTOCOL);
    varint(&mut hello, host.len() as i32);
    hello.extend(host.as_bytes());
    hello.extend(port.to_be_bytes());
    varint(&mut hello, 1);
    let mut out = packet(&hello);
    out.extend(packet(&[0x00]));

    let started = Instant::now();
    let json = tokio::time::timeout_at(deadline, async {
        stream.write_all(&out).await.map_err(ended)?;
        let len = read_varint(stream).await?;
        let len = usize::try_from(len).map_err(|_| invalid("bad length"))?;
        if len > MAX_ANSWER_BYTES {
            return Err(Error::ServerAnswerTooLarge);
        }
        if len == 0 {
            return Err(invalid("empty packet"));
        }
        let mut buf = vec![0u8; len];
        stream.read_exact(&mut buf).await.map_err(ended)?;
        let mut rest = buf.as_slice();
        if take_varint(&mut rest)? != 0 {
            return Err(invalid("unexpected packet"));
        }
        let n = usize::try_from(take_varint(&mut rest)?).map_err(|_| invalid("bad packet"))?;
        if n > rest.len() {
            return Err(invalid("bad packet"));
        }
        serde_json::from_slice::<serde_json::Value>(&rest[..n]).map_err(|_| invalid("no JSON"))
    })
    .await
    .map_err(|_| Error::ServerTimeout)??;
    let mut latency = started.elapsed();

    // The pong is optional: many servers close right after the status.
    let token = 0x4865_6e67_7374_u64 as i64;
    let mut ping = vec![0x01];
    ping.extend(token.to_be_bytes());
    let pong = tokio::time::timeout_at(deadline, async {
        let sent = Instant::now();
        stream.write_all(&packet(&ping)).await.ok()?;
        let len = read_varint(stream).await.ok()?;
        if len != 9 {
            return None;
        }
        let mut buf = [0u8; 9];
        stream.read_exact(&mut buf).await.ok()?;
        (buf[0] == 0x01 && buf[1..] == token.to_be_bytes()).then(|| sent.elapsed())
    })
    .await;
    if let Ok(Some(d)) = pong {
        latency = d;
    }
    Ok(from_status(&json, latency))
}

async fn legacy(stream: &mut TcpStream, limit: Duration) -> Result<PingResult> {
    let started = Instant::now();
    let text = tokio::time::timeout(limit, async {
        stream.write_all(&[0xfe, 0x01]).await.map_err(ended)?;
        if stream.read_u8().await.map_err(ended)? != 0xff {
            return Err(invalid("unexpected packet"));
        }
        let units = stream.read_u16().await.map_err(ended)? as usize;
        if units * 2 > MAX_ANSWER_BYTES {
            return Err(Error::ServerAnswerTooLarge);
        }
        let mut buf = vec![0u8; units * 2];
        stream.read_exact(&mut buf).await.map_err(ended)?;
        let units: Vec<u16> = buf
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        Ok(String::from_utf16_lossy(&units))
    })
    .await
    .map_err(|_| Error::ServerTimeout)??;
    let latency = started.elapsed();

    let number = |s: &str| s.trim().parse::<i64>().ok().map(count);
    let mut r = PingResult {
        version: None,
        protocol: None,
        online: None,
        max: None,
        players: Vec::new(),
        motd: Vec::new(),
        favicon: None,
        latency_ms: millis(latency),
        legacy: true,
    };
    if let Some(rest) = text.strip_prefix("\u{a7}1\u{0}") {
        // 1.4 to 1.6: protocol, version, MOTD, online, max.
        let parts: Vec<&str> = rest.split('\u{0}').collect();
        if parts.len() != 5 {
            return Err(invalid("bad legacy answer"));
        }
        r.protocol = parts[0].trim().parse().ok();
        r.version = some(plain(parts[1], VERSION_CHARS));
        r.motd = motd_lines(parts[2]);
        r.online = number(parts[3]);
        r.max = number(parts[4]);
    } else {
        // Beta 1.8 to 1.3: MOTD, online, max separated by the section sign.
        let parts: Vec<&str> = text.split('\u{a7}').collect();
        if parts.len() < 3 {
            return Err(invalid("bad legacy answer"));
        }
        let n = parts.len();
        r.motd = motd_lines(&parts[..n - 2].join("\u{a7}"));
        r.online = number(parts[n - 2]);
        r.max = number(parts[n - 1]);
    }
    Ok(r)
}

fn millis(d: Duration) -> u32 {
    u32::try_from(d.as_millis()).unwrap_or(u32::MAX)
}

fn count(n: i64) -> u32 {
    n.clamp(0, u32::MAX as i64) as u32
}

fn some(s: String) -> Option<String> {
    (!s.is_empty()).then_some(s)
}

/// Without formatting codes (the section sign and the character after it), without control, bidi
/// and invisible characters, trimmed, at most `max` characters.
fn plain(text: &str, max: usize) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\u{a7}' {
            chars.next();
            continue;
        }
        out.push(c);
    }
    crate::text::plain(&out, max)
}

fn motd_lines(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text
        .split('\n')
        .take(MOTD_LINES)
        .map(|l| plain(l, MOTD_CHARS))
        .collect();
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

/// The text of a chat component (a string, an object with `text` and `extra`, or a list).
/// At most `COMPONENT_CHARS` characters and `COMPONENT_DEPTH` levels; the characters collected
/// are counted along, not recounted at every node.
pub(super) fn flatten(v: &serde_json::Value, depth: usize, out: &mut String) {
    let mut left = COMPONENT_CHARS.saturating_sub(out.chars().count());
    collect(v, depth, out, &mut left);
}

fn collect(v: &serde_json::Value, depth: usize, out: &mut String, left: &mut usize) {
    if depth > COMPONENT_DEPTH || *left == 0 {
        return;
    }
    fn take(s: &str, out: &mut String, left: &mut usize) {
        for c in s.chars().take(*left) {
            out.push(c);
            *left -= 1;
        }
    }
    match v {
        serde_json::Value::String(s) => take(s, out, left),
        serde_json::Value::Array(items) => {
            for item in items {
                if *left == 0 {
                    break;
                }
                collect(item, depth + 1, out, left);
            }
        }
        serde_json::Value::Object(o) => {
            if let Some(serde_json::Value::String(s)) = o.get("text") {
                take(s, out, left);
            }
            if let Some(extra) = o.get("extra") {
                collect(extra, depth + 1, out, left);
            }
        }
        _ => {}
    }
}

fn favicon(v: &serde_json::Value) -> Option<Vec<u8>> {
    use base64::Engine;
    let s = v.as_str()?;
    // Base64 of the largest favicon plus the prefix and some line breaks.
    if s.len() > MAX_FAVICON_BYTES / 3 * 4 + 1024 {
        return None;
    }
    let data: String = s
        .strip_prefix("data:image/png;base64,")?
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    let png = base64::engine::general_purpose::STANDARD
        .decode(data)
        .ok()?;
    (png.len() <= MAX_FAVICON_BYTES && png.starts_with(b"\x89PNG\r\n\x1a\n")).then_some(png)
}

fn from_status(v: &serde_json::Value, latency: Duration) -> PingResult {
    let mut text = String::new();
    if let Some(d) = v.get("description") {
        flatten(d, 0, &mut text);
    }
    let players = &v["players"];
    PingResult {
        version: v["version"]["name"]
            .as_str()
            .and_then(|s| some(plain(s, VERSION_CHARS))),
        protocol: v["version"]["protocol"]
            .as_i64()
            .and_then(|p| i32::try_from(p).ok()),
        online: players["online"].as_i64().map(count),
        max: players["max"].as_i64().map(count),
        players: players["sample"]
            .as_array()
            .map(|a| {
                a.iter()
                    .take(PLAYER_NAMES)
                    .filter_map(|p| p["name"].as_str())
                    .filter_map(|n| some(plain(n, PLAYER_CHARS)))
                    .collect()
            })
            .unwrap_or_default(),
        motd: motd_lines(&text),
        favicon: v.get("favicon").and_then(favicon),
        latency_ms: millis(latency),
        legacy: false,
    }
}
