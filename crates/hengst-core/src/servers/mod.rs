//! Server list: each instance's `servers.dat` (the game reads it), the launcher's favorites in
//! `<data folder>/servers.json`, the status ping and the arguments that join a server at start.
//!
//! Names and addresses in a `servers.dat` may come from anywhere (the game, another launcher, a
//! modpack): they are shown as plain text only and never used as a path or a command. An address
//! only becomes a connection after `Address` accepted it, and only on request (`ping`).

mod nbt;
mod ping;
mod srv;
#[cfg(test)]
mod tests;

pub use ping::{ping, PingResult, MAX_ANSWER_BYTES, MAX_FAVICON_BYTES};

use crate::content::install::refuse_running;
use crate::instances::{instance_dir, lock_existing, open_plain, validate_name};
use crate::paths::{write_atomic_sync, Paths, Replace};
use crate::{Error, Result};
use nbt::Tag;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::net::{IpAddr, Ipv6Addr};
use std::path::Path;

pub const SERVERS_DAT: &str = "servers.dat";
pub const FAVORITES_FILE: &str = "servers.json";
pub const DEFAULT_PORT: u16 = 25565;
/// Most servers in one list (also the NBT list limit).
pub const MAX_SERVERS: usize = nbt::MAX_ENTRIES;
const FAVORITES_FORMAT: u32 = 1;
const NAME_CHARS: usize = 64;
const ADDRESS_CHARS: usize = 255;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Host {
    /// Lower case ASCII, without a trailing dot.
    Name(String),
    Ip(IpAddr),
}

/// A server address: a host name or an IP address, with an optional port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    pub host: Host,
    pub port: Option<u16>,
}

/// Letters, digits and inner hyphens per label, labels of 1 to 63 characters, at most 253 in all.
/// Names outside ASCII (punycode aside) are not accepted.
pub(crate) fn valid_hostname(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

fn port(text: &str) -> Result<u16> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::ServerAddressInvalid);
    }
    match text.parse::<u16>() {
        Ok(p) if p != 0 => Ok(p),
        _ => Err(Error::ServerAddressInvalid),
    }
}

impl std::str::FromStr for Address {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        let bad = || Error::ServerAddressInvalid;
        let s = s.trim();
        if s.is_empty() || s.len() > ADDRESS_CHARS || !s.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(bad());
        }
        if let Some(rest) = s.strip_prefix('[') {
            let (ip, after) = rest.split_once(']').ok_or_else(bad)?;
            let ip: Ipv6Addr = ip.parse().map_err(|_| bad())?;
            let port = match after {
                "" => None,
                p => Some(port(p.strip_prefix(':').ok_or_else(bad)?)?),
            };
            return Ok(Address {
                host: Host::Ip(IpAddr::V6(ip)),
                port,
            });
        }
        if s.matches(':').count() > 1 {
            let ip: Ipv6Addr = s.parse().map_err(|_| bad())?;
            return Ok(Address {
                host: Host::Ip(IpAddr::V6(ip)),
                port: None,
            });
        }
        let (host, port) = match s.split_once(':') {
            Some((h, p)) => (h, Some(port(p)?)),
            None => (s, None),
        };
        if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
            return Ok(Address {
                host: Host::Ip(IpAddr::V4(ip)),
                port,
            });
        }
        let name = host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase();
        if !valid_hostname(&name) {
            return Err(bad());
        }
        Ok(Address {
            host: Host::Name(name),
            port,
        })
    }
}

impl std::fmt::Display for Address {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.host {
            Host::Name(n) => f.write_str(n)?,
            Host::Ip(IpAddr::V4(ip)) => write!(f, "{ip}")?,
            Host::Ip(IpAddr::V6(ip)) => write!(f, "[{ip}]")?,
        }
        match self.port {
            Some(p) => write!(f, ":{p}"),
            None => Ok(()),
        }
    }
}

impl Address {
    /// The host without brackets.
    fn host_text(&self) -> String {
        match &self.host {
            Host::Name(n) => n.clone(),
            Host::Ip(ip) => ip.to_string(),
        }
    }

