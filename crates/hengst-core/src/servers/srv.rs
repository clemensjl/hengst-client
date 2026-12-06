//! SRV records `_minecraft._tcp.<host>`, as the game looks them up for a host without a port.

use super::valid_hostname;

/// Records looked at; the rest of an answer is ignored.
pub(crate) const MAX_RECORDS: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SrvRecord {
    pub priority: u16,
    pub weight: u16,
    pub port: u16,
    pub target: String,
}

/// The target to connect to: among the first `MAX_RECORDS` records with a valid host name and a
/// port other than 0, the lowest priority, then the highest weight (no random choice, so a ping
/// always reaches the same server). A target "." means "no service here".
pub(crate) fn pick(records: &[SrvRecord]) -> Option<(String, u16)> {
    records
        .iter()
        .take(MAX_RECORDS)
        .filter(|r| r.port != 0)
        .filter_map(|r| {
            let host = r.target.strip_suffix('.').unwrap_or(&r.target);
            valid_hostname(host).then(|| (r, host.to_ascii_lowercase()))
        })
        .min_by_key(|(r, _)| (r.priority, std::cmp::Reverse(r.weight)))
        .map(|(r, host)| (host, r.port))
}

/// The SRV records of `_minecraft._tcp.<host>` through the Windows resolver (blocking). Any
/// failure is "no records". At most `MAX_RECORDS * 4` list nodes are walked, target names are read
/// up to 255 characters.
#[cfg(windows)]
pub(crate) fn query(host: &str) -> Vec<SrvRecord> {
    use windows_sys::Win32::NetworkManagement::Dns::{
        DnsFree, DnsFreeRecordList, DnsQuery_W, DNS_QUERY_STANDARD, DNS_RECORDW, DNS_TYPE_SRV,
    };
    let name: Vec<u16> = format!("_minecraft._tcp.{host}")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut list: *mut DNS_RECORDW = std::ptr::null_mut();
    // SAFETY: `name` is a NUL-terminated wide string that outlives the call; the result pointer
    // is written by the API and freed below with `DnsFree`.
    let status = unsafe {
        DnsQuery_W(
            name.as_ptr(),
            DNS_TYPE_SRV,
            DNS_QUERY_STANDARD,
            std::ptr::null_mut(),
            (&mut list as *mut *mut DNS_RECORDW).cast(),
            std::ptr::null_mut(),
        )
    };
    let mut out = Vec::new();
    if status != 0 || list.is_null() {
        return out;
    }
    let mut node = list;
    let mut walked = 0;
    while !node.is_null() && walked < MAX_RECORDS * 4 && out.len() < MAX_RECORDS {
        walked += 1;
        // SAFETY: `node` is a record of the list the API returned, valid until `DnsFree`.
        let rec = unsafe { &*node };
        if rec.wType == DNS_TYPE_SRV {
            // SAFETY: an SRV record carries `DNS_SRV_DATAW` in its data union.
            let srv = unsafe { rec.Data.SRV };
            if let Some(target) = wide(srv.pNameTarget, 255) {
                out.push(SrvRecord {
                    priority: srv.wPriority,
                    weight: srv.wWeight,
                    port: srv.wPort,
                    target,
                });
            }
        }
        node = rec.pNext;
    }
    // SAFETY: `list` came from `DnsQuery_W` and is freed once.
    unsafe { DnsFree(list as *const _, DnsFreeRecordList) };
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
pub(crate) fn query(_host: &str) -> Vec<SrvRecord> {
    Vec::new()
}
