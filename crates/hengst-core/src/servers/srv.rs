//! SRV records `_minecraft._tcp.<host>`, as the game looks them up for a host without a port.
//!
//! The resolver call (`query`) is a thin FFI layer without tests (tests never use real DNS); what
//! counts from its answer (`answers`) and which record wins (`pick`) is decided here in plain code.

use super::valid_hostname;

/// Records looked at; the rest of an answer is ignored.
pub(crate) const MAX_RECORDS: usize = 16;
/// The answer section of a DNS message (`DNSREC_ANSWER`).
pub(crate) const SECTION_ANSWER: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SrvRecord {
    pub priority: u16,
    pub weight: u16,
    pub port: u16,
    pub target: String,
}

/// An SRV record as the resolver returned it: the owner name and the message section with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Answer {
    pub name: String,
    pub section: u32,
    pub record: SrvRecord,
}

/// Where a ping goes after the SRV lookup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    /// No usable record: the host itself on the default port, as the game does.
    None,
    /// The only record has the target ".": the domain says outright that it offers no server.
    NoService,
    Host(String, u16),
}

/// The SRV name looked up for `host`.
pub(crate) fn srv_name(host: &str) -> String {
    format!("_minecraft._tcp.{host}")
}

/// The records that answer the question for `host`: from the answer section and with the
/// queried name (ASCII without regard to case, a trailing dot ignored), at most `MAX_RECORDS`.
pub(crate) fn answers(host: &str, list: Vec<Answer>) -> Vec<SrvRecord> {
    let bare = |n: &str| n.strip_suffix('.').unwrap_or(n).to_string();
    let wanted = bare(&srv_name(host));
    list.into_iter()
        .filter(|a| a.section == SECTION_ANSWER && bare(&a.name).eq_ignore_ascii_case(&wanted))
        .map(|a| a.record)
        .take(MAX_RECORDS)
        .collect()
}

/// The target to connect to: among the first `MAX_RECORDS` records with a valid host name and a
/// port other than 0, the lowest priority, then the highest weight (no random choice, so a ping
/// always reaches the same server).
///
/// A single record with the target "." is `NoService` (RFC 2782: "the service is decidedly not
/// available at this domain"); the ping is then refused instead of falling back to the host on
/// the default port. Assumption, not checked against the game's code here: the game takes the
/// first SRV record as it is and resolves its target, so with "." it cannot connect either and
/// a fall back would show a server as reachable that the game would not join.
pub(crate) fn pick(records: &[SrvRecord]) -> Target {
    if let [only] = records {
        if only.target == "." {
            return Target::NoService;
        }
    }
    records
        .iter()
        .take(MAX_RECORDS)
        .filter(|r| r.port != 0)
        .filter_map(|r| {
            let host = r.target.strip_suffix('.').unwrap_or(&r.target);
            valid_hostname(host).then(|| (r, host.to_ascii_lowercase()))
        })
        .min_by_key(|(r, _)| (r.priority, std::cmp::Reverse(r.weight)))
        .map_or(Target::None, |(r, host)| Target::Host(host, r.port))
}

/// The SRV records of `_minecraft._tcp.<host>` through the Windows resolver (blocking), with
/// their names and sections. Any failure is "no records". At most `MAX_RECORDS * 4` list nodes
/// are walked, names are read up to 255 characters.
#[cfg(windows)]
pub(crate) fn query(host: &str) -> Vec<Answer> {
    use windows_sys::Win32::NetworkManagement::Dns::{
        DnsFree, DnsFreeRecordList, DnsQuery_W, DNSREC_SECTION, DNS_QUERY_STANDARD, DNS_RECORDW,
        DNS_TYPE_SRV,
    };

    /// The record list of one query, freed exactly once when it goes out of scope, whatever the
    /// status of the query was.
    struct List(*mut DNS_RECORDW);
    impl Drop for List {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: the pointer came from `DnsQuery_W` and is freed only here.
                unsafe { DnsFree(self.0 as *const _, DnsFreeRecordList) };
            }
        }
    }

    let name: Vec<u16> = srv_name(host)
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut list = List(std::ptr::null_mut());
    // SAFETY: `name` is a NUL-terminated wide string that outlives the call; the result pointer
    // is written by the API and freed by `List`.
    let status = unsafe {
        DnsQuery_W(
            name.as_ptr(),
            DNS_TYPE_SRV,
            DNS_QUERY_STANDARD,
            std::ptr::null_mut(),
            (&mut list.0 as *mut *mut DNS_RECORDW).cast(),
            std::ptr::null_mut(),
        )
    };
    let mut out = Vec::new();
    if status != 0 {
        return out;
    }
    let mut node = list.0;
    let mut walked = 0;
    while !node.is_null() && walked < MAX_RECORDS * 4 && out.len() < MAX_RECORDS * 4 {
        walked += 1;
        // SAFETY: `node` is a record of the list the API returned, valid until `List` drops.
        let rec = unsafe { &*node };
        if rec.wType == DNS_TYPE_SRV {
            // SAFETY: the flags union is a plain u32 in either reading.
            let section = unsafe { rec.Flags.DW } & DNSREC_SECTION;
            // SAFETY: an SRV record carries `DNS_SRV_DATAW` in its data union.
            let srv = unsafe { rec.Data.SRV };
            if let (Some(name), Some(target)) = (wide(rec.pName, 255), wide(srv.pNameTarget, 255)) {
                out.push(Answer {
                    name,
                    section,
                    record: SrvRecord {
                        priority: srv.wPriority,
                        weight: srv.wWeight,
                        port: srv.wPort,
                        target,
                    },
                });
            }
        }
        node = rec.pNext;
    }
    out
}

/// A NUL-terminated wide string of at most `max` units; longer or not UTF-16 is `None`.
#[cfg(windows)]
fn wide(p: *const u16, max: usize) -> Option<String> {
    if p.is_null() {
        return None;
    }
    let mut units = Vec::new();
    for i in 0..=max {
        // SAFETY: reads unit by unit up to the terminating NUL, at most `max + 1` units, inside
        // the string the resolver returned.
        let u = unsafe { *p.add(i) };
        if u == 0 {
            return String::from_utf16(&units).ok();
        }
        units.push(u);
    }
    None
}

#[cfg(not(windows))]
pub(crate) fn query(_host: &str) -> Vec<Answer> {
    Vec::new()
}