    /// The same server: equal host and port, a missing port being the default port.
    fn same(&self, other: &Address) -> bool {
        self.host == other.host
            && self.port.unwrap_or(DEFAULT_PORT) == other.port.unwrap_or(DEFAULT_PORT)
    }
}

/// One entry of a list, as plain text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    pub name: String,
    /// As written in the list (cleaned for display); `Address` decides whether it can be used.
    pub address: String,
    /// The game hides entries it added itself for a quick-join (1.20 and newer).
    pub hidden: bool,
}

/// Without control, bidi and invisible characters, trimmed, at most `max` characters.
fn clean(text: &str, max: usize) -> String {
    crate::text::plain(text, max)
}

/// A name for a new entry: `validate_name`, and no direction or invisible characters either.
fn new_name(name: &str) -> Result<String> {
    let name = validate_name(name)?;
    if name.chars().any(crate::text::hidden) {
        return Err(Error::InvalidInstanceName(
            "the name contains direction or invisible characters".into(),
        ));
    }
    Ok(name)
}

fn matches(entry: &str, address: &Address) -> bool {
    match entry.parse::<Address>() {
        Ok(a) => a.same(address),
        Err(_) => entry.eq_ignore_ascii_case(&address.to_string()),
    }
}

fn list_invalid(reason: &str) -> Error {
    Error::ServerListInvalid(reason.to_string())
}

/// At most `limit` bytes of a plain file (no link); `None` when it is not there.
fn read_small(path: &Path, limit: usize) -> Result<Option<Vec<u8>>> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
        Ok(_) => {}
    }
    let mut bytes = Vec::new();
    open_plain(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(list_invalid("the file is too large"));
    }
    Ok(Some(bytes))
}

/// A `servers.dat`: the root's name and the root compound, all of it kept.
struct Dat {
    name: Vec<u8>,
    root: Vec<(Vec<u8>, Tag)>,
}

const SERVERS_KEY: &[u8] = b"servers";

impl Dat {
    fn read(dir: &Path) -> Result<Dat> {
        let Some(bytes) = read_small(&dir.join(SERVERS_DAT), nbt::MAX_BYTES)? else {
            return Ok(Dat {
                name: Vec::new(),
                root: Vec::new(),
            });
        };
        let (name, root) = nbt::read(&bytes).map_err(list_invalid)?;
        let Tag::Compound(root) = root else {
            return Err(list_invalid("the root is no compound"));
        };
        let dat = Dat { name, root };
        dat.entries()?;
        Ok(dat)
    }

    fn entries(&self) -> Result<&[Tag]> {
        match self.root.iter().find(|(k, _)| k == SERVERS_KEY) {
            None => Ok(&[]),
            Some((_, Tag::List(10, items))) => Ok(items),
            Some((_, Tag::List(0, items))) if items.is_empty() => Ok(&[]),
            Some(_) => Err(list_invalid("servers is no list of entries")),
        }
    }

    fn entries_mut(&mut self) -> &mut Vec<Tag> {
        let at = match self.root.iter().position(|(k, _)| k == SERVERS_KEY) {
            Some(i) => i,
            None => {
                self.root
                    .push((SERVERS_KEY.to_vec(), Tag::List(10, Vec::new())));
                self.root.len() - 1
            }
        };
        let slot = &mut self.root[at].1;
        if !matches!(slot, Tag::List(10, _)) {
            // Only an empty list of another type gets here (`entries` checked the rest).
            *slot = Tag::List(10, Vec::new());
        }
        match slot {
            Tag::List(_, items) => items,
            _ => unreachable!("set above"),
        }
    }

    fn servers(&self) -> Result<Vec<Server>> {
        Ok(self.entries()?.iter().map(entry_server).collect())
    }

    fn write(&self, dir: &Path) -> Result<()> {
        let bytes = nbt::write(&self.name, &Tag::Compound(self.root.clone()));
        write_atomic_sync(&dir.join(SERVERS_DAT), &bytes, Replace::Always)?;
        Ok(())
    }
}

fn field(entry: &Tag, key: &str) -> Option<String> {
    let Tag::Compound(fields) = entry else {
        return None;
    };
    let key = nbt::mutf8_encode(key);
    fields.iter().find_map(|(k, v)| match v {
        Tag::String(s) if *k == key => Some(nbt::mutf8_decode(s)),
        _ => None,
    })
}

