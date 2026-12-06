//! Crash analysis: reads the newest crash report, `logs/latest.log` and the newest JVM crash file
//! (`hs_err_pid*.log`) of an instance and turns known patterns into causes with a hint. Purely
//! local: nothing is sent anywhere.
//!
//! Security notes (the reviewer's checklist):
//! - Files are chosen from directory listings only (fixed name patterns, the `MAX_LISTED`
//!   greatest matching names of at most `MAX_SCANNED` entries per folder), never from anything a
//!   log says. Names with control or bidi characters or over `SOURCE_NAME_CHARS` characters are
//!   skipped. Folders and files that are links or reparse points are not read
//!   (`symlink_metadata` before, `open_plain` on the handle).
//! - Bounded reads: at most `REPORT_BYTES` from the start of a crash report or JVM crash file and
//!   the last `LOG_BYTES` of the log; invalid UTF-8 is replaced.
//! - Text from the files is only matched, never used as a path, a command or a URL. Mod names
//!   taken from it are reduced to a small character set, cut to `MOD_CHARS` and at most
//!   `MAX_MODS` per cause.
//! - Everything shown (`Finding::evidence`, `Cause::Unknown::description`, mod names) passes
//!   `sanitize_with`: the caller's secrets through `game::Redactor` (as written, JSON-escaped,
//!   percent-encoded), then values after `--accessToken`, the token in `token:<token>:<uuid>`
//!   session arguments, JWT-shaped strings, the launcher's data folder (`<data>`, wherever it
//!   lies), the user profile folder (`USERPROFILE`), any `X:\Users\<name>`, `/home/<name>` or
//!   `/Users/<name>`, and the account name (`USERNAME`) as a path part are replaced; control and
//!   bidi characters are removed and the text is cut to `EVIDENCE_CHARS` characters.

use crate::game::Redactor;
use crate::instances::{instance_dir, is_link, open_plain};
use crate::paths::Paths;
use crate::secret::REDACTED;
use crate::Result;
use regex::Regex;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const REPORT_BYTES: u64 = 1024 * 1024;
const LOG_BYTES: u64 = 4 * 1024 * 1024;
const MAX_LISTED: usize = 1000;
/// Folder entries read at most to find the newest names.
const MAX_SCANNED: usize = 100_000;
/// A source file name longer than this is not read or shown.
const SOURCE_NAME_CHARS: usize = 128;
const EVIDENCE_CHARS: usize = 300;
const DESCRIPTION_CHARS: usize = 120;
const MOD_CHARS: usize = 64;
const MAX_MODS: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    /// `crash-reports/crash-*.txt`
    CrashReport,
    /// `logs/latest.log`
    GameLog,
    /// `hs_err_pid*.log`
    JvmCrash,
}

/// A file the analysis read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub kind: SourceKind,
    /// The file name only (no folder, so no user path).
    pub name: String,
    /// Last change, unix seconds.
    pub modified: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cause {
    /// `needed`: the Java version the game or a mod needs; `running`: the one that ran.
    WrongJava {
        needed: Option<u32>,
        running: Option<u32>,
    },
    MissingDependency {
        mods: Vec<String>,
    },
    IncompatibleMods {
        mods: Vec<String>,
    },
    DuplicateMod {
        mods: Vec<String>,
    },
    MixinConflict {
        mods: Vec<String>,
    },
    OutOfMemory,
    GraphicsDriver,
    JvmCrash,
    /// A crash without a known pattern; the crash report's description, sanitized.
    Unknown {
        description: Option<String>,
    },
}

fn listed(mods: &[String]) -> String {
    mods.join(", ")
}

