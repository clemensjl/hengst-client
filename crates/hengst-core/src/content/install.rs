//! Installing mods into an instance with their required dependencies, switching them on and off,
//! and removing them to the Recycle Bin.
//!
//! Security notes (the order of the checks matters):
//! - Every file name from metadata passes `safe_file_name` and is joined onto `<instance>/mods`
//!   only; `mods` itself must be a real folder (no junction or symlink is written through).
//! - A file is fetched into a staging folder under `<root>/tmp`, checked against its SHA-512 (or
//!   SHA-1 when there is no SHA-512) in memory, and only then renamed into `mods/`. A file without
//!   any hash is refused before anything is fetched (`NoChecksum`), so is one without a URL
//!   (`DistributionBlocked`).
//! - A name in `mods/` that the book does not record for the same project is never replaced
//!   (`ContentFileExists`), checked before the downloads and again under the lock.
//! - Removing and replacing only go through the `trash` callback (the Recycle Bin in the app).
//! - Nothing changes while the game of the instance runs (`InstanceRunning`, checked again right
//!   before files are moved).
//! - A cancel or an error during the downloads leaves `mods/` and the book as they were, and the
//!   staging folder is removed.

use super::book::{self, disabled_name, plain_file, taken, Book, BookEntry};
use super::{
    display_title, safe_file_name, ContentProvider, ContentVersion, DependencyKind, Provider,
};
use crate::download::{verify, Downloader, MAX_FILE_BYTES};
use crate::instances::{instance_dir, load};
use crate::paths::Paths;
use crate::process::CancelFlag;
use crate::progress::{Progress, ProgressSink, Transfer};
use crate::{Error, Result};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The most files one install may bring in (the chosen project plus its dependencies).
pub const MAX_PLAN_FILES: usize = 64;
/// The most provider requests one plan may make (a dependency named by version only costs two).
const MAX_PLAN_REQUESTS: usize = 2 * MAX_PLAN_FILES;

/// One file an install would add.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedFile {
    pub version: ContentVersion,
    pub title: String,
    /// The chosen project (not a dependency).
    pub explicit: bool,
    /// The projects this one requires (same provider).
    pub requires: Vec<String>,
}

/// What `install` would do, for the user to confirm: every file with its size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallPlan {
    pub instance: String,
    pub files: Vec<PlannedFile>,
}

impl InstallPlan {
    pub fn total_bytes(&self) -> u64 {
        self.files.iter().map(|f| f.version.file.size).sum()
    }
}

/// Refused unless the file can be fetched (a URL), verified (a hash) and placed (a safe name).
fn check_file(v: &ContentVersion, title: &str) -> Result<()> {
    let Some(url) = &v.file.url else {
        return Err(Error::DistributionBlocked {
            project: title.to_string(),
        });
    };
    // Only web URLs; the host is the platform's choice (its CDN).
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(Error::UnsafePath(url.clone()));
    }
    if v.file.sha1.is_none() && v.file.sha512.is_none() {
        return Err(Error::NoChecksum { url: url.clone() });
    }
    if v.file.size > MAX_FILE_BYTES as u64 {
        return Err(Error::TooLarge {
            url: url.clone(),
            limit: MAX_FILE_BYTES,
        });
    }
    safe_file_name(&v.file.file_name)?;
    Ok(())
}

/// Plans installing `version` (titled `title`) of `provider` into instance `id`: required
/// dependencies are resolved recursively (the newest version for the instance's game and loader,
/// unless the dependency names a version); projects already in the book are skipped, a visited set
/// ends cycles, at most `MAX_PLAN_FILES` files. An incompatible dependency that is installed or
/// planned is `IncompatibleContent`. Optional and embedded dependencies are not fetched.
/// Dependencies carry their project's title (one `project_titles` request, inside the request
/// budget; the version name when it is missing, does not fit the budget or fails).
pub async fn plan_install<P: ContentProvider>(
    paths: &Paths,
    id: &str,
    provider: &P,
    version: ContentVersion,
    title: &str,
) -> Result<InstallPlan> {
    plan_many(paths, id, provider, vec![(version, title.to_string())]).await
}

