//! The catalogue of performance profiles: which mod projects make up "Balanced" and "Max FPS" for
//! a range of game versions and loaders. The data is `data/fps-profiles.json`, embedded at build
//! time; nothing is loaded from the network. It names projects, never mod versions: those are
//! resolved for the instance when a profile is applied.

use crate::loaders::LoaderKind;
use crate::manifest::VersionManifest;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The schema version this build reads.
pub const SCHEMA: u32 = 1;

/// A performance profile. `Vanilla` is never in the data: it is always the empty list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProfileId {
    #[serde(rename = "vanilla")]
    Vanilla,
    #[serde(rename = "balanced")]
    Balanced,
    #[serde(rename = "max-fps")]
    MaxFps,
}

/// One mod project a slot can name.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub title: String,
    pub modrinth: Option<String>,
    pub curseforge: Option<u32>,
}

/// The slots of both profiles of one range. A slot is an ordered list of candidate project keys:
/// the first one available wins.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RangeProfiles {
    pub balanced: Vec<Vec<String>>,
    #[serde(rename = "max-fps")]
    pub max_fps: Vec<Vec<String>>,
}

/// A range of game versions (by release time, both ends included) and the loaders it is for.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Range {
    pub id: String,
    pub from: String,
    /// `None`: open to the newest version.
    pub to: Option<String>,
    pub loaders: Vec<LoaderKind>,
    pub profiles: RangeProfiles,
}

/// A mod file without a book entry in `mods/` that a project does not work with, recognised by
/// the start of its file name (compared in lower case).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ManualConflict {
    pub project: String,
    pub file_name_prefix: String,
}

/// The checked profile data. Only built by `shipped` and `from_json`, which validate it.
#[derive(Clone, Debug)]
pub struct Catalog {
    revision: String,
    projects: BTreeMap<String, Project>,
    ranges: Vec<Range>,
    conflicts: Vec<[String; 2]>,
    manual_conflicts: Vec<ManualConflict>,
}

impl ProfileId {
    pub const ALL: [ProfileId; 3] = [ProfileId::Vanilla, ProfileId::Balanced, ProfileId::MaxFps];

    /// The wire name (`vanilla`, `balanced`, `max-fps`).
    pub fn slug(self) -> &'static str {
        match self {
            ProfileId::Vanilla => "vanilla",
            ProfileId::Balanced => "balanced",
            ProfileId::MaxFps => "max-fps",
        }
    }
}

impl std::fmt::Display for ProfileId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.slug())
    }
}

impl std::str::FromStr for ProfileId {
    type Err = String;
    fn from_str(s: &str) -> std::result::Result<Self, String> {
        ProfileId::ALL
            .into_iter()
            .find(|p| p.slug() == s)
            .ok_or_else(|| format!("unknown profile '{s}' (expected vanilla, balanced or max-fps)"))
    }
}

/// What the JSON holds, before it is checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Data {
    schema: u32,
    revision: String,
    projects: BTreeMap<String, Project>,
    ranges: Vec<Range>,
    conflicts: Vec<[String; 2]>,
    manual_conflicts: Vec<ManualConflict>,
}

/// The data this build ships with.
const SHIPPED: &str = include_str!("../../../../data/fps-profiles.json");

/// The loaders, start and end of a checked range as release numbers; `None` as end is open.
type Span<'a> = (&'a [LoaderKind], Vec<u32>, Option<Vec<u32>>);

/// The most characters of a project title.
const MAX_TITLE: usize = 64;

/// A refusal with a fixed text: never anything from the data itself.
fn bad(text: &str) -> Error {
    Error::ProfileData(text.to_string())
}

/// A release id as numbers (`1.20.5` -> `[1, 20, 5]`, `26.1` -> `[26, 1]`), so ranges can be
/// checked for overlaps without the version list. Snapshots and other ids are `None`.
fn release_number(id: &str) -> Option<Vec<u32>> {
    let parts: Vec<&str> = id.split('.').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    parts
        .iter()
        .map(|p| {
            (!p.is_empty() && p.len() <= 4 && p.bytes().all(|b| b.is_ascii_digit()))
                .then(|| p.parse().ok())
                .flatten()
        })
        .collect()
}