impl Cause {
    /// A fixed English hint for the command line. The app translates the cause itself.
    pub fn hint(&self) -> String {
        match self {
            Cause::WrongJava {
                needed: Some(n), ..
            } => format!(
                "The game or a mod needs Java {n} or newer, but an older Java started it. Remove a \
                 custom Java path from the instance or the settings, so the launcher picks the \
                 right Java."
            ),
            Cause::WrongJava {
                running: Some(r), ..
            } => format!(
                "A mod or the mod loader does not support Java {r}. Remove a custom Java path, so \
                 the launcher picks the Java this game version needs."
            ),
            Cause::WrongJava { .. } => "The game was started with an unsuitable Java version. \
                 Remove a custom Java path, so the launcher picks the right Java."
                .to_string(),
            Cause::MissingDependency { mods } if !mods.is_empty() => format!(
                "Required mods are missing: {}. Install them for this game version and loader.",
                listed(mods)
            ),
            Cause::MissingDependency { .. } => {
                "A required mod is missing. Install it for this game version and loader."
                    .to_string()
            }
            Cause::IncompatibleMods { mods } if !mods.is_empty() => format!(
                "These mods do not work together: {}. Remove one of them.",
                listed(mods)
            ),
            Cause::IncompatibleMods { .. } => {
                "Two installed mods do not work together. Remove one of them.".to_string()
            }
            Cause::DuplicateMod { mods } if !mods.is_empty() => format!(
                "A mod is installed twice: {}. Remove the older file.",
                listed(mods)
            ),
            Cause::DuplicateMod { .. } => {
                "A mod is installed twice. Remove the older file.".to_string()
            }
            Cause::MixinConflict { mods } if !mods.is_empty() => format!(
                "A mod failed to change the game ({}). It likely does not fit another mod or this \
                 game version; update or remove it.",
                listed(mods)
            ),
            Cause::MixinConflict { .. } => "A mod failed to change the game. It likely does not \
                 fit another mod or this game version; update or remove recently added mods."
                .to_string(),
            Cause::OutOfMemory => {
                "The game ran out of memory. Give the instance more memory or remove mods."
                    .to_string()
            }
            Cause::GraphicsDriver => "The graphics driver failed or lacks the OpenGL version the \
                 game needs. Update the graphics driver; on a laptop, start the game on the \
                 dedicated graphics card."
                .to_string(),
            Cause::JvmCrash => {
                "Java itself crashed. A graphics driver or a mod with native code is \
                 a common cause: update the drivers and check recently added mods."
                    .to_string()
            }
            Cause::Unknown { .. } => "The cause is not one the launcher knows. Look at the crash \
                 report or the log."
                .to_string(),
        }
    }

    /// Order of the findings: the likeliest root cause first.
    fn weight(&self) -> u8 {
        match self {
            Cause::WrongJava { .. } => 0,
            Cause::MissingDependency { .. } => 1,
            Cause::IncompatibleMods { .. } => 2,
            Cause::DuplicateMod { .. } => 3,
            Cause::MixinConflict { .. } => 4,
            Cause::OutOfMemory => 5,
            Cause::GraphicsDriver => 6,
            Cause::JvmCrash => 7,
            Cause::Unknown { .. } => 8,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub cause: Cause,
    /// The line that showed it, sanitized and cut.
    pub evidence: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub sources: Vec<Source>,
    /// At most one per cause, likeliest first; `Unknown` only when nothing else was found.
    pub findings: Vec<Finding>,
}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a valid pattern")
}

static CLASS_VERSION: LazyLock<Regex> = LazyLock::new(|| re(r"class file version (\d+)"));
static UP_TO: LazyLock<Regex> = LazyLock::new(|| re(r"versions up to (\d+)"));
static MAJOR: LazyLock<Regex> = LazyLock::new(|| re(r"Unsupported class file major version (\d+)"));
static MISSING: LazyLock<[Regex; 5]> = LazyLock::new(|| {
    [
        // Fabric's suggested solution.
        re(r"^\s*- Install ([A-Za-z0-9_.+-]+),"),
        // Fabric's details.
        re(r"requires .*?\bof ([A-Za-z0-9_.+-]+), which is missing"),
        re(r"of mod '[^']*' \(([A-Za-z0-9_.+-]+)\), which is missing"),
        // Forge and NeoForge 1.13 and later.
        re(r"Mod ID: '([^']+)', Requested by"),
        // Forge 1.12 and older.
        re(r"MissingModsException: .*?requires \[([A-Za-z0-9_.+-]+)@"),
    ]
});
static INCOMPATIBLE: LazyLock<Regex> =
    LazyLock::new(|| re(r"Mod '([^']+)' .*?is incompatible with .*?mod '([^']+)'"));
static DUPLICATE: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)duplicate ?mods? ?(?:found|exception)|DuplicateModsFoundException"));
static DUPLICATE_MOD: LazyLock<Regex> = LazyLock::new(|| re(r"Mod ID: '([^']+)' from mod files"));
const MIXIN_TRIGGERS: [&str; 7] = [
    "MixinApplyError",
    "MixinTransformerError",
    "MixinPrepareError",
    "InvalidInjectionException",
    "InvalidMixinException",
    "Mixin apply for mod",
    "Mixin apply failed",
];
static MIXIN_NAMES: LazyLock<[Regex; 3]> = LazyLock::new(|| {
    [
        re(r"Mixin apply for mod ([A-Za-z0-9_.+-]+) failed"),
        re(r"\b([A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)*?)\.mixins\.json"),
        re(r"\bmixins\.([A-Za-z0-9_-]+)\.json"),
    ]
});
const DRIVER_TRIGGERS: [&str; 7] = [
    "Pixel format not accelerated",
    "GLFW error 65542",
    "GLFW error 65543",
    "does not appear to support OpenGL",
    "Requested OpenGL version",
    "No OpenGL context",
    "Couldn't set pixel format",
];
static DRIVER_FRAME: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)\[(?:atio6axx|atioglxx|atig6txx|nvoglv(?:32|64)|ig\w*icd(?:32|64)|igd\w+)\.dll")
});
const JVM_TRIGGERS: [&str; 2] = [
    "A fatal error has been detected by the Java Runtime Environment",
    "EXCEPTION_ACCESS_VIOLATION",
];
static EXCEPTION: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r#"^\s*(?:Caused by: |Exception in thread "[^"]*" )?(?:[A-Za-z_$][\w$]*\.)+[A-Za-z_$][\w$]*(?:Exception|Error)\b"#,
    )
});
static DESCRIPTION: LazyLock<Regex> = LazyLock::new(|| re(r"^Description: (.+)$"));