fn entry_server(entry: &Tag) -> Server {
    let hidden = match entry {
        Tag::Compound(fields) => fields
            .iter()
            .any(|(k, v)| k == b"hidden" && matches!(v, Tag::Byte(b) if *b != 0)),
        _ => false,
    };
    Server {
        name: clean(&field(entry, "name").unwrap_or_default(), NAME_CHARS),
        address: clean(&field(entry, "ip").unwrap_or_default(), ADDRESS_CHARS),
        hidden,
    }
}

/// The servers of an instance's `servers.dat`, in the game's order. No file is an empty list.
pub fn list(paths: &Paths, instance: &str) -> Result<Vec<Server>> {
    Dat::read(&instance_dir(paths, instance)?)?.servers()
}

/// Changes an instance's `servers.dat` under the instance lock; refused while its game runs (the
/// game writes the file itself).
fn change<T>(
    paths: &Paths,
    instance: &str,
    f: impl FnOnce(&mut Dat) -> Result<(T, bool)>,
) -> Result<T> {
    let _lock = lock_existing(paths, instance)?;
    refuse_running(paths, instance)?;
    let dir = instance_dir(paths, instance)?;
    let mut dat = Dat::read(&dir)?;
    let (out, changed) = f(&mut dat)?;
    if changed {
        dat.write(&dir)?;
    }
    Ok(out)
}

fn add_to(dat: &mut Dat, name: &str, address: &Address) -> Result<(Server, bool)> {
    if let Some(s) = dat
        .servers()?
        .into_iter()
        .find(|s| matches(&s.address, address))
    {
        return Ok((s, false));
    }
    if dat.entries()?.len() >= MAX_SERVERS {
        return Err(list_invalid("the list is full"));
    }
    let shown = address.to_string();
    dat.entries_mut().push(Tag::Compound(vec![
        (b"name".to_vec(), Tag::String(nbt::mutf8_encode(name))),
        (b"ip".to_vec(), Tag::String(nbt::mutf8_encode(&shown))),
    ]));
    Ok((
        Server {
            name: name.to_string(),
            address: shown,
            hidden: false,
        },
        true,
    ))
}

/// Adds a server to an instance's `servers.dat`. An address that is already there is left as it
/// is and returned. Every other entry and field stays as it was.
pub fn add(paths: &Paths, instance: &str, name: &str, address: &Address) -> Result<Server> {
    let name = new_name(name)?;
    change(paths, instance, |dat| add_to(dat, &name, address))
}

/// Removes the first entry with this address from an instance's `servers.dat`.
pub fn remove(paths: &Paths, instance: &str, address: &Address) -> Result<Server> {
    change(paths, instance, |dat| {
        let at = dat
            .servers()?
            .iter()
            .position(|s| matches(&s.address, address))
            .ok_or_else(|| Error::ServerNotFound {
                address: address.to_string(),
            })?;
        let removed = entry_server(&dat.entries_mut().remove(at));
        Ok((removed, true))
    })
}

#[derive(Serialize, Deserialize)]
struct Favorites {
    format: u32,
    servers: Vec<Favorite>,
}

#[derive(Serialize, Deserialize)]
struct Favorite {
    name: String,
    address: String,
}

fn read_favorites(paths: &Paths) -> Result<Vec<Favorite>> {
    let Some(bytes) = read_small(&paths.root().join(FAVORITES_FILE), nbt::MAX_BYTES)? else {
        return Ok(Vec::new());
    };
    // serde's messages quote the content: a fixed text instead.
    let file: Favorites = serde_json::from_slice(&bytes)
        .map_err(|_| list_invalid("the favorites file is damaged"))?;
    if file.format != FAVORITES_FORMAT {
        return Err(list_invalid("the favorites file has an unknown format"));
    }
    if file.servers.len() > MAX_SERVERS {
        return Err(list_invalid("the list is full"));
    }
    for f in &file.servers {
        if validate_name(&f.name).ok().as_deref() != Some(f.name.as_str())
            || f.address.parse::<Address>().is_err()
        {
            return Err(list_invalid("the favorites file is damaged"));
        }
    }
    Ok(file.servers)
}