/// `plan_install` for several chosen projects at once (a performance profile): the walk starts
/// with all `roots` (version and title, in order), each is planned once, and a dependency shared by
/// several roots (or a root another root requires) is planned once. `MAX_PLAN_FILES` and the
/// request budget hold for the whole plan, not per root.
pub async fn plan_many<P: ContentProvider>(
    paths: &Paths,
    id: &str,
    provider: &P,
    roots: Vec<(ContentVersion, String)>,
) -> Result<InstallPlan> {
    plan_with_installed(paths, id, provider, roots, Vec::new()).await
}

/// What the walk does with a version.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Walk {
    /// Planned as a chosen project.
    Chosen,
    /// Planned as a required dependency.
    Dependency,
    /// Installed already: only its required dependencies are walked; it is not planned.
    Installed,
}

/// `plan_many` that also plans the missing required dependencies of `installed`, projects the
/// book records for this provider (re-applying a profile after an install that stopped midway).
/// The version the book records is looked up by its id (one request each, inside the request
/// budget) and its required dependencies are walked like those of a root; the installed file is
/// not planned, not checked and not touched. A project not in the book, a recorded version the
/// platform no longer serves (404 or no file), and an answer for another project add nothing. A
/// dependency of an installed file whose file name is there already (in the book under any
/// platform, or in `mods/`, also switched off) is not planned: a copy from the other platform
/// under another name cannot be told apart, the catalogue holds no mapping between platforms.
pub async fn plan_with_installed<P: ContentProvider>(
    paths: &Paths,
    id: &str,
    provider: &P,
    roots: Vec<(ContentVersion, String)>,
    installed_projects: Vec<String>,
) -> Result<InstallPlan> {
    let instance = load(paths, id)?;
    let loader = instance
        .config
        .loader
        .as_ref()
        .ok_or(Error::ContentNeedsLoader)?
        .kind;
    let game = instance.config.game.clone();
    let platform = provider.provider();
    if let Some((v, _)) = roots.iter().find(|(v, _)| v.provider != platform) {
        return Err(Error::UnsafePath(v.id.clone()));
    }
    let book = book::read(&instance.dir, id)?;
    let installed = |project: &str| {
        book.entries
            .iter()
            .find(|e| e.same_project(platform, project))
    };
    // A file of this name is there already: in the book under any platform, or in `mods/` (added
    // by hand, also switched off). A linked `mods` is refused by `install`, not here. Called with
    // names that passed `safe_file_name` only.
    let mods = book::mods_dir(&instance.dir).ok().flatten();
    let present = |name: &str| {
        book.entries.iter().any(|e| e.names(name))
            || mods
                .as_ref()
                .is_some_and(|m| taken(&m.join(name)) || taken(&m.join(disabled_name(name))))
    };

    // Named after the chosen projects (one for `plan_install`).
    let label = roots
        .iter()
        .map(|(_, t)| t.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let too_many = || Error::TooManyDependencies {
        project: label.clone(),
        limit: MAX_PLAN_FILES,
    };
    if roots.len() > MAX_PLAN_FILES {
        return Err(too_many());
    }
    let mut visited: HashSet<String> = HashSet::new();
    let mut queue = VecDeque::new();
    for (v, title) in roots {
        // The same project twice is planned once.
        if visited.insert(v.project_id.clone()) {
            queue.push_back((v, title, Walk::Chosen));
        }
    }
    // Dependencies named by version only: version id -> project, so each is looked up once.
    let mut pinned: HashMap<String, String> = HashMap::new();
    // Every provider request costs one; the walk stops before the budget is exceeded.
    let mut requests = 0usize;
    let spend = |requests: &mut usize| {
        *requests += 1;
        if *requests > MAX_PLAN_REQUESTS {
            Err(too_many())
        } else {
            Ok(())
        }
    };
    // Installed entries in the queue: only their dependencies are walked.
    let mut installed_queued = 0usize;
    for project in installed_projects {
        let Some(entry) = installed(&project) else {
            continue;
        };
        if !visited.insert(project) {
            continue;
        }
        spend(&mut requests)?;
        let v = match provider.version(&entry.version_id).await {
            Err(Error::Status { status: 404, .. }) | Err(Error::NoCompatibleVersion { .. }) => {
                continue
            }
            other => other?,
        };
        // An answer for another project is never walked in its place.
        if entry.same_project(v.provider, &v.project_id) {
            queue.push_back((v, entry.title.clone(), Walk::Installed));
            installed_queued += 1;
        }
    }
    let mut files: Vec<PlannedFile> = Vec::new();
    while let Some((v, name, walk)) = queue.pop_front() {
        if walk == Walk::Installed {
            installed_queued -= 1;
        }
        if walk != Walk::Installed {
            check_file(&v, &name)?;
        }
        let mut requires = Vec::new();
        for dep in &v.dependencies {
            match dep.kind {
                DependencyKind::Optional | DependencyKind::Embedded => {}
                // An installed file was checked when it was installed; only what it requires is
                // looked at.
                DependencyKind::Incompatible if walk == Walk::Installed => {}
                DependencyKind::Incompatible => {
                    let Some(project) = &dep.project_id else {
                        continue;
                    };
                    let clash = installed(project).map(|e| e.title.clone()).or_else(|| {
                        files
                            .iter()
                            .find(|f| &f.version.project_id == project)
                            .map(|f| f.title.clone())
                    });
                    if let Some(with) = clash {
                        return Err(Error::IncompatibleContent {
                            project: name.clone(),
                            with,
                        });
                    }
                }
                DependencyKind::Required => {
                    // Bounded before every request: the current file, everything planned or
                    // queued (installed entries waiting in the queue never become files), and the
                    // one this dependency would add.
                    if files.len() + queue.len() - installed_queued + 2 > MAX_PLAN_FILES {
                        return Err(too_many());
                    }
                    let project = match (&dep.project_id, &dep.version_id) {
                        (Some(p), _) => p.clone(),
                        (None, Some(vid)) => match pinned.get(vid) {
                            Some(p) => p.clone(),
                            None => {
                                spend(&mut requests)?;
                                let p = provider.version(vid).await?.project_id;
                                pinned.insert(vid.clone(), p.clone());
                                p
                            }
                        },
                        (None, None) => continue,
                    };
                    requires.push(project.clone());
                    if installed(&project).is_some() || !visited.insert(project.clone()) {
                        continue;
                    }
                    // Also a pinned version is taken only from the versions the provider lists
                    // for the instance's game version and loader.
                    spend(&mut requests)?;
                    let fitting = provider
                        .versions(&project, &game, loader)
                        .await?
                        .into_iter()
                        // An answer for another project is never taken in its place.
                        .filter(|c| c.project_id == project);
                    let resolved = match &dep.version_id {
                        Some(vid) => fitting.into_iter().find(|c| &c.id == vid),
                        None => fitting.into_iter().next(),
                    }
                    .ok_or_else(|| Error::NoCompatibleVersion {
                        project: project.clone(),
                    })?;
                    // What an installed file requires can be there from the other platform (another
                    // project id) or added by hand: the same file name is not planned a second time.
                    // Only a safe name is looked up; an unsafe one is queued and `check_file`
                    // refuses it (`UnsafePath`), so no path outside `mods/` is ever touched.
                    if walk == Walk::Installed
                        && safe_file_name(&resolved.file.file_name).is_ok_and(|n| present(&n))
                    {
                        continue;
                    }
                    let dep_title = resolved.name.clone();
                    queue.push_back((resolved, dep_title, Walk::Dependency));
                }
            }
        }
        if walk == Walk::Installed {
            continue;
        }
        files.push(PlannedFile {
            version: v,
            title: name,
            explicit: walk == Walk::Chosen,
            requires,
        });
        if files.len() + queue.len() - installed_queued > MAX_PLAN_FILES {
            return Err(too_many());
        }
    }
    // A planned file that is incompatible with a planned project found later in the walk.
    for f in &files {
        for dep in &f.version.dependencies {
            if dep.kind != DependencyKind::Incompatible {
                continue;
            }
            if let Some(other) = files
                .iter()
                .find(|o| Some(&o.version.project_id) == dep.project_id.as_ref())
            {
                return Err(Error::IncompatibleContent {
                    project: f.title.clone(),
                    with: other.title.clone(),
                });
            }
        }
    }
    refuse_duplicate_names(&files)?;
    // Dependencies are titled by their project, not by their version: display text only, set
    // after every check above, so it never decides a name, a path or what is fetched. One request
    // within the budget; when it does not fit or fails, the version name stays.
    let deps: Vec<String> = files
        .iter()
        .filter(|f| !f.explicit)
        .map(|f| f.version.project_id.clone())
        .collect();
    if !deps.is_empty() && spend(&mut requests).is_ok() {
        if let Ok(titles) = provider.project_titles(&deps).await {
            for f in files.iter_mut().filter(|f| !f.explicit) {
                if let Some(title) = titles
                    .get(&f.version.project_id)
                    .and_then(|t| display_title(t))
                {
                    f.title = title;
                }
            }
        }
    }
    Ok(InstallPlan {
        instance: id.to_string(),
        files,
    })
}

/// Two planned files whose names NTFS would treat as one (Unicode case folding, not only ASCII):
/// `ContentFileExists`. Checked in `plan_install` and again in `install`, as a plan's fields are
/// public.
fn refuse_duplicate_names(files: &[PlannedFile]) -> Result<()> {
    let mut seen = HashSet::new();
    for f in files {
        if !seen.insert(f.version.file.file_name.to_lowercase()) {
            return Err(Error::ContentFileExists {
                file: f.version.file.file_name.clone(),
            });
        }
    }
    Ok(())
}

pub(crate) fn refuse_running(paths: &Paths, id: &str) -> Result<()> {
    #[cfg(windows)]
    if crate::runlock::is_running(paths, id)? {
        return Err(Error::InstanceRunning { id: id.to_string() });
    }
    #[cfg(not(windows))]
    let _ = (paths, id);
    Ok(())
}

/// Refuses a planned name that is taken in `mods/` (enabled or disabled) by anything the book does
/// not record for the same project, and a name the book records for another project.
fn check_target(
    mods: Option<&Path>,
    book: &Book,
    provider: Provider,
    f: &PlannedFile,
) -> Result<()> {
    let name = safe_file_name(&f.version.file.file_name)?;
    let owner = book.find(&name);
    let ours = owner.is_some_and(|e| e.same_project(provider, &f.version.project_id));
    let on_disk =
        mods.is_some_and(|m| taken(&m.join(&name)) || taken(&m.join(disabled_name(&name))));
    if (on_disk || owner.is_some()) && !ours {
        return Err(Error::ContentFileExists { file: name });
    }
    Ok(())
}

/// Removes the staging folder when dropped (error, cancel, or the future being dropped).
pub(crate) struct Staging(PathBuf);

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn staging_dir(paths: &Paths, id: &str) -> Result<Staging> {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = paths.tmp();
    std::fs::create_dir_all(&tmp)?;
    let dir = tmp.join(format!("content-{id}-{}-{n}", std::process::id()));
    // `create_dir` fails on anything already there: the folder is always our own, fresh one.
    std::fs::create_dir(&dir)?;
    Ok(Staging(dir))
}

pub(crate) fn staged_path(staging: &Staging, index: usize) -> PathBuf {
    staging.0.join(format!("{index}.part"))
}

/// The most bytes a download may send: the size the metadata declares (the hash is of exactly
/// that file), else `MAX_FILE_BYTES`.
pub(crate) fn download_limit(declared: u64) -> usize {
    match usize::try_from(declared) {
        Ok(n) if n > 0 => n.min(MAX_FILE_BYTES),
        _ => MAX_FILE_BYTES,
    }
}

pub(crate) async fn cancelled(cancel: &CancelFlag) {
    while !cancel.is_cancelled() {
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// Moves `path` out with `trash`; a trasher that reports success but leaves the file is an error.
fn trash_file(path: &Path, trash: &(dyn Fn(&Path) -> Result<()> + Sync)) -> Result<()> {
    trash(&std::path::absolute(path)?)?;
    if taken(path) {
        return Err(Error::Io(std::io::Error::other(format!(
            "{} is still there after it was moved to the Recycle Bin",
            path.file_name().unwrap_or_default().to_string_lossy()
        ))));
    }
    Ok(())
}

/// Installs `plan`: checks that the game is not running, fetches every file into a staging folder
/// and verifies it, then (under the content lock, after checking again) renames the files into
/// `mods/` one by one and writes the book after each. An older file of the same project goes to
/// `trash`. Returns the new book entries. `cancel` stops the downloads; once files are moved it is
/// no longer looked at. The last step does file work and may wait for the content lock (at most
/// 20 s) on the calling thread.
pub async fn install(
    paths: &Paths,
    plan: &InstallPlan,
    client: &reqwest::Client,
    trash: &(dyn Fn(&Path) -> Result<()> + Sync),
    progress: ProgressSink,
    cancel: &CancelFlag,
    now: u64,
) -> Result<Vec<BookEntry>> {
    install_with(paths, plan, client, trash, progress, cancel, now, false).await
}

/// `install` for the companion jar (`companion::install` checked the plan): under the content
/// lock it refuses a `hengst-mod-*` file added by hand (`CompanionManualCopy`), and places the
/// new jar switched off when the old one is switched off, in the same locked step.
pub(crate) async fn install_companion_jar(
    paths: &Paths,
    plan: &InstallPlan,
    client: &reqwest::Client,
    trash: &(dyn Fn(&Path) -> Result<()> + Sync),
    progress: ProgressSink,
    cancel: &CancelFlag,
    now: u64,
) -> Result<Vec<BookEntry>> {
    install_with(paths, plan, client, trash, progress, cancel, now, true).await
}

#[allow(clippy::too_many_arguments)]
async fn install_with(
    paths: &Paths,
    plan: &InstallPlan,
    client: &reqwest::Client,
    trash: &(dyn Fn(&Path) -> Result<()> + Sync),
    progress: ProgressSink,
    cancel: &CancelFlag,
    now: u64,
    companion: bool,
) -> Result<Vec<BookEntry>> {
    let id = plan.instance.as_str();
    let dir = instance_dir(paths, id)?;
    refuse_running(paths, id)?;
    let book = book::read(&dir, id)?;
    book.ensure_writable(id)?;
    let mods = book::mods_dir(&dir)?;
    refuse_duplicate_names(&plan.files)?;
    for f in &plan.files {
        check_file(&f.version, &f.title)?;
        check_target(mods.as_deref(), &book, f.version.provider, f)?;
    }

    let staging = staging_dir(paths, id)?;
    let dl = Downloader::new(client.clone());
    progress(Progress::Downloading {
        what: Transfer::Content,
        count: plan.files.len(),
    });
    for (i, f) in plan.files.iter().enumerate() {
        let file = &f.version.file;
        let url = file.url.as_deref().expect("checked by check_file");
        // Named by position, never by the file name: no two staged files can share a name.
        let staged = staged_path(&staging, i);
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let bytes = tokio::select! {
            bytes = dl.get_with_retries(url, download_limit(file.size)) => bytes?,
            () = cancelled(cancel) => return Err(Error::Cancelled),
        };
        // Verified before it is ever written, let alone moved into place.
        verify(
            &bytes,
            file.sha1.as_deref(),
            file.sha512.as_deref(),
            &staged,
        )?;
        // Written synchronously: a cancel can never leave a write running behind our back.
        std::fs::write(&staged, &bytes)?;
    }
    progress(Progress::Downloaded {
        what: Transfer::Content,
    });

    let _lock = book::lock(paths, id)?;
    refuse_running(paths, id)?;
    let mut book = book::read(&dir, id)?;
    book.ensure_writable(id)?;
    let mods = match book::mods_dir(&dir)? {
        Some(m) => m,
        None => {
            std::fs::create_dir(dir.join(book::MODS_DIR))?;
            book::mods_dir(&dir)?.ok_or_else(|| Error::UnsafePath(book::MODS_DIR.into()))?
        }
    };
    for f in &plan.files {
        check_target(Some(&mods), &book, f.version.provider, f)?;
    }
    if companion {
        crate::companion::refuse_manual_copy(paths, id)?;
    }
    let mut added = Vec::new();
    for (i, f) in plan.files.iter().enumerate() {
        let v = &f.version;
        let name = v.file.file_name.clone();
        let old: Vec<BookEntry> = book
            .entries
            .iter()
            .filter(|e| e.same_project(v.provider, &v.project_id))
            .cloned()
            .collect();
        let old_paths = |e: &BookEntry| {
            [
                mods.join(&e.file_name),
                mods.join(disabled_name(&e.file_name)),
            ]
        };
        // The companion jar keeps the switched-off state of the one it replaces (as on disk).
        let enabled = !(companion
            && old.iter().any(|e| {
                plain_file(&mods.join(disabled_name(&e.file_name)))
                    && !taken(&mods.join(&e.file_name))
            }));
        let target = if enabled {
            mods.join(&name)
        } else {
            mods.join(disabled_name(&name))
        };
        // The same name as the old file: the old one leaves first.
        for e in old.iter().filter(|e| e.names(&name)) {
            for p in old_paths(e) {
                if plain_file(&p) {
                    trash_file(&p, trash)?;
                }
            }
        }
        if taken(&target) || taken(&mods.join(disabled_name(&name))) {
            return Err(Error::ContentFileExists { file: name });
        }
        crate::paths::replace_file(&staged_path(&staging, i), &target)?;
        let entry = BookEntry {
            provider: v.provider,
            project_id: v.project_id.clone(),
            version_id: v.id.clone(),
            title: f.title.clone(),
            file_name: name,
            sha1: v.file.sha1.clone(),
            sha512: v.file.sha512.clone(),
            enabled,
            explicit: f.explicit || old.iter().any(|e| e.explicit),
            installed_at: now,
            requires: f.requires.clone(),
            published: Some(v.published.clone()),
        };
        book.entries
            .retain(|e| !e.same_project(v.provider, &v.project_id));
        book.entries.push(entry.clone());
        book::write(&dir, id, &book)?;
        added.push(entry);
        // The new file is recorded first: if moving the old one out fails, it stays behind as a
        // file added by hand, never as a second entry of the project.
        for e in old.iter().filter(|e| !e.names(&f.version.file.file_name)) {
            for p in old_paths(e) {
                if plain_file(&p) {
                    trash_file(&p, trash)?;
                }
            }
        }
    }
    Ok(added)
}

/// Switches a mod on (`x.jar`) or off (`x.jar.disabled`) by renaming it, for book entries and
/// files added by hand alike, and records the state in the book. Already in the wanted state: only
/// the book is brought in line. Neither name there: `ContentNotFound`.
pub fn set_enabled(paths: &Paths, id: &str, file_name: &str, enabled: bool) -> Result<()> {
    let name = safe_file_name(file_name)?;
    let dir = instance_dir(paths, id)?;
    let _lock = book::lock(paths, id)?;
    refuse_running(paths, id)?;
    let mut book = book::read(&dir, id)?;
    book.ensure_writable(id)?;
    let not_found = || Error::ContentNotFound { file: name.clone() };
    let mods = book::mods_dir(&dir)?.ok_or_else(not_found)?;
    let (on, off) = (mods.join(&name), mods.join(disabled_name(&name)));
    let (from, to) = if enabled { (&off, &on) } else { (&on, &off) };
    if taken(from) {
        if !plain_file(from) {
            return Err(Error::UnsafePath(name.clone()));
        }
        if taken(to) {
            return Err(Error::ContentFileExists {
                file: to
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            });
        }
        std::fs::rename(from, to)?;
    } else if !plain_file(to) {
        return Err(not_found());
    }
    if let Some(e) = book.entries.iter_mut().find(|e| e.names(&name)) {
        if e.enabled != enabled {
            e.enabled = enabled;
            book::write(&dir, id, &book)?;
        }
    }
    Ok(())
}

/// Moves the chosen mods (by their enabled name, as `list` gives it) to `trash` and drops their
/// book entries. Only names that are in the book or are a `*.jar` / `*.jar.disabled` plain file in
/// `mods/` are accepted (`ContentNotFound` otherwise, before anything moves). Returns the remaining
/// book entries that require a removed project: a warning, not a block.
pub fn remove(
    paths: &Paths,
    id: &str,
    file_names: &[String],
    trash: &(dyn Fn(&Path) -> Result<()> + Sync),
) -> Result<Vec<BookEntry>> {
    let dir = instance_dir(paths, id)?;
    let _lock = book::lock(paths, id)?;
    refuse_running(paths, id)?;
    let mut book = book::read(&dir, id)?;
    book.ensure_writable(id)?;
    let mods = book::mods_dir(&dir)?;
    let mut chosen = Vec::new();
    for raw in file_names {
        let name = safe_file_name(raw)?;
        let files: Vec<PathBuf> = mods
            .iter()
            .flat_map(|m| [m.join(&name), m.join(disabled_name(&name))])
            .filter(|p| plain_file(p))
            .collect();
        if files.is_empty() && book.find(&name).is_none() {
            return Err(Error::ContentNotFound { file: name });
        }
        chosen.push((name, files));
    }
    let mut removed: Vec<BookEntry> = Vec::new();
    for (name, files) in chosen {
        for f in files {
            trash_file(&f, trash)?;
        }
        if let Some(pos) = book.entries.iter().position(|e| e.names(&name)) {
            removed.push(book.entries.remove(pos));
            book::write(&dir, id, &book)?;
        }
    }
    Ok(book
        .entries
        .iter()
        .filter(|e| {
            removed
                .iter()
                .any(|r| r.provider == e.provider && e.requires.contains(&r.project_id))
        })
        .cloned()
        .collect())
}

#[cfg(test)]
mod tests;