static ACCESS_TOKEN: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)(--accessToken[\s=]+)\S+"));
static SESSION: LazyLock<Regex> = LazyLock::new(|| re(r"(token:)[^:\s]+(:)"));
static JWT: LazyLock<Regex> =
    LazyLock::new(|| re(r"eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{4,}"));
static WINDOWS_USER: LazyLock<Regex> =
    LazyLock::new(|| re(r#"(?i)([A-Z]:[\\/]+Users[\\/]+)[^\\/"'<>|\r\n]+"#));
static UNIX_USER: LazyLock<Regex> = LazyLock::new(|| re(r"(/home/|/Users/)[^/\s]+"));

/// What is hidden in what is shown.
pub(crate) struct Hide<'a> {
    pub secrets: &'a [&'a str],
    pub data_root: Option<&'a Path>,
    pub account: Option<&'a str>,
}

impl<'a> Hide<'a> {
    fn secrets(secrets: &'a [&'a str]) -> Self {
        Hide {
            secrets,
            data_root: None,
            account: None,
        }
    }
}

/// What is shown of a line from a file: secrets, the data folder and user paths replaced, control
/// and bidi characters removed, at most `EVIDENCE_CHARS` characters.
pub(crate) fn sanitize_with(text: &str, hide: &Hide) -> String {
    cut(&redact(text, hide), EVIDENCE_CHARS)
}

/// `sanitize_with` for the caller's secrets only.
#[cfg(test)]
pub(crate) fn sanitize(text: &str, secrets: &[&str]) -> String {
    sanitize_with(text, &Hide::secrets(secrets))
}

/// `root` as written, in either slash and any case, or `None` for a root without a name.
fn path_pattern(root: &Path) -> Option<Regex> {
    let text = root.to_string_lossy();
    let parts: Vec<String> = text
        .split(['\\', '/'])
        .filter(|p| !p.is_empty())
        .map(regex::escape)
        .collect();
    if parts.len() < 2 {
        return None;
    }
    Regex::new(&format!("(?i){}", parts.join(r"[\\/]+"))).ok()
}