fn write_favorites(paths: &Paths, servers: Vec<Favorite>) -> Result<()> {
    std::fs::create_dir_all(paths.root())?;
    let bytes = serde_json::to_vec_pretty(&Favorites {
        format: FAVORITES_FORMAT,
        servers,
    })?;
    write_atomic_sync(&paths.root().join(FAVORITES_FILE), &bytes, Replace::Always)?;
    Ok(())
}

fn favorite_server(f: &Favorite) -> Server {
    Server {
        // Files from older builds or edited by hand may hold invisible characters.
        name: clean(&f.name, NAME_CHARS),
        address: f.address.clone(),
        hidden: false,
    }
}

/// The launcher's favorites, in the order they were added.
pub fn favorites(paths: &Paths) -> Result<Vec<Server>> {
    Ok(read_favorites(paths)?.iter().map(favorite_server).collect())
}

/// Adds a favorite; an address that is already a favorite is left as it is and returned.
pub fn add_favorite(paths: &Paths, name: &str, address: &Address) -> Result<Server> {
    let name = new_name(name)?;
    let mut all = read_favorites(paths)?;
    if let Some(f) = all.iter().find(|f| matches(&f.address, address)) {
        return Ok(favorite_server(f));
    }
    if all.len() >= MAX_SERVERS {
        return Err(list_invalid("the list is full"));
    }
    let added = Favorite {
        name,
        address: address.to_string(),
    };
    let server = favorite_server(&added);
    all.push(added);
    write_favorites(paths, all)?;
    Ok(server)
}

pub fn remove_favorite(paths: &Paths, address: &Address) -> Result<Server> {
    let mut all = read_favorites(paths)?;
    let at = all
        .iter()
        .position(|f| matches(&f.address, address))
        .ok_or_else(|| Error::ServerNotFound {
            address: address.to_string(),
        })?;
    let removed = all.remove(at);
    write_favorites(paths, all)?;
    Ok(favorite_server(&removed))
}

/// Whether a game version takes `--quickPlayMultiplayer` (1.20 and snapshot 23w14a on) or the
/// older `--server` and `--port`; `None` for versions that take neither or cannot be placed.
fn quick_play(game: &str) -> Option<bool> {
    let base = game.split(['-', ' ']).next()?;
    if let Some((year, rest)) = base.split_once('w') {
        // Snapshots: YYwWWx.
        let year: u32 = year.parse().ok()?;
        let week: u32 = rest.get(..2)?.parse().ok()?;
        let letter = rest.get(2..)?;
        if letter.len() != 1 || !letter.bytes().all(|b| b.is_ascii_lowercase()) {
            return None;
        }
        return Some((year, week) >= (23, 14));
    }
    let mut parts = base.split('.');
    let major: u32 = parts.next()?.parse().ok()?;
    let minor: u32 = parts.next()?.parse().ok()?;
    match major {
        1 => Some(minor >= 20),
        0 => None,
        // Year-based versions (26.1 and on).
        _ => Some(true),
    }
}

/// The game arguments that join `address` right after the start: separate arguments, never one
/// string for a shell.
pub fn join_args(game: &str, address: &Address) -> Result<Vec<String>> {
    match quick_play(game) {
        Some(true) => Ok(vec!["--quickPlayMultiplayer".into(), address.to_string()]),
        Some(false) => Ok(vec![
            "--server".into(),
            address.host_text(),
            "--port".into(),
            address.port.unwrap_or(DEFAULT_PORT).to_string(),
        ]),
        None => Err(Error::JoinUnsupported {
            game: game.to_string(),
        }),
    }
}

/// Before a quick-join: when `address` is a launcher favorite and not yet in the instance's
/// `servers.dat`, it is added there under the favorite's name. True when it was added.
pub fn remember_join(paths: &Paths, instance: &str, address: &Address) -> Result<bool> {
    let Some(fav) = read_favorites(paths)?
        .into_iter()
        .find(|f| matches(&f.address, address))
    else {
        return Ok(false);
    };
    change(paths, instance, |dat| {
        let (_, added) = add_to(dat, &clean(&fav.name, NAME_CHARS), address)?;
        Ok((added, added))
    })
}