/// A project key or a file name prefix: lower-case ASCII letters, digits, `-`, `_`, `.`.
fn plain_key(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_' | b'.')
        })
}

impl Catalog {
    /// The catalogue built into this build, parsed and checked once.
    pub fn shipped() -> Result<&'static Catalog> {
        static SHIPPED_CATALOG: std::sync::OnceLock<std::result::Result<Catalog, String>> =
            std::sync::OnceLock::new();
        SHIPPED_CATALOG
            .get_or_init(|| {
                Catalog::from_json(SHIPPED).map_err(|e| match e {
                    Error::ProfileData(text) => text,
                    other => other.to_string(),
                })
            })
            .as_ref()
            .map_err(|text| Error::ProfileData(text.clone()))
    }

    /// Parses and checks profile data: schema 1, every candidate and conflict names a listed
    /// project, Modrinth ids are plain URL segments, range ends are release ids with `from` not
    /// after `to`, and no two ranges of the same loader overlap. Any failure is `ProfileData`
    /// with a fixed text.
    pub fn from_json(text: &str) -> Result<Catalog> {
        // serde quotes the offending value in its messages: only a fixed text leaves.
        let data: Data =
            serde_json::from_str(text).map_err(|_| bad("not valid JSON of the expected shape"))?;
        if data.schema != SCHEMA {
            return Err(bad("unsupported schema"));
        }
        crate::paths::validate_id(&data.revision).map_err(|_| bad("invalid revision"))?;
        for (key, p) in &data.projects {
            if !plain_key(key) {
                return Err(bad("invalid project key"));
            }
            if p.title.trim().is_empty()
                || p.title.chars().count() > MAX_TITLE
                || p.title.chars().any(char::is_control)
            {
                return Err(bad("invalid project title"));
            }
            if let Some(id) = &p.modrinth {
                crate::content::check_remote_id(id).map_err(|_| bad("invalid Modrinth id"))?;
            }
            if p.curseforge == Some(0) {
                return Err(bad("invalid CurseForge id"));
            }
        }
        let known = |key: &String| data.projects.contains_key(key);
        let mut spans: Vec<Span> = Vec::new();
        for r in &data.ranges {
            crate::paths::validate_id(&r.id).map_err(|_| bad("invalid range id"))?;
            let from = release_number(&r.from).ok_or_else(|| bad("invalid range start"))?;
            let to = match &r.to {
                Some(to) => Some(release_number(to).ok_or_else(|| bad("invalid range end"))?),
                None => None,
            };
            if to.as_ref().is_some_and(|to| *to < from) {
                return Err(bad("a range ends before it starts"));
            }
            if r.loaders.is_empty() {
                return Err(bad("a range has no loader"));
            }
            for slot in r.profiles.balanced.iter().chain(&r.profiles.max_fps) {
                if slot.is_empty() {
                    return Err(bad("a profile has an empty slot"));
                }
                if !slot.iter().all(known) {
                    return Err(bad("a slot names a project the data does not list"));
                }
            }
            for (loaders, f, t) in &spans {
                let shared = r.loaders.iter().any(|l| loaders.contains(l));
                // [from, to] and [f, t] overlap unless one ends before the other starts.
                let apart =
                    to.as_ref().is_some_and(|to| to < f) || t.as_ref().is_some_and(|t| *t < from);
                if shared && !apart {
                    return Err(bad("two ranges of the same loader overlap"));
                }
            }
            spans.push((&r.loaders, from, to));
        }
        for [a, b] in &data.conflicts {
            if !known(a) || !known(b) || a == b {
                return Err(bad("a conflict names a project the data does not list"));
            }
        }
        for m in &data.manual_conflicts {
            if !known(&m.project) {
                return Err(bad("a conflict names a project the data does not list"));
            }
            if !plain_key(&m.file_name_prefix) {
                return Err(bad("invalid file name prefix"));
            }
        }
        Ok(Catalog {
            revision: data.revision,
            projects: data.projects,
            ranges: data.ranges,
            conflicts: data.conflicts,
            manual_conflicts: data.manual_conflicts,
        })
    }

    /// The date-like revision of the data (`2026-12-03`), recorded with an applied profile.
    pub fn revision(&self) -> &str {
        &self.revision
    }

    pub fn project(&self, key: &str) -> Option<&Project> {
        self.projects.get(key)
    }

    pub fn ranges(&self) -> &[Range] {
        &self.ranges
    }

    /// Pairs of project keys that do not work together.
    pub fn conflicts(&self) -> &[[String; 2]] {
        &self.conflicts
    }

    pub fn manual_conflicts(&self) -> &[ManualConflict] {
        &self.manual_conflicts
    }

    /// The range of `loader` that contains game version `game`, compared by the release time in
    /// the version list (both ends included), so a snapshot falls into the range of its date. A
    /// version the list does not know has no range; neither has a range whose ends it does not
    /// know. Mojang writes every release time in the same UTC form, so the texts compare in order.
    pub fn range_for(
        &self,
        manifest: &VersionManifest,
        game: &str,
        loader: LoaderKind,
    ) -> Option<&Range> {
        // Exact ids only: the `latest` aliases of `VersionManifest::find` are not versions here.
        let time = |id: &str| {
            manifest
                .versions
                .iter()
                .find(|v| v.id == id)
                .map(|v| v.release_time.as_str())
        };
        let at = time(game)?;
        self.ranges.iter().find(|r| {
            if !r.loaders.contains(&loader) {
                return false;
            }
            let Some(from) = time(&r.from) else {
                return false;
            };
            let to_ok = match &r.to {
                Some(to) => time(to).is_some_and(|to| at <= to),
                None => true,
            };
            from <= at && to_ok
        })
    }

    /// The slots of `profile` in `range`; `Vanilla` has none.
    pub fn slots<'a>(&self, range: &'a Range, profile: ProfileId) -> &'a [Vec<String>] {
        match profile {
            ProfileId::Vanilla => &[],
            ProfileId::Balanced => &range.profiles.balanced,
            ProfileId::MaxFps => &range.profiles.max_fps,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::{Latest, VersionEntry, VersionKind};

    const VALID: &str = include_str!("../../tests/fixtures/profiles/valid.json");

    fn valid() -> serde_json::Value {
        serde_json::from_str(VALID).unwrap()
    }

    fn parse(v: &serde_json::Value) -> Result<Catalog> {
        Catalog::from_json(&v.to_string())
    }

    fn entry(id: &str, kind: VersionKind, time: &str) -> VersionEntry {
        VersionEntry {
            id: id.into(),
            kind,
            url: format!("https://example.invalid/{id}.json"),
            sha1: "0".repeat(40),
            release_time: time.into(),
        }
    }

    fn manifest() -> VersionManifest {
        use VersionKind::{Release, Snapshot};
        VersionManifest {
            latest: Latest {
                release: "26.1".into(),
                snapshot: "26.2-snapshot-1".into(),
            },
            versions: vec![
                entry("26.2-snapshot-1", Snapshot, "2026-04-01T10:00:00+00:00"),
                entry("26.1", Release, "2026-03-24T10:00:00+00:00"),
                entry("1.21.11", Release, "2025-12-09T12:00:00+00:00"),
                entry("1.21.5", Release, "2025-03-25T12:00:00+00:00"),
                entry("24w33a", Snapshot, "2024-08-14T12:00:00+00:00"),
                entry("1.20.5", Release, "2024-04-23T12:00:00+00:00"),
                entry("1.20.4", Release, "2023-12-07T12:00:00+00:00"),
                entry("1.8.9", Release, "2015-12-03T12:00:00+00:00"),
            ],
        }
    }

    fn refused(v: &serde_json::Value) -> String {
        match parse(v) {
            Err(Error::ProfileData(text)) => text,
            other => panic!("expected ProfileData, got {other:?}"),
        }
    }

    #[test]
    fn shipped_catalog_parses_and_validates() {
        let catalog = Catalog::shipped().unwrap();
        assert_eq!(catalog.revision().len(), "2026-12-03".len());
        // Every range has both profiles, and every candidate resolves to a listed project.
        for range in catalog.ranges() {
            for profile in [ProfileId::Balanced, ProfileId::MaxFps] {
                for slot in catalog.slots(range, profile) {
                    assert!(!slot.is_empty(), "{}: empty slot", range.id);
                    for key in slot {
                        assert!(catalog.project(key).is_some(), "{}: {key}", range.id);
                    }
                }
            }
        }
    }

    #[test]
    fn valid_fixture_parses() {
        let c = parse(&valid()).unwrap();
        assert_eq!(c.revision(), "2026-12-03");
        assert_eq!(c.ranges().len(), 3);
        assert_eq!(c.project("sodium").unwrap().title, "Sodium");
        assert_eq!(c.project("embeddium").unwrap().curseforge, Some(908741));
        assert_eq!(
            c.conflicts(),
            &[["sodium".to_string(), "embeddium".to_string()]]
        );
        assert_eq!(c.manual_conflicts()[0].file_name_prefix, "optifine");
    }

    #[test]
    fn range_is_chosen_by_release_time_inclusive() {
        let c = parse(&valid()).unwrap();
        let m = manifest();
        for game in ["1.20.5", "1.21.5", "1.21.11"] {
            assert_eq!(
                c.range_for(&m, game, LoaderKind::Fabric).unwrap().id,
                "1.20.5-1.21.11",
                "{game}"
            );
        }
        assert!(c.range_for(&m, "1.20.4", LoaderKind::Fabric).is_none());
        // Same version, a loader the range is not for.
        assert!(c.range_for(&m, "1.21.5", LoaderKind::Forge).is_none());
        assert_eq!(
            c.range_for(&m, "1.8.9", LoaderKind::LegacyFabric)
                .unwrap()
                .id,
            "1.8.9"
        );
        // An open end reaches the newest version.
        assert_eq!(
            c.range_for(&m, "26.1", LoaderKind::NeoForge).unwrap().id,
            "26.x"
        );
    }

    #[test]
    fn snapshot_falls_into_its_dated_range() {
        let c = parse(&valid()).unwrap();
        let m = manifest();
        assert_eq!(
            c.range_for(&m, "24w33a", LoaderKind::Fabric).unwrap().id,
            "1.20.5-1.21.11"
        );
        assert_eq!(
            c.range_for(&m, "26.2-snapshot-1", LoaderKind::Fabric)
                .unwrap()
                .id,
            "26.x"
        );
    }

    #[test]
    fn unknown_version_has_no_range() {
        let c = parse(&valid()).unwrap();
        let m = manifest();
        assert!(c.range_for(&m, "1.21.12", LoaderKind::Fabric).is_none());
        // The aliases of `VersionManifest::find` are no version ids here.
        assert!(c.range_for(&m, "latest", LoaderKind::Fabric).is_none());
        // A range whose end the list does not know matches nothing.
        let mut v = valid();
        v["ranges"][0]["to"] = "1.21.99".into();
        let c = parse(&v).unwrap();
        assert!(c.range_for(&m, "1.21.5", LoaderKind::Fabric).is_none());
    }

    #[test]
    fn vanilla_has_no_slots() {
        let c = parse(&valid()).unwrap();
        for range in c.ranges() {
            assert!(c.slots(range, ProfileId::Vanilla).is_empty());
        }
        let r = &c.ranges()[0];
        assert_eq!(c.slots(r, ProfileId::Balanced).len(), 3);
        assert_eq!(c.slots(r, ProfileId::MaxFps).len(), 4);
        assert_eq!(c.slots(r, ProfileId::MaxFps)[0], ["sodium", "embeddium"]);
    }

    #[test]
    fn profile_ids_have_their_wire_names() {
        for (p, s) in [
            (ProfileId::Vanilla, "vanilla"),
            (ProfileId::Balanced, "balanced"),
            (ProfileId::MaxFps, "max-fps"),
        ] {
            assert_eq!(serde_json::to_value(p).unwrap(), s);
            assert_eq!(p.slug(), s);
            assert_eq!(s.parse::<ProfileId>().unwrap(), p);
        }
        assert!("max_fps".parse::<ProfileId>().is_err());
    }

    #[test]
    fn unknown_candidate_is_refused() {
        let mut v = valid();
        v["ranges"][0]["profiles"]["max-fps"][3] = serde_json::json!(["nope"]);
        refused(&v);
        let mut v = valid();
        v["conflicts"] = serde_json::json!([["sodium", "nope"]]);
        refused(&v);
        let mut v = valid();
        v["manualConflicts"][0]["project"] = "nope".into();
        refused(&v);
        // An empty slot is refused too.
        let mut v = valid();
        v["ranges"][0]["profiles"]["balanced"][0] = serde_json::json!([]);
        refused(&v);
    }

    #[test]
    fn overlapping_ranges_are_refused() {
        // Same loader, overlapping versions.
        let mut v = valid();
        v["ranges"][1]["from"] = "1.21.11".into();
        refused(&v);
        // An open end overlaps everything after its start.
        let mut v = valid();
        let mut extra = v["ranges"][1].clone();
        extra["id"] = "late".into();
        extra["from"] = "27.1".into();
        extra["to"] = "27.2".into();
        v["ranges"].as_array_mut().unwrap().push(extra);
        refused(&v);
        // Different loaders may share versions.
        let mut v = valid();
        v["ranges"][1]["from"] = "1.21.11".into();
        v["ranges"][1]["loaders"] = serde_json::json!(["forge"]);
        parse(&v).unwrap();
        // A range that ends before it starts.
        let mut v = valid();
        v["ranges"][0]["to"] = "1.20.4".into();
        refused(&v);
    }

    #[test]
    fn bad_modrinth_id_is_refused() {
        for bad in ["../x", "a/b", "a?b=1", "", "a b"] {
            let mut v = valid();
            v["projects"]["sodium"]["modrinth"] = bad.into();
            refused(&v);
        }
    }

    #[test]
    fn other_bad_data_is_refused() {
        let mut v = valid();
        v["schema"] = 2.into();
        refused(&v);
        let mut v = valid();
        v["ranges"][0]["from"] = "1.20.5/../x".into();
        refused(&v);
        let mut v = valid();
        v["ranges"][0]["from"] = "24w33a".into();
        refused(&v);
        let mut v = valid();
        v["ranges"][0]["loaders"] = serde_json::json!([]);
        refused(&v);
        let mut v = valid();
        v["revision"] = "".into();
        refused(&v);
        let mut v = valid();
        v["unexpected"] = true.into();
        refused(&v);
        let mut v = valid();
        v["conflicts"] = serde_json::json!([["sodium", "sodium"]]);
        refused(&v);
        let mut v = valid();
        v["manualConflicts"][0]["fileNamePrefix"] = "".into();
        refused(&v);
    }

    #[test]
    fn error_text_quotes_no_file_content() {
        let marker = "QUOTEDzz9";
        let mut unknown = valid();
        unknown["ranges"][0]["profiles"]["balanced"][0] = serde_json::json!([marker]);
        let mut bad_id = valid();
        bad_id["projects"]["sodium"]["modrinth"] = format!("{marker}/x").into();
        let mut bad_field = valid();
        bad_field[marker] = 1.into();
        let mut bad_type = valid();
        bad_type["schema"] = marker.into();
        for v in [unknown, bad_id, bad_field, bad_type] {
            let text = refused(&v);
            assert!(!text.contains(marker), "{text}");
            assert!(!Error::ProfileData(text).to_string().contains(marker));
        }
        // Not even JSON: the parser's message quotes nothing either.
        match Catalog::from_json(&format!("{{\"{marker}\"")) {
            Err(Error::ProfileData(text)) => assert!(!text.contains(marker), "{text}"),
            other => panic!("{other:?}"),
        }
    }
}