fn redact(text: &str, hide: &Hide) -> String {
    let mut s = Redactor::new(hide.secrets).redact(text);
    // The data folder first: it may lie in the profile, and it may lie on another drive.
    if let Some(re) = hide.data_root.and_then(path_pattern) {
        s = re.replace_all(&s, "<data>").into_owned();
    }
    if let Some(profile) = std::env::var("USERPROFILE").ok().filter(|p| p.len() >= 4) {
        if let Ok(own) = Regex::new(&format!("(?i){}", regex::escape(&profile))) {
            s = own.replace_all(&s, "%USERPROFILE%").into_owned();
        }
    }
    s = ACCESS_TOKEN
        .replace_all(&s, format!("${{1}}{REDACTED}"))
        .into_owned();
    s = SESSION
        .replace_all(&s, format!("${{1}}{REDACTED}${{2}}"))
        .into_owned();
    s = JWT.replace_all(&s, REDACTED).into_owned();
    s = WINDOWS_USER.replace_all(&s, "${1}<user>").into_owned();
    s = UNIX_USER.replace_all(&s, "${1}<user>").into_owned();
    // The account name as a part of any path (a folder on another drive named after the user).
    if let Some(name) = hide.account.filter(|n| n.chars().count() >= 2) {
        if let Ok(re) = Regex::new(&format!(r"(?i)([\\/]){}([\\/]|$)", regex::escape(name))) {
            s = re.replace_all(&s, "${1}<user>${2}").into_owned();
        }
    }
    s
}

/// Control and bidi characters: never shown.
fn hidden_char(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}' | '\u{061C}'
        )
}

/// Without control and bidi characters, trimmed, at most `max` characters.
fn cut(text: &str, max: usize) -> String {
    text.chars()
        .filter(|c| !hidden_char(*c))
        .collect::<String>()
        .trim()
        .chars()
        .take(max)
        .collect()
}

/// A mod name or id from a log, reduced to letters, digits and `space _ . + - ( )`.
fn clean_mod(raw: &str) -> Option<String> {
    let kept: String = raw
        .chars()
        .filter(|c| {
            c.is_ascii_alphanumeric() || matches!(c, ' ' | '_' | '.' | '+' | '-' | '(' | ')')
        })
        .collect();
    let short: String = kept.trim().chars().take(MOD_CHARS).collect();
    (!short.is_empty()).then_some(short)
}

/// The causes of one text, each with the first line that showed it (raw, sanitized later).
#[derive(Default)]
struct Scan<'a> {
    java: Option<(Option<u32>, Option<u32>, &'a str)>,
    missing: Option<(Vec<String>, &'a str)>,
    incompatible: Option<(Vec<String>, &'a str)>,
    duplicate: Option<(Vec<String>, &'a str)>,
    mixin: Option<(Vec<String>, &'a str)>,
    oom: Option<&'a str>,
    driver: Option<&'a str>,
    jvm: Option<&'a str>,
    crash: bool,
    description: Option<&'a str>,
    exception: Option<&'a str>,
}

fn add<'a>(
    slot: &mut Option<(Vec<String>, &'a str)>,
    line: &'a str,
    names: impl IntoIterator<Item = &'a str>,
) {
    let (mods, _) = slot.get_or_insert_with(|| (Vec::new(), line));
    for name in names {
        if let Some(name) = clean_mod(name) {
            if mods.len() < MAX_MODS && !mods.contains(&name) {
                mods.push(name);
            }
        }
    }
}

fn number(re: &Regex, line: &str) -> Option<u32> {
    re.captures(line)?.get(1)?.as_str().parse().ok()
}

fn scan_line<'a>(s: &mut Scan<'a>, line: &'a str) {
    if line.contains("UnsupportedClassVersionError")
        || line.contains("compiled by a more recent version of the Java Runtime")
    {
        let needed = number(&CLASS_VERSION, line).and_then(|v| v.checked_sub(44));
        let running = number(&UP_TO, line).and_then(|v| v.checked_sub(44));
        s.java.get_or_insert((needed, running, line));
    }
    if let Some(major) = number(&MAJOR, line) {
        s.java.get_or_insert((None, major.checked_sub(44), line));
    }
    for re in MISSING.iter() {
        if re.is_match(line) {
            let names: Vec<&str> = re
                .captures_iter(line)
                .filter_map(|c| c.get(1).map(|m| m.as_str()))
                .collect();
            add(&mut s.missing, line, names);
        }
    }
    if let Some(c) = INCOMPATIBLE.captures(line) {
        let names = [c.get(1), c.get(2)]
            .into_iter()
            .flatten()
            .map(|m| m.as_str());
        add(&mut s.incompatible, line, names);
    }
    if DUPLICATE.is_match(line) {
        add(&mut s.duplicate, line, []);
    }
    if let Some(c) = DUPLICATE_MOD.captures(line) {
        add(&mut s.duplicate, line, c.get(1).map(|m| m.as_str()));
    }
    if MIXIN_TRIGGERS.iter().any(|t| line.contains(t)) {
        let names: Vec<&str> = MIXIN_NAMES
            .iter()
            .flat_map(|re| re.captures_iter(line))
            .filter_map(|c| c.get(1).map(|m| m.as_str()))
            .collect();
        add(&mut s.mixin, line, names);
    }
    if line.contains("OutOfMemoryError") {
        s.oom.get_or_insert(line);
    }
    if DRIVER_TRIGGERS.iter().any(|t| line.contains(t)) || DRIVER_FRAME.is_match(line) {
        s.driver.get_or_insert(line);
    }
    if JVM_TRIGGERS.iter().any(|t| line.contains(t)) {
        s.jvm.get_or_insert(line);
    }
    if line.starts_with("---- Minecraft Crash Report ----")
        || line.starts_with("Exception in thread")
    {
        s.crash = true;
    }
    if let Some(c) = DESCRIPTION.captures(line) {
        s.crash = true;
        s.description
            .get_or_insert(c.get(1).map_or("", |m| m.as_str()));
    }
    if EXCEPTION.is_match(line) {
        s.exception.get_or_insert(line);
    }
}

fn scan(text: &str, hide: &Hide) -> Vec<Finding> {
    let mut s = Scan::default();
    for line in text.lines() {
        scan_line(&mut s, line);
    }
    let shown = |line: &str| Some(sanitize_with(line, hide));
    // Mod names come from the file as well: hidden like any other text.
    let named = |mods: Vec<String>| -> Vec<String> {
        mods.iter()
            .map(|m| cut(&redact(m, hide), MOD_CHARS))
            .filter(|m| !m.is_empty())
            .collect()
    };
    let mut out = Vec::new();
    if let Some((needed, running, line)) = s.java {
        out.push(Finding {
            cause: Cause::WrongJava { needed, running },
            evidence: shown(line),
        });
    }
    for (slot, make) in [
        (
            s.missing,
            (|mods| Cause::MissingDependency { mods }) as fn(Vec<String>) -> Cause,
        ),
        (s.incompatible, |mods| Cause::IncompatibleMods { mods }),
        (s.duplicate, |mods| Cause::DuplicateMod { mods }),
        (s.mixin, |mods| Cause::MixinConflict { mods }),
    ] {
        if let Some((mods, line)) = slot {
            out.push(Finding {
                cause: make(named(mods)),
                evidence: shown(line),
            });
        }
    }
    if let Some(line) = s.oom {
        out.push(Finding {
            cause: Cause::OutOfMemory,
            evidence: shown(line),
        });
    }
    if let Some(line) = s.driver {
        out.push(Finding {
            cause: Cause::GraphicsDriver,
            evidence: shown(line),
        });
    } else if let Some(line) = s.jvm {
        // A crash in a driver's code is reported as the driver.
        out.push(Finding {
            cause: Cause::JvmCrash,
            evidence: shown(line),
        });
    }
    if out.is_empty() && s.crash {
        out.push(Finding {
            cause: Cause::Unknown {
                description: s
                    .description
                    .map(|d| cut(&redact(d, hide), DESCRIPTION_CHARS))
                    .filter(|d| !d.is_empty()),
            },
            evidence: s.exception.or(s.description).and_then(shown),
        });
    }
    out
}

/// The findings of one text (a crash report or a log), without the caller's secrets.
pub fn analyze_text(text: &str) -> Vec<Finding> {
    scan(text, &Hide::secrets(&[]))
}

/// A plain folder (not a link) at `path`.
fn plain_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !is_link(&m))
}

fn modified_secs(meta: &std::fs::Metadata) -> Option<u64> {
    meta.modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

/// Whether a file name may be shown as it is: no control or bidi characters, at most
/// `SOURCE_NAME_CHARS` characters. Other files are not read at all.
fn showable_name(name: &str) -> bool {
    name.chars().count() <= SOURCE_NAME_CHARS && !name.chars().any(hidden_char)
}

/// The newest plain file in the plain folder `dir` whose name `wanted` accepts. Of the matching
/// names (at most `MAX_SCANNED` entries are read) the `MAX_LISTED` greatest are looked at: the
/// names carry their date, so these are the newest even in a folder with thousands of reports.
fn newest(dir: &Path, wanted: impl Fn(&str) -> bool) -> Option<(PathBuf, String, Option<u64>)> {
    if !plain_dir(dir) {
        return None;
    }
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .take(MAX_SCANNED)
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| wanted(n) && showable_name(n))
        .collect();
    names.sort_unstable_by(|a, b| b.cmp(a));
    names.truncate(MAX_LISTED);
    let mut best: Option<(PathBuf, String, Option<u64>)> = None;
    for name in names {
        let path = dir.join(&name);
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_file() || is_link(&meta) {
            continue;
        }
        let modified = modified_secs(&meta);
        if best.as_ref().is_none_or(|b| modified > b.2) {
            best = Some((path, name, modified));
        }
    }
    best
}

fn read_head(path: &Path, limit: u64) -> std::io::Result<String> {
    let mut bytes = Vec::new();
    open_plain(path)?.take(limit).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// The last `limit` bytes, from the first full line in them.
fn read_tail(path: &Path, limit: u64) -> std::io::Result<String> {
    let mut file = open_plain(path)?;
    let len = file.metadata()?.len();
    let start = len.saturating_sub(limit);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(limit).read_to_end(&mut bytes)?;
    if start > 0 {
        let from = bytes
            .iter()
            .position(|&b| b == b'\n')
            .map_or(bytes.len(), |i| i + 1);
        bytes.drain(..from);
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Analyzes the files of instance `id`. `secrets` are values to hide in what is shown (the access
/// token of the run, when the caller has it); user paths and token shapes are hidden always.
pub fn analyze(paths: &Paths, id: &str, secrets: &[&str]) -> Result<Report> {
    let dir = instance_dir(paths, id)?;
    let mut sources = Vec::new();
    let mut texts = Vec::new();
    let mut take = |kind, found: Option<(PathBuf, String, Option<u64>)>, tail: bool| {
        let Some((path, name, modified)) = found else {
            return;
        };
        let text = if tail {
            read_tail(&path, LOG_BYTES)
        } else {
            read_head(&path, REPORT_BYTES)
        };
        if let Ok(text) = text {
            texts.push(text);
            sources.push(Source {
                kind,
                name,
                modified,
            });
        }
    };
    take(
        SourceKind::CrashReport,
        newest(&dir.join("crash-reports"), |n| {
            n.starts_with("crash-") && n.ends_with(".txt")
        }),
        false,
    );
    take(
        SourceKind::GameLog,
        newest(&dir.join("logs"), |n| n == "latest.log"),
        true,
    );
    take(
        SourceKind::JvmCrash,
        newest(&dir, |n| n.starts_with("hs_err_pid") && n.ends_with(".log")),
        false,
    );

    // The data folder may lie outside the profile (D:\...), and the account name may name a
    // folder anywhere: both are hidden too.
    let account = std::env::var("USERNAME").ok();
    let hide = Hide {
        secrets,
        data_root: Some(paths.root()),
        account: account.as_deref(),
    };
    let mut findings: Vec<Finding> = Vec::new();
    for text in &texts {
        for f in scan(text, &hide) {
            let same =
                |g: &Finding| std::mem::discriminant(&g.cause) == std::mem::discriminant(&f.cause);
            if !findings.iter().any(same) {
                findings.push(f);
            }
        }
    }
    if findings
        .iter()
        .any(|f| !matches!(f.cause, Cause::Unknown { .. }))
    {
        findings.retain(|f| !matches!(f.cause, Cause::Unknown { .. }));
    }
    findings.sort_by_key(|f| f.cause.weight());
    Ok(Report { sources, findings })
}

#[cfg(test)]
mod tests;
