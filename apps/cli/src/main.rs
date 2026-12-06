use clap::{Parser, Subcommand, ValueEnum};
use hengst_core::args::Account;
use hengst_core::auth::flow::launch_account;
#[cfg(windows)]
use hengst_core::auth::store::KeyringSecretStore;
#[cfg(not(windows))]
use hengst_core::auth::store::MemorySecretStore;
use hengst_core::auth::store::{load_accounts_file, AccountStore};
use hengst_core::auth::{client_id, unix_now, AuthEndpoints, MicrosoftAuth};
use hengst_core::content::curseforge::{curseforge_key, CurseForge};
use hengst_core::content::install::install;
use hengst_core::content::modrinth::Modrinth;
use hengst_core::content::ContentEndpoints;
use hengst_core::download::http_client;
use hengst_core::instances::load;
use hengst_core::launch::{
    ensure_launch_allowed, prepare_with_progress, resolve, run, Endpoints, LaunchOptions,
    Resolution, DEV_OFFLINE,
};
use hengst_core::loaders::{
    list_versions, pick_version, LoaderEndpoints, LoaderKind, LoaderRequest, LoaderVersion,
    ResolvedLoader,
};
use hengst_core::manifest::{fetch_manifest, VersionKind, MANIFEST_URL};
use hengst_core::paths::Paths;
use hengst_core::perf::apply::{
    record, resolve as resolve_profile, Prerelease, SkipReason, Skipped,
};
use hengst_core::perf::bench::Hud;
use hengst_core::perf::jvm::{GcMode, Priority};
use hengst_core::perf::memory::Memory;
use hengst_core::perf::profiles::{Catalog, ProfileId};
use hengst_core::process::CancelFlag;
use hengst_core::process::SystemRunner;
use hengst_core::progress::{Progress, Transfer};
use hengst_core::servers::{Address as ServerAddress, PingResult};
use std::io::BufRead;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Arc;

#[derive(Parser)]
#[command(
    name = "hengst",
    version,
    about = "Hengst Client: open-source Minecraft launcher"
)]
struct Cli {
    /// Data directory (default: %APPDATA%\HengstClient or HENGST_HOME)
    #[arg(long, global = true)]
    home: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// List available game versions
    Versions {
        #[arg(long, value_enum, default_value_t = KindFilter::Release)]
        kind: KindFilter,
        #[arg(long, default_value_t = 30)]
        limit: usize,
    },
    /// Download a version and start it
    Launch {
        /// Version id, or `latest` / `latest-snapshot`
        version: String,
        #[arg(long)]
        instance: Option<String>,
        /// Saved account to play with (default: the default account)
        #[arg(long, conflicts_with = "offline")]
        account: Option<String>,
        /// Offline development account with this name (needs a dev-offline build to start)
        #[arg(long, value_name = "NAME")]
        offline: Option<String>,
        #[arg(long)]
        java: Option<PathBuf>,
        /// Memory for the game: auto (from the installed RAM and the instance's enabled mods) or
        /// a number of MB from 512 to 65536
        #[arg(long, default_value = "auto", value_parser = Memory::from_str)]
        memory: Memory,
        /// Garbage collector flags: auto (tuned G1), g1, zgc (needs a managed Java 21 or newer)
        /// or none
        #[arg(long, default_value = "auto", value_parser = GcMode::from_str)]
        gc: GcMode,
        /// Process priority of the game: normal or above-normal
        #[arg(long, default_value = "normal", value_parser = Priority::from_str)]
        priority: Priority,
        /// Mod loader: fabric, quilt, legacy-fabric, neoforge or forge (case-insensitive)
        #[arg(long, value_parser = LoaderKind::from_str)]
        loader: Option<LoaderKind>,
        /// Loader version (default: the newest stable one)
        #[arg(long, requires = "loader")]
        loader_version: Option<String>,
        /// Download everything and print the command line instead of starting (Forge and
        /// NeoForge also run the installer's processors)
        #[arg(long)]
        dry_run: bool,
        /// Only resolve the game version and the loader build and print them as one JSON line,
        /// e.g. {"game":"1.21.11","loader":{"kind":"fabric","version":"0.17.3","stable":true}}
        /// ("loader":null without --loader). Fetches only the version manifest and the loader's
        /// version list: no downloads, no account, no Java. Exit code 0; 1 on errors, 2 on invalid arguments.
        #[arg(long, conflicts_with_all = ["account", "offline", "java", "memory", "gc", "priority", "instance", "dry_run", "join"])]
        resolve_only: bool,
        /// Join this server right after the start (host, host:port or [IPv6]:port). A favorite
        /// is also added to the instance's server list.
        #[arg(long, value_name = "HOST[:PORT]", value_parser = ServerAddress::from_str)]
        join: Option<ServerAddress>,
    },
    /// List loader versions for a game version, newest first
    Loaders {
        /// Loader: fabric, quilt, legacy-fabric, neoforge or forge (case-insensitive)
        #[arg(value_parser = LoaderKind::from_str)]
        loader: LoaderKind,
        /// Game version id, or `latest` / `latest-snapshot`
        version: String,
        /// Maximum number of versions to list
        #[arg(long, default_value_t = 20, value_parser = clap::value_parser!(u64).range(1..))]
        limit: u64,
    },
    /// Sign in with a Microsoft account and save it
    Login,
    /// List saved accounts, or change the default
    Accounts {
        #[command(subcommand)]
        action: Option<AccountsCmd>,
    },
    /// Remove a saved account (only deletes the locally stored tokens)
    Logout {
        /// Account name or UUID
        name: String,
    },
    /// Performance profiles: list them, or install one into an instance
    Profile {
        #[command(subcommand)]
        action: ProfileCmd,
    },
    /// Measure frame rates per performance profile with the companion mod's bench mode. Uses
    /// benchmark instances of its own ("Benchmark <game> <profile>"), never another instance.
    Bench {
        /// 1.21.11 or 26.3 (fabric), 1.8.9 (legacy-fabric)
        #[arg(long)]
        game: String,
        #[arg(long, value_parser = LoaderKind::from_str)]
        loader: LoaderKind,
        /// Comma-separated: vanilla, balanced, max-fps
        #[arg(long, value_delimiter = ',', default_value = "vanilla,balanced,max-fps", value_parser = ProfileId::from_str)]
        profiles: Vec<ProfileId>,
        /// Counted runs per profile and HUD case
        #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u32).range(1..=20))]
        runs: u32,
        /// Comma-separated HUD cases the mod draws while measuring: off, default, all
        #[arg(long, value_delimiter = ',', default_value = "off", value_parser = Hud::from_str)]
        hud: Vec<Hud>,
        /// A locally built companion mod jar (`hengst-mod-<version>+<game>.jar`). Without it the
        /// run installs the jar this build ships (and prints its SHA-512)
        #[arg(long)]
        mod_jar: Option<PathBuf>,
        /// Garbage collector flags: auto, g1, zgc or none
        #[arg(long, default_value = "auto", value_parser = GcMode::from_str)]
        gc: GcMode,
        /// Offline development account with this name (needs a dev-offline build)
        #[arg(long, value_name = "NAME")]
        offline: Option<String>,
    },
    /// The Hengst mod (HUD and in-game features) as this build ships it
    Companion {
        #[command(subcommand)]
        action: CompanionCmd,
    },
    /// Instance backups: create, list, restore or delete them
    Backup {
        #[command(subcommand)]
        action: BackupCmd,
    },
    /// Explain why an instance crashed, from its newest crash report, log and JVM crash file
    Crash {
        /// Instance id (its folder name)
        instance: String,
    },
    /// Import an instance from Prism Launcher, MultiMC, the CurseForge app, the official
    /// launcher or a plain game folder. Files are copied; the source is never changed.
    Import(ImportArgs),
    /// Server lists: the launcher's favorites, or an instance's own list (servers.dat)
    Server {
        #[command(subcommand)]
        action: ServerCmd,
    },
    /// Skin of a saved account. Not yet checked against the real service: tested against mocked
    /// answers only, because the launcher's sign-in still awaits approval.
    Skin {
        #[command(subcommand)]
        action: SkinCmd,
    },
    /// Capes of a saved account. Not yet checked against the real service: tested against mocked
    /// answers only, because the launcher's sign-in still awaits approval.
    Cape {
        #[command(subcommand)]
        action: CapeCmd,
    },
}

#[derive(Subcommand)]
enum SkinCmd {
    /// Show the active skin and the capes of the account
    Show {
        /// Saved account (default: the default account)
        #[arg(long)]
        account: Option<String>,
    },
    /// Upload a skin: a PNG of 64 x 64 or 64 x 32 pixels, at most 24 KiB
    Set {
        file: PathBuf,
        /// Slim arms (default: classic)
        #[arg(long)]
        slim: bool,
        /// Saved account (default: the default account)
        #[arg(long)]
        account: Option<String>,
    },
    /// Go back to the default skin
    Reset {
        /// Saved account (default: the default account)
        #[arg(long)]
        account: Option<String>,
    },
}

#[derive(Subcommand)]
enum CapeCmd {
    /// List the capes of the account
    List {
        /// Saved account (default: the default account)
        #[arg(long)]
        account: Option<String>,
    },
    /// Show a cape (its id as `cape list` shows it)
    Use {
        id: String,
        /// Saved account (default: the default account)
        #[arg(long)]
        account: Option<String>,
    },
    /// Hide the cape
    Hide {
        /// Saved account (default: the default account)
        #[arg(long)]
        account: Option<String>,
    },
}

#[derive(Subcommand)]
enum ServerCmd {
    /// List the favorites, or with --instance the servers of an instance
    List {
        /// Instance id (its folder name); without it the launcher's favorites
        #[arg(long)]
        instance: Option<String>,
    },
    /// Add a server to the favorites, or with --instance to an instance's list
    Add {
        /// host, host:port or [IPv6]:port
        #[arg(value_parser = ServerAddress::from_str)]
        address: ServerAddress,
        /// Name shown in the list (default: the address)
        #[arg(long)]
        name: Option<String>,
        /// Instance id (its folder name); without it the launcher's favorites
        #[arg(long)]
        instance: Option<String>,
    },
    /// Remove a server from the favorites, or with --instance from an instance's list
    Remove {
        /// host, host:port or [IPv6]:port
        #[arg(value_parser = ServerAddress::from_str)]
        address: ServerAddress,
        /// Instance id (its folder name); without it the launcher's favorites
        #[arg(long)]
        instance: Option<String>,
    },
    /// Ask a server for its status (version, players, message), with a 5 s limit each for
    /// connecting and answering
    Ping {
        /// host, host:port or [IPv6]:port
        #[arg(value_parser = ServerAddress::from_str)]
        address: ServerAddress,
    },
}

#[derive(clap::Args)]
struct ImportArgs {
    /// The instance folder (Prism, MultiMC, CurseForge), the official launcher's folder or a
    /// game folder
    dir: PathBuf,
    /// Format of the folder (auto: by its files)
    #[arg(long, value_enum, default_value_t = ImportFormat::Auto)]
    format: ImportFormat,
    /// Profile id of the official launcher; without it the profiles are listed
    #[arg(long)]
    profile: Option<String>,
    /// Game version of a plain game folder
    #[arg(long)]
    game: Option<String>,
    /// Mod loader of a plain game folder: fabric, quilt, legacy-fabric, neoforge or forge
    #[arg(long, value_parser = LoaderKind::from_str)]
    loader: Option<LoaderKind>,
    /// Loader version of a plain game folder
    #[arg(long, requires = "loader")]
    loader_version: Option<String>,
    /// Import without asking
    #[arg(long)]
    yes: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum ImportFormat {
    Auto,
    Prism,
    Curseforge,
    Official,
    Folder,
}

#[derive(Subcommand)]
enum BackupCmd {
    /// Back up an instance (its whole folder; links are not followed)
    Create {
        /// Instance id (its folder name)
        instance: String,
    },
    /// List the backups of an instance, newest first
    List {
        /// Instance id (its folder name)
        instance: String,
    },
    /// Replace an instance with one of its backups. Its current state is deleted. A backup from a
    /// foreign source contains its mods, and so foreign code: restore only backups you trust.
    Restore {
        /// Instance id (its folder name)
        instance: String,
        /// Backup name as `backup list` shows it
        name: String,
        /// Restore without asking
        #[arg(long)]
        yes: bool,
        /// Restore a backup of an earlier instance with the same id (one that was deleted and
        /// made again); `backup list` marks these
        #[arg(long)]
        other_instance: bool,
    },
    /// Delete a backup
    Delete {
        /// Instance id (its folder name)
        instance: String,
        /// Backup name as `backup list` shows it
        name: String,
        /// Delete without asking
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
enum CompanionCmd {
    /// Show whether the Hengst mod is available, installed or has an update
    Status {
        /// Instance id (its folder name)
        instance: String,
    },
    /// Install the Hengst mod (and the API mod it needs) or update it
    Add {
        /// Instance id (its folder name)
        instance: String,
        /// Install without asking
        #[arg(long)]
        yes: bool,
    },
    /// Remove the Hengst mod (the file is deleted; the API mod stays)
    Remove {
        /// Instance id (its folder name)
        instance: String,
    },
    /// Release tooling: print the manifest (data/companion-mod.json) for the three built jars
    #[command(hide = true)]
    Manifest {
        /// Folder with exactly the three jars `hengst-mod-<version>+<game>.jar` (mod/dist)
        #[arg(long)]
        dist: PathBuf,
        /// The mod version the jars were built as (x.y.z)
        #[arg(long)]
        version: String,
    },
}

#[derive(Subcommand)]
enum ProfileCmd {
    /// Show which mods each profile has for an instance, and the profile last applied
    List {
        /// Instance id (its folder name)
        instance: String,
    },
    /// Install the mods of a profile into an instance. Only adds: installed mods stay as they are.
    Apply {
        /// Instance id (its folder name)
        instance: String,
        /// vanilla, balanced or max-fps
        #[arg(value_parser = ProfileId::from_str)]
        profile: ProfileId,
        /// Install without asking
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
enum AccountsCmd {
    /// Make an account the default
    Use {
        /// Account name or UUID
        name: String,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum KindFilter {
    Release,
    Snapshot,
    OldBeta,
    OldAlpha,
    All,
}

impl KindFilter {
    fn matches(self, kind: VersionKind) -> bool {
        match self {
            KindFilter::All => true,
            KindFilter::Release => kind == VersionKind::Release,
            KindFilter::Snapshot => kind == VersionKind::Snapshot,
            KindFilter::OldBeta => kind == VersionKind::OldBeta,
            KindFilter::OldAlpha => kind == VersionKind::OldAlpha,
        }
    }
}

/// Whether the unstable-fallback note can apply at all (no explicit version, unstable pick).
fn note_applies(requested: Option<&str>, resolved: &ResolvedLoader) -> bool {
    requested.is_none() && !resolved.version.stable
}

/// Warns when the default pick had to fall back to a non-stable loader build.
fn unstable_note(requested: Option<&str>, resolved: &ResolvedLoader, game: &str) -> Option<String> {
    if !note_applies(requested, resolved) {
        return None;
    }
    Some(format!(
        "note: no stable {} release for Minecraft {game}, using {}",
        resolved.kind, resolved.version.id
    ))
}

/// The stderr notes about a picked loader build: the saved list was used because the service is
/// unreachable, then the unstable fallback (only with the game id; `None` skips it).
fn loader_notes(
    requested: Option<&str>,
    resolved: &ResolvedLoader,
    from_cache: bool,
    game: Option<&str>,
) -> Vec<String> {
    let mut notes = Vec::new();
    if from_cache {
        notes.push(format!(
            "note: the {} version service is unreachable; picked {} from the last saved list",
            resolved.kind, resolved.version.id
        ));
    }
    if let Some(note) = game.and_then(|game| unstable_note(requested, resolved, game)) {
        notes.push(note);
    }
    notes.iter().map(|n| printable(n)).collect()
}

/// Text from a server (or a file) for the terminal: every control character (C0, DEL, C1)
/// becomes U+FFFD, so a version id or an error text cannot move the cursor, change the window
/// title or recolour the terminal. Bidi controls (embeddings, overrides, isolates and the marks
/// LRM, RLM, ALM) are dropped, so the text cannot be shown reordered.
fn printable(text: &str) -> String {
    text.chars()
        .filter(|c| {
            !matches!(
                c,
                '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}' | '\u{061C}'
            )
        })
        .map(|c| if c.is_control() { '\u{fffd}' } else { c })
        .collect()
}

/// The stdout lines of `launch --dry-run`: the Java path, then every (already redacted) argument
/// indented, each `printable`.
fn dry_run_lines(java: &std::path::Path, args: &[String]) -> Vec<String> {
    std::iter::once(printable(&java.display().to_string()))
        .chain(args.iter().map(|arg| format!("  {}", printable(arg))))
        .collect()
}

/// What a failed command prints: the error and its causes, each made `printable` (error texts
/// embed remote ids, e.g. `UnsafePath`).
fn error_text(e: &anyhow::Error) -> String {
    let mut text = format!("Error: {}", printable(&e.to_string()));
    let causes: Vec<String> = e
        .chain()
        .skip(1)
        .map(|c| printable(&c.to_string()))
        .collect();
    if !causes.is_empty() {
        text.push_str("\n\nCaused by:");
        for (i, cause) in causes.iter().enumerate() {
            text.push_str(&format!("\n    {i}: {cause}"));
        }
    }
    text
}

/// One line per loader version (at most `limit`), the default marked.
fn loader_lines(versions: &[LoaderVersion], limit: usize, default_id: &str) -> Vec<String> {
    versions
        .iter()
        .take(limit)
        .map(|v| {
            let stable = if v.stable { "stable" } else { "unstable" };
            let marker = if v.id == default_id { " (default)" } else { "" };
            printable(&format!("{:<24} {stable}{marker}", v.id))
        })
        .collect()
}

/// The stdout line of `launch --resolve-only`: one JSON object, keys in this order.
fn resolution_line(r: &Resolution) -> String {
    let text = |s: &str| serde_json::Value::from(s).to_string();
    let loader = match &r.loader {
        Some(l) => format!(
            r#"{{"kind":{},"version":{},"stable":{}}}"#,
            text(l.kind.slug()),
            text(&l.version.id),
            l.version.stable
        ),
        None => "null".to_string(),
    };
    format!(r#"{{"game":{},"loader":{loader}}}"#, text(&r.game))
}

/// Maps `latest` / `latest-snapshot` to a game version id; other ids pass through.
async fn resolve_game(paths: &Paths, version: &str) -> anyhow::Result<String> {
    let manifest = fetch_manifest(&http_client(), paths, MANIFEST_URL).await?;
    Ok(manifest
        .find(version)
        .map(|v| v.id.clone())
        .unwrap_or_else(|| version.to_string()))
}

#[cfg(windows)]
fn open_store(paths: &Paths) -> anyhow::Result<AccountStore<KeyringSecretStore>> {
    Ok(AccountStore::new(
        paths.accounts_file(),
        KeyringSecretStore::new()?,
    ))
}

#[cfg(not(windows))]
fn open_store(_paths: &Paths) -> anyhow::Result<AccountStore<MemorySecretStore>> {
    anyhow::bail!("account storage is only implemented on Windows")
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    match cli_main(cli).await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}", error_text(&e));
            std::process::ExitCode::FAILURE
        }
    }
}

async fn cli_main(cli: Cli) -> anyhow::Result<()> {
    let paths = Paths::new(cli.home.unwrap_or_else(Paths::default_root));
    match cli.cmd {
        Cmd::Versions { kind, limit } => {
            let manifest = fetch_manifest(&http_client(), &paths, MANIFEST_URL).await?;
            for v in manifest
                .versions
                .iter()
                .filter(|v| kind.matches(v.kind))
                .take(limit)
            {
                println!("{}", printable(&format!("{:<28} {:?}", v.id, v.kind)));
            }
        }
        Cmd::Launch {
            version,
            instance,
            account,
            offline,
            java,
            memory,
            gc,
            priority,
            loader,
            loader_version,
            dry_run,
            resolve_only,
            join,
        } => {
            let request = loader.map(|kind| LoaderRequest {
                kind,
                version: loader_version.clone(),
            });
            if resolve_only {
                let r = resolve(&paths, &version, request.as_ref(), &Endpoints::default()).await?;
                if let Some(resolved) = r.loader.as_ref() {
                    let (requested, cached) = (loader_version.as_deref(), r.loader_list_from_cache);
                    for note in loader_notes(requested, resolved, cached, Some(&r.game)) {
                        eprintln!("{note}");
                    }
                }
                println!("{}", resolution_line(&r));
                return Ok(());
            }
            let account = match offline {
                Some(name) => Account::offline(&name),
                None => {
                    let store = open_store(&paths)?;
                    let auth = client_id()
                        .ok()
                        .map(|id| MicrosoftAuth::new(id, AuthEndpoints::default()));
                    launch_account(&store, auth.as_ref(), account.as_deref(), unix_now()).await?
                }
            };
            if !dry_run {
                ensure_launch_allowed(account.kind(), DEV_OFFLINE)?;
            }
            // Before any download: a version that cannot join is refused right away.
            let join_args = match &join {
                Some(address) => Some(hengst_core::servers::join_args(
                    &resolve_game(&paths, &version).await?,
                    address,
                )?),
                None => None,
            };
            let opts = LaunchOptions {
                version,
                instance,
                account,
                java,
                memory,
                loader: request,
                gc,
                priority,
            };
            let sink = Arc::new(|event: Progress| {
                if let Some(line) = progress_line(&event) {
                    eprintln!("{}", printable(&line));
                }
            });
            let mut prepared = prepare_with_progress(
                &paths,
                &opts,
                &Endpoints::default(),
                Arc::new(SystemRunner),
                sink,
            )
            .await?;
            if let Some(resolved) = prepared.loader.as_ref() {
                let requested = loader_version.as_deref();
                // The unstable note is cosmetic: a failed lookup skips it silently.
                let game = if note_applies(requested, resolved) {
                    resolve_game(&paths, &opts.version).await.ok()
                } else {
                    None
                };
                let cached = prepared.loader_list_from_cache;
                for note in loader_notes(requested, resolved, cached, game.as_deref()) {
                    eprintln!("{note}");
                }
            }
            if let (Some(address), Some(extra)) = (&join, join_args) {
                prepared.args.extend(extra);
                if !dry_run {
                    let id = prepared.instance().to_string();
                    match hengst_core::servers::remember_join(&paths, &id, address) {
                        Ok(true) => eprintln!(
                            "{}",
                            printable(&format!("Added {address} to the server list of {id}"))
                        ),
                        Ok(false) => {}
                        Err(e) => eprintln!(
                            "{}",
                            printable(&format!(
                                "note: the server list of {id} was not changed: {e}"
                            ))
                        ),
                    }
                }
            }
            if dry_run {
                for line in dry_run_lines(&prepared.java, &prepared.redacted_args()) {
                    println!("{line}");
                }
                return Ok(());
            }
            let code = run(&prepared).await?;
            std::process::exit(code);
        }
        Cmd::Loaders {
            loader,
            version,
            limit,
        } => {
            let game = resolve_game(&paths, &version).await?;
            let versions =
                list_versions(&http_client(), &LoaderEndpoints::default(), loader, &game).await?;
            let default = pick_version(&versions, None, loader, &game)?;
            for line in loader_lines(&versions, limit as usize, &default.id) {
                println!("{line}");
            }
        }
        Cmd::Login => {
            let auth = MicrosoftAuth::new(client_id()?, AuthEndpoints::default());
            let store = open_store(&paths)?;
            let first = store.load()?.accounts.is_empty();
            let code = auth.start_device_login().await?;
            println!(
                "To sign in, open {} and enter the code {}",
                printable(&code.verification_uri),
                printable(&code.user_code)
            );
            println!("Waiting for sign-in...");
            let tokens = auth.poll_device_login(&code).await?;
            let session = auth.complete_login(tokens, unix_now()).await?;
            let saved = store.save_session(&session)?;
            let suffix = if first { " (default account)" } else { "" };
            println!("Signed in as {}{suffix}", printable(&saved.name));
        }
        Cmd::Accounts { action: None } => {
            let file = load_accounts_file(&paths.accounts_file())?;
            if file.accounts.is_empty() {
                println!("No accounts. Run \"hengst login\" to add one.");
            }
            for a in &file.accounts {
                let marker = if file.default.as_deref() == Some(a.uuid.as_str()) {
                    '*'
                } else {
                    ' '
                };
                println!(
                    "{}",
                    printable(&format!("{marker} {:<16} {}", a.name, a.uuid))
                );
            }
        }
        Cmd::Accounts {
            action: Some(AccountsCmd::Use { name }),
        } => {
            let a = open_store(&paths)?.set_default(&name)?;
            println!("{} is now the default account", printable(&a.name));
        }
        Cmd::Logout { name } => {
            let a = open_store(&paths)?.remove(&name)?;
            println!("Removed {}", printable(&a.name));
        }
        Cmd::Profile {
            action: ProfileCmd::List { instance },
        } => profile_list(&paths, &instance).await?,
        Cmd::Profile {
            action:
                ProfileCmd::Apply {
                    instance,
                    profile,
                    yes,
                },
        } => profile_apply(&paths, &instance, profile, yes).await?,
        Cmd::Bench {
            game,
            loader,
            profiles,
            runs,
            hud,
            mod_jar,
            gc,
            offline,
        } => {
            // Before any account or network work.
            hengst_core::perf::bench::check_supported(&game, loader)?;
            if mod_jar.is_none() {
                hengst_core::perf::bench::shipped_jar_entry(
                    hengst_core::companion::Manifest::shipped()?,
                    &game,
                    loader,
                )?;
            }
            let account = match offline {
                Some(name) => Account::offline(&name),
                None => {
                    let store = open_store(&paths)?;
                    let auth = client_id()
                        .ok()
                        .map(|id| MicrosoftAuth::new(id, AuthEndpoints::default()));
                    launch_account(&store, auth.as_ref(), None, unix_now()).await?
                }
            };
            ensure_launch_allowed(account.kind(), DEV_OFFLINE)?;
            let mut profiles_seen = Vec::new();
            for p in profiles {
                if !profiles_seen.contains(&p) {
                    profiles_seen.push(p);
                }
            }
            let mut huds = Vec::new();
            for h in hud {
                if !huds.contains(&h) {
                    huds.push(h);
                }
            }
            bench_cmd(
                &paths,
                &game,
                loader,
                &profiles_seen,
                &huds,
                runs,
                mod_jar.as_deref(),
                gc,
                account,
            )
            .await?
        }
        Cmd::Companion {
            action: CompanionCmd::Status { instance },
        } => {
            let status = hengst_core::companion::status(
                &paths,
                &instance,
                hengst_core::companion::Manifest::shipped()?,
            )?;
            println!(
                "{}",
                printable(&format!(
                    "Hengst mod in {instance}: {}",
                    companion_status_line(&status)
                ))
            );
        }
        Cmd::Companion {
            action: CompanionCmd::Add { instance, yes },
        } => companion_add(&paths, &instance, yes).await?,
        Cmd::Companion {
            action: CompanionCmd::Remove { instance },
        } => {
            let known = shipped_jar_hashes(&paths, &instance)?;
            hengst_core::companion::remove(&paths, &instance, &|p| {
                delete_companion_jar(p, &known)
            })?;
            println!(
                "{}",
                printable(&format!("Removed the Hengst mod from {instance}"))
            );
        }
        Cmd::Companion {
            action: CompanionCmd::Manifest { dist, version },
        } => println!("{}", release_manifest(&dist, &version)?),
        Cmd::Backup { action } => {
            for line in backup_cmd(&paths, action, &mut std::io::stdin().lock())? {
                println!("{}", printable(&line));
            }
        }
        Cmd::Crash { instance } => {
            for line in crash_cmd(&paths, &instance)? {
                println!("{}", printable(&line));
            }
        }
        Cmd::Import(args) => {
            for line in import_cmd(&paths, args, &mut std::io::stdin().lock())? {
                println!("{}", printable(&line));
            }
        }
        Cmd::Server { action } => {
            for line in server_cmd(&paths, action).await? {
                println!("{}", printable(&line));
            }
        }
        Cmd::Skin { action } => {
            for line in skin_cmd(&paths, action).await? {
                println!("{}", printable(&line));
            }
        }
        Cmd::Cape { action } => {
            for line in cape_cmd(&paths, action).await? {
                println!("{}", printable(&line));
            }
        }
    }
    Ok(())
}

/// `hengst skin ...`: the lines to print. A skin file is checked before any account or request.
async fn skin_cmd(paths: &Paths, action: SkinCmd) -> anyhow::Result<Vec<String>> {
    use hengst_core::auth::skins::{SkinFile, Variant};
    Ok(match action {
        SkinCmd::Show { account } => {
            let (account, skins) = skin_client(paths, account.as_deref()).await?;
            profile_lines(&skins.profile(&account).await?)
        }
        SkinCmd::Set {
            file,
            slim,
            account,
        } => {
            let skin = SkinFile::read(&file)?;
            let variant = if slim {
                Variant::Slim
            } else {
                Variant::Classic
            };
            let (account, skins) = skin_client(paths, account.as_deref()).await?;
            let p = skins.upload(&account, &skin, variant).await?;
            let mut lines = vec![format!("Skin of {} changed ({})", p.name, variant.as_str())];
            lines.extend(profile_lines(&p));
            lines
        }
        SkinCmd::Reset { account } => {
            let (account, skins) = skin_client(paths, account.as_deref()).await?;
            let p = skins.reset(&account).await?;
            vec![format!("Skin of {} reset to the default", p.name)]
        }
    })
}

/// `hengst cape ...`: the lines to print.
async fn cape_cmd(paths: &Paths, action: CapeCmd) -> anyhow::Result<Vec<String>> {
    Ok(match action {
        CapeCmd::List { account } => {
            let (account, skins) = skin_client(paths, account.as_deref()).await?;
            cape_lines(&skins.profile(&account).await?)
        }
        CapeCmd::Use { id, account } => {
            let (account, skins) = skin_client(paths, account.as_deref()).await?;
            let p = skins.show_cape(&account, &id).await?;
            vec![format!("{} now shows cape {id}", p.name)]
        }
        CapeCmd::Hide { account } => {
            let (account, skins) = skin_client(paths, account.as_deref()).await?;
            let p = skins.hide_cape(&account).await?;
            vec![format!("{} shows no cape", p.name)]
        }
    })
}

/// The saved account (renewed like for a start) and the profile client of the real service.
async fn skin_client(
    paths: &Paths,
    selector: Option<&str>,
) -> anyhow::Result<(Account, hengst_core::auth::skins::Skins)> {
    let store = open_store(paths)?;
    let auth = client_id()
        .ok()
        .map(|id| MicrosoftAuth::new(id, AuthEndpoints::default()));
    let account = launch_account(&store, auth.as_ref(), selector, unix_now()).await?;
    let skins = hengst_core::auth::skins::Skins::new(AuthEndpoints::default().minecraft);
    Ok((account, skins))
}

fn cape_lines(p: &hengst_core::auth::skins::SkinProfile) -> Vec<String> {
    if p.capes.is_empty() {
        return vec!["none".to_string()];
    }
    p.capes
        .iter()
        .map(|c| {
            let shown = if c.active { "  (shown)" } else { "" };
            format!("{}  {}{shown}", c.id, c.alias.as_deref().unwrap_or("-"))
        })
        .collect()
}

/// The account, the active skin and the capes, as plain text.
fn profile_lines(p: &hengst_core::auth::skins::SkinProfile) -> Vec<String> {
    let mut lines = vec![format!("Account: {} ({})", p.name, p.id)];
    lines.push(match p.skins.iter().find(|s| s.active) {
        Some(s) => format!(
            "Skin: {} ({}){}",
            s.id,
            s.variant.as_str(),
            s.url
                .as_deref()
                .map(|u| format!(" {u}"))
                .unwrap_or_default()
        ),
        None => "Skin: default".to_string(),
    });
    lines.extend(cape_lines(p).into_iter().map(|l| format!("Cape: {l}")));
    lines
}

/// `hengst server ...`: the lines to print.
async fn server_cmd(paths: &Paths, action: ServerCmd) -> anyhow::Result<Vec<String>> {
    use hengst_core::servers;
    let place = |instance: &Option<String>| match instance {
        Some(id) => format!("the server list of {id}"),
        None => "the favorites".to_string(),
    };
    Ok(match action {
        ServerCmd::List { instance } => {
            let all = match &instance {
                Some(id) => servers::list(paths, id)?,
                None => servers::favorites(paths)?,
            };
            if all.is_empty() {
                return Ok(vec![match &instance {
                    Some(id) => format!("No servers in {id}."),
                    None => "No favorites.".to_string(),
                }]);
            }
            all.iter()
                .map(|s| {
                    let hidden = if s.hidden { "  (hidden)" } else { "" };
                    format!("{:<32} {}{hidden}", s.name, s.address)
                })
                .collect()
        }
        ServerCmd::Add {
            address,
            name,
            instance,
        } => {
            let name = name.unwrap_or_else(|| address.to_string());
            let s = match &instance {
                Some(id) => servers::add(paths, id, &name, &address)?,
                None => servers::add_favorite(paths, &name, &address)?,
            };
            vec![format!(
                "Added {} ({}) to {}",
                s.name,
                s.address,
                place(&instance)
            )]
        }
        ServerCmd::Remove { address, instance } => {
            let s = match &instance {
                Some(id) => servers::remove(paths, id, &address)?,
                None => servers::remove_favorite(paths, &address)?,
            };
            vec![format!(
                "Removed {} ({}) from {}",
                s.name,
                s.address,
                place(&instance)
            )]
        }
        ServerCmd::Ping { address } => ping_lines(&address, &servers::ping(&address).await?),
    })
}

/// What `hengst server ping` prints for an answer (already plain text from the core).
fn ping_lines(address: &ServerAddress, r: &PingResult) -> Vec<String> {
    let old = if r.legacy {
        " (old protocol, 1.6 or older)"
    } else {
        ""
    };
    let mut lines = vec![format!("{address} answered in {} ms{old}", r.latency_ms)];
    if let Some(v) = &r.version {
        lines.push(format!("Version: {v}"));
    }
    if let (Some(online), Some(max)) = (r.online, r.max) {
        let names = if r.players.is_empty() {
            String::new()
        } else {
            format!(" ({})", r.players.join(", "))
        };
        lines.push(format!("Players: {online} of {max}{names}"));
    }
    lines.extend(r.motd.iter().map(|l| format!("  {l}")));
    lines
}

/// `hengst import ...`: the lines to print. Asks on stderr and reads the answer from `input`
/// unless `--yes` is given.
fn import_cmd(
    paths: &Paths,
    args: ImportArgs,
    input: &mut impl BufRead,
) -> anyhow::Result<Vec<String>> {
    use hengst_core::import::{self, Dropped, Format, SkipReason, Source};
    /// Skipped paths printed one by one; the rest only counted.
    const SHOWN: usize = 20;
    let dir = args.dir;
    let format = match args.format {
        ImportFormat::Auto => match import::detect(&dir) {
            Some(f) => f,
            None if args.game.is_some() => Format::Folder,
            None => anyhow::bail!(
                "{} is no instance folder the launcher knows; for a plain game folder add --game <version>",
                dir.display()
            ),
        },
        ImportFormat::Prism => Format::Prism,
        ImportFormat::Curseforge => Format::CurseForge,
        ImportFormat::Official => Format::Official,
        ImportFormat::Folder => Format::Folder,
    };
    let source = match format {
        Format::Prism => Source::Prism(dir),
        Format::CurseForge => Source::CurseForge(dir),
        Format::Official => match args.profile {
            Some(profile) => Source::Official { dir, profile },
            None => {
                let mut lines = vec![format!("Profiles of the launcher in {}:", dir.display())];
                for p in import::official_profiles(&dir)? {
                    lines.push(format!(
                        "  {:<24} {}  {}",
                        p.id,
                        p.name,
                        p.version.unwrap_or_default()
                    ));
                }
                lines.push("Choose one with --profile <id>.".into());
                return Ok(lines);
            }
        },
        Format::Folder => Source::Folder {
            dir,
            game: args
                .game
                .ok_or_else(|| anyhow::anyhow!("a plain game folder needs --game <version>"))?,
            loader: args
                .loader
                .map(|kind| hengst_core::instances::InstanceLoader {
                    kind,
                    version: args.loader_version,
                }),
        },
    };
    let preview = import::preview(paths, &source)?;
    let loader = preview.loader.as_ref().map_or(String::new(), |l| {
        format!(" {} {}", l.kind, l.version.as_deref().unwrap_or(""))
    });
    let mut lines = vec![format!(
        "Import {} ({}{}) from {}: {} files, {}",
        preview.name,
        preview.game,
        loader.trim_end(),
        preview.game_dir.display(),
        grouped(preview.files as usize),
        megabytes(preview.bytes)
    )];
    if let Some(mb) = preview.memory_mb {
        lines.push(format!("Memory: {mb} MB"));
    }
    for d in &preview.dropped {
        lines.push(
            match d {
                Dropped::JvmArgs => "Not taken over: JVM arguments",
                Dropped::JavaPath => "Not taken over: Java path",
                Dropped::Memory => "Not taken over: memory setting outside 512 to 65536 MB",
            }
            .into(),
        );
    }
    for s in preview.skipped.iter().take(SHOWN) {
        let why = match s.reason {
            SkipReason::Link => "link",
            SkipReason::Excluded => "launcher, account or log file",
            SkipReason::Unsafe => "unsafe name",
            SkipReason::Special => "not a file",
        };
        lines.push(format!("  skipped {} ({why})", s.path));
    }
    if preview.skipped.len() > SHOWN {
        lines.push(format!(
            "  and {} more skipped",
            preview.skipped.len() - SHOWN
        ));
    }
    // The preview (path and size) is shown before anything is copied, also with --yes.
    for line in &lines {
        eprintln!("{}", printable(line));
    }
    if !args.yes {
        eprint!("Import? [y/N] ");
        if !confirmed(input) {
            lines.push("Nothing imported.".into());
            return Ok(lines);
        }
    }
    let inst = import::import(
        paths,
        &source,
        &preview,
        &|dir| Ok(std::fs::remove_dir_all(dir)?),
        &CancelFlag::new(),
        unix_now(),
    )?;
    lines.push(format!("Imported as {}", inst.id));
    Ok(lines)
}

/// `hengst crash <instance>`: the lines to print.
fn crash_cmd(paths: &Paths, instance: &str) -> anyhow::Result<Vec<String>> {
    use hengst_core::crash::{analyze, Cause};
    let report = analyze(paths, instance, &[])?;
    if report.sources.is_empty() {
        return Ok(vec![format!(
            "No crash report or log found for {instance}."
        )]);
    }
    let names: Vec<&str> = report.sources.iter().map(|s| s.name.as_str()).collect();
    let mut lines = vec![format!("Read: {}", names.join(", "))];
    if report.findings.is_empty() {
        lines.push("No known cause found.".into());
    }
    for f in &report.findings {
        let title = match &f.cause {
            Cause::WrongJava { .. } => "Wrong Java version".to_string(),
            Cause::MissingDependency { .. } => "Missing mod".to_string(),
            Cause::IncompatibleMods { .. } => "Incompatible mods".to_string(),
            Cause::DuplicateMod { .. } => "Mod installed twice".to_string(),
            Cause::MixinConflict { .. } => "Mod conflict".to_string(),
            Cause::OutOfMemory => "Out of memory".to_string(),
            Cause::GraphicsDriver => "Graphics driver".to_string(),
            Cause::JvmCrash => "Java crashed".to_string(),
            Cause::Unknown {
                description: Some(d),
            } => format!("Unknown cause: {d}"),
            Cause::Unknown { description: None } => "Unknown cause".to_string(),
        };
        lines.push(title);
        lines.push(format!("  {}", f.cause.hint()));
        if let Some(e) = &f.evidence {
            lines.push(format!("  Seen: {e}"));
        }
    }
    Ok(lines)
}

/// `hengst backup ...`: the lines to print. Restore and delete ask on stderr and read the answer
/// from `input` unless `--yes` is given.
fn backup_cmd(
    paths: &Paths,
    action: BackupCmd,
    input: &mut impl BufRead,
) -> anyhow::Result<Vec<String>> {
    use hengst_core::backup;
    /// Skipped paths printed one by one; the rest only counted.
    const SHOWN: usize = 20;
    Ok(match action {
        BackupCmd::Create { instance } => {
            let created = backup::create(paths, &instance, unix_now(), &CancelFlag::new())?;
            let info = &created.info;
            let mut lines = vec![format!(
                "Backed up {instance} as {} ({} files, {})",
                info.name,
                grouped(info.files as usize),
                megabytes(info.size)
            )];
            for rel in created.skipped.iter().take(SHOWN) {
                lines.push(format!(
                    "  skipped {rel}: a link or a name that cannot be stored"
                ));
            }
            if created.skipped.len() > SHOWN {
                lines.push(format!(
                    "  ... and {} more skipped",
                    created.skipped.len() - SHOWN
                ));
            }
            lines
        }
        BackupCmd::List { instance } => {
            let all = backup::list(paths, &instance)?;
            if all.is_empty() {
                vec![format!("No backups of {instance}.")]
            } else {
                all.iter()
                    .map(|b| {
                        let earlier = if b.other_instance {
                            "  (earlier instance)"
                        } else {
                            ""
                        };
                        format!(
                            "{:<24} {}  {:>9} files  {:>10}{earlier}",
                            b.name,
                            utc_text(b.created_at),
                            grouped(b.files as usize),
                            megabytes(b.size)
                        )
                    })
                    .collect()
            }
        }
        BackupCmd::Restore {
            instance,
            name,
            yes,
            other_instance,
        } => {
            let earlier = backup::list(paths, &instance)?
                .iter()
                .any(|b| b.name == name && b.other_instance);
            if earlier && !other_instance {
                anyhow::bail!(
                    "backup {name} was made of an earlier instance with the id {instance}, not of the current one; to replace the current instance with it, add --other-instance"
                );
            }
            if !yes {
                let warning = if earlier {
                    " It is a backup of an earlier instance with this id."
                } else {
                    ""
                };
                eprint!(
                    "{}",
                    printable(&format!(
                        "Replace instance {instance} with backup {name}?{warning} Its current state is deleted. [y/N] "
                    ))
                );
                if !confirmed(input) {
                    return Ok(vec!["Nothing restored.".to_string()]);
                }
            }
            let restored = backup::restore(
                paths,
                &instance,
                &name,
                other_instance,
                &|old| Ok(std::fs::remove_dir_all(old)?),
                &CancelFlag::new(),
            )?;
            let mut lines = vec![format!("Restored {instance} from {name}")];
            for reset in &restored.reset {
                lines.push(
                    match reset {
                        backup::Reset::JavaPath => {
                            "Not restored: the Java path (the launcher picks Java again)"
                        }
                        backup::Reset::Memory => {
                            "Not restored: a memory setting outside 512 to 65536 MB"
                        }
                    }
                    .into(),
                );
            }
            if let Some(kept) = restored.previous_kept {
                lines.push(format!(
                    "The previous state could not be deleted; it is in {}",
                    kept.display()
                ));
            }
            lines
        }
        BackupCmd::Delete {
            instance,
            name,
            yes,
        } => {
            if !yes {
                eprint!(
                    "{}",
                    printable(&format!("Delete backup {name} of {instance}? [y/N] "))
                );
                if !confirmed(input) {
                    return Ok(vec!["Nothing deleted.".to_string()]);
                }
            }
            backup::delete(paths, &instance, &name)?;
            vec![format!("Deleted backup {name} of {instance}")]
        }
    })
}

/// Unix seconds as `YYYY-MM-DD HH:MM UTC` (proleptic Gregorian calendar).
fn utc_text(secs: u64) -> String {
    let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
    // Days to civil date, after Howard Hinnant's `civil_from_days`.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02} UTC",
        rem / 3600,
        rem % 3600 / 60
    )
}

/// `hengst companion manifest`: the manifest of the jars in `dist` (exactly one per supported
/// game, named for `version`, nothing else), in the layout of `data/companion-mod.json` and
/// checked by the launcher's own `Manifest::from_json` before it is returned.
fn release_manifest(dist: &std::path::Path, version: &str) -> anyhow::Result<String> {
    use hengst_core::companion::{file_name, parse_version, Manifest, URL_PREFIX};
    use hengst_core::perf::bench::{api_project, SUPPORTED};

    #[derive(serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Entry {
        game: &'static str,
        loader: LoaderKind,
        file: String,
        size: u64,
        sha512: String,
        url: String,
        api: &'static str,
    }
    #[derive(serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Data<'a> {
        schema: u32,
        mod_version: &'a str,
        entries: Vec<Entry>,
    }

    if parse_version(version).is_none() {
        anyhow::bail!("the version must be x.y.z with plain numbers");
    }
    let expected: Vec<String> = SUPPORTED
        .iter()
        .map(|(game, _)| file_name(version, game))
        .collect();
    for item in std::fs::read_dir(dist)? {
        let name = item?.file_name().to_string_lossy().into_owned();
        if !expected.contains(&name) {
            anyhow::bail!("unexpected file {name} in {}", dist.display());
        }
    }
    let mut entries = Vec::new();
    for (game, loader) in SUPPORTED {
        let file = file_name(version, game);
        let path = dist.join(&file);
        if !path.is_file() {
            anyhow::bail!("missing {file} in {}", dist.display());
        }
        let bytes = std::fs::read(&path)?;
        entries.push(Entry {
            game,
            loader,
            url: format!("{URL_PREFIX}{version}/{file}"),
            file,
            size: bytes.len() as u64,
            sha512: hengst_core::download::sha512_hex(&bytes),
            api: api_project(loader),
        });
    }
    let text = serde_json::to_string_pretty(&Data {
        schema: 1,
        mod_version: version,
        entries,
    })?;
    Manifest::from_json(&text)?;
    Ok(text)
}

/// What `hengst companion status` says about a status.
fn companion_status_line(status: &hengst_core::companion::Status) -> String {
    use hengst_core::companion::Status;
    match status {
        Status::Unsupported => {
            "not available for this instance's game version and loader in this build".to_string()
        }
        Status::Available => {
            "not installed; add it with \"hengst companion add <instance>\"".to_string()
        }
        Status::Installed { version, enabled } => format!(
            "installed: {version} ({})",
            if *enabled { "on" } else { "switched off" }
        ),
        Status::UpdateAvailable { from, to } => {
            format!("installed: {from}, update to {to} with \"hengst companion add <instance>\"")
        }
    }
}

/// The SHA-512 of every Hengst mod jar the launcher may have put into instance `id`: the hashes of
/// this build's manifest and those the instance's book records for the companion entry. Read
/// before an install or removal changes the book.
fn shipped_jar_hashes(paths: &Paths, id: &str) -> hengst_core::Result<Vec<String>> {
    use hengst_core::companion::{Manifest, PROJECT_ID};
    use hengst_core::content::Provider;
    let mut known: Vec<String> = Manifest::shipped()?
        .entries()
        .iter()
        .map(|e| e.sha512.clone())
        .collect();
    for item in hengst_core::content::book::list(paths, id)? {
        if let Some(e) = item
            .entry
            .filter(|e| e.provider == Provider::Companion && e.project_id == PROJECT_ID)
        {
            known.extend(e.sha512);
        }
    }
    Ok(known)
}

/// The command line has no Recycle Bin: an older Hengst mod jar that is replaced or removed is
/// deleted (it can be installed again from the manifest at any time). Only a jar the launcher
/// shipped (its SHA-512 is in `known`, from `shipped_jar_hashes`); any other file is refused.
fn delete_companion_jar(path: &std::path::Path, known: &[String]) -> hengst_core::Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if !name.to_ascii_lowercase().starts_with("hengst-mod-") {
        return Err(hengst_core::Error::Io(std::io::Error::other(format!(
            "{name} would be replaced; the command line only replaces the Hengst mod"
        ))));
    }
    let sha = hengst_core::download::sha512_hex(&std::fs::read(path)?);
    if !known.contains(&sha) {
        return Err(hengst_core::Error::Io(std::io::Error::other(format!(
            "{name} is not a Hengst mod jar this launcher installed (its SHA-512 matches no record), \
             so it was not deleted; delete it by hand if it should go"
        ))));
    }
    std::fs::remove_file(path)?;
    Ok(())
}

/// `hengst companion add`: plans the Hengst mod (and the API mod), shows the plan, asks (unless
/// `yes`) and installs through the normal content install.
async fn companion_add(paths: &Paths, id: &str, yes: bool) -> anyhow::Result<()> {
    use hengst_core::companion::{self, Manifest, Status};
    let manifest = Manifest::shipped()?;
    match companion::status(paths, id, manifest)? {
        Status::Installed { version, .. } => {
            println!(
                "{}",
                printable(&format!("The Hengst mod {version} is already installed"))
            );
            return Ok(());
        }
        Status::Unsupported | Status::Available | Status::UpdateAvailable { .. } => {}
    }
    let modrinth = Modrinth::new(http_client(), ContentEndpoints::default().modrinth);
    // Refuses an unsupported instance and a Hengst mod added by hand.
    let plan = companion::plan(paths, id, manifest, &modrinth).await?;
    let files: Vec<_> = plan
        .api
        .iter()
        .chain([&plan.jar])
        .flat_map(|p| &p.files)
        .collect();
    for f in &files {
        println!(
            "{}",
            printable(&format!(
                "  install {} {}, {}",
                f.title,
                f.version.file.file_name,
                megabytes(f.version.file.size)
            ))
        );
    }
    let total: u64 = plan
        .api
        .iter()
        .chain([&plan.jar])
        .map(|p| p.total_bytes())
        .sum();
    if !go_ahead(files.len(), total, yes, &mut std::io::stdin().lock()) {
        println!("Nothing installed.");
        return Ok(());
    }
    let sink: hengst_core::progress::ProgressSink = Arc::new(|event: Progress| {
        if let Some(line) = progress_line(&event) {
            eprintln!("{}", printable(&line));
        }
    });
    let known = shipped_jar_hashes(paths, id)?;
    companion::install(
        paths,
        &plan,
        &http_client(),
        &|p| delete_companion_jar(p, &known),
        sink,
        &CancelFlag::new(),
        unix_now(),
    )
    .await?;
    println!(
        "{}",
        printable(&format!(
            "Installed the Hengst mod {} in {id}",
            manifest.mod_version()
        ))
    );
    Ok(())
}

/// `hengst bench`: prepares one benchmark instance per profile (API mod, profile, companion jar,
/// options), a first run each that creates the world (not counted), then `runs` rounds in turn,
/// each profile with each HUD case.
#[allow(clippy::too_many_arguments)]
async fn bench_cmd(
    paths: &Paths,
    game: &str,
    loader: LoaderKind,
    profiles: &[ProfileId],
    huds: &[Hud],
    runs: u32,
    jar: Option<&std::path::Path>,
    gc: GcMode,
    account: Account,
) -> anyhow::Result<()> {
    use hengst_core::perf::bench::{self, JarSource, SeriesEvent, SetupEvent, ShippedJar};
    bench::check_supported(game, loader)?;
    let catalog = Catalog::shipped()?;
    let versions = fetch_manifest(&http_client(), paths, MANIFEST_URL).await?;
    let content = ContentEndpoints::default();
    let modrinth = Modrinth::new(http_client(), content.modrinth);
    let curseforge = CurseForge::new(content.curseforge, curseforge_key());
    let sink: hengst_core::progress::ProgressSink = Arc::new(|event: Progress| {
        if let Some(line) = progress_line(&event) {
            eprintln!("{}", printable(&line));
        }
    });
    // The hashes are read before the install changes the book (`shipped_jar_hashes`).
    let trash_for = |id: &str| -> hengst_core::Result<bench::Trash> {
        let known = shipped_jar_hashes(paths, id)?;
        Ok(Box::new(move |p: &std::path::Path| {
            delete_companion_jar(p, &known)
        }))
    };
    let jar = match jar {
        Some(jar) => JarSource::Local(jar),
        None => JarSource::Shipped(ShippedJar::new(
            hengst_core::companion::Manifest::shipped()?,
            &trash_for,
        )),
    };
    let endpoints = Endpoints::default();
    let client = http_client();
    let setup = bench::Setup {
        game,
        loader,
        catalog,
        versions: &versions,
        modrinth: &modrinth,
        curseforge: curseforge.is_available().then_some(&curseforge),
        client: &client,
        jar,
        account,
        gc,
        endpoints: &endpoints,
        runner: Arc::new(SystemRunner),
        progress: sink,
    };
    let cancel = CancelFlag::new();
    let setup_line = |e: SetupEvent| {
        let line = match e {
            SetupEvent::Instance { profile, id } => format!("{}: instance {id}", profile.slug()),
            SetupEvent::Installing { title, file } => format!("  install {title} {file}"),
            SetupEvent::Prerelease(p) => prerelease_line(&p),
            SetupEvent::Skipped(s) => skipped_line(&s),
            SetupEvent::Jar { local, sha512 } => format!(
                "  companion jar ({}) SHA-512 {sha512}",
                if local { "local" } else { "shipped" }
            ),
        };
        println!("{}", printable(&line));
    };
    let mut slots = Vec::new();
    for &profile in profiles {
        slots.push(bench::prepare_slot(paths, &setup, profile, &setup_line, &cancel).await?);
    }
    let run_line = |e: SeriesEvent| match e {
        SeriesEvent::RunStarted { .. } => {
            println!("Bring the game window to the front and leave it there until the run ends.")
        }
        SeriesEvent::RunEnded {
            index,
            total,
            profile,
            hud,
            first,
            outcome,
        } => {
            let label = format!(
                "run {index}/{total} {} hud {}{}",
                profile.slug(),
                hud.slug(),
                if first {
                    " (first run, not counted)"
                } else {
                    ""
                }
            );
            let line = match outcome {
                Ok(r) => bench_line(&label, &r),
                Err(e) => format!("{label}: failed, {}", error_text(&e.into())),
            };
            println!("{}", printable(&line));
        }
    };
    let series = bench::run_series(
        paths,
        &slots,
        huds,
        runs,
        &hengst_core::perf::foreground::SystemProbe,
        &bench::DirectStarter,
        &run_line,
        &cancel,
    )
    .await?;
    println!();
    print!(
        "{}",
        printable(&series.summary_text(
            &bench::system_cpu(),
            hengst_core::perf::memory::installed_memory_mb().map(u64::from)
        ))
    );
    Ok(())
}

/// One line per run: the figures, or why it does not count.
fn bench_line(label: &str, r: &hengst_core::perf::bench::BenchResult) -> String {
    if r.accepted() {
        format!(
            "{label}: {:.1} FPS, 1% low {:.1}, median {:.2} ms, p99 {:.2} ms, {} mods",
            r.avg_fps, r.one_percent_low_fps, r.median_frame_ms, r.p99_frame_ms, r.mod_count
        )
    } else {
        let problems: Vec<&str> = r
            .problems
            .iter()
            .chain(&r.local_problems)
            .map(String::as_str)
            .collect();
        format!("{label}: invalid ({}), not counted", problems.join(", "))
    }
}

/// The slots of each profile for the instance's game version and loader, and the profile last
/// applied. Fetches only the version manifest.
async fn profile_list(paths: &Paths, id: &str) -> anyhow::Result<()> {
    let instance = load(paths, id)?;
    let catalog = Catalog::shipped()?;
    let manifest = fetch_manifest(&http_client(), paths, MANIFEST_URL).await?;
    let range = instance
        .config
        .loader
        .as_ref()
        .and_then(|l| catalog.range_for(&manifest, &instance.config.game, l.kind));
    for profile in ProfileId::ALL {
        let mods = match (profile, range) {
            (ProfileId::Vanilla, _) => "no mods".to_string(),
            (_, None) => "not available for this instance".to_string(),
            (_, Some(range)) => catalog
                .slots(range, profile)
                .iter()
                .map(|slot| {
                    slot.iter()
                        .map(|key| catalog.project(key).map_or(key.as_str(), |p| &p.title))
                        .collect::<Vec<_>>()
                        .join(" or ")
                })
                .collect::<Vec<_>>()
                .join(", "),
        };
        println!("{}", printable(&format!("{:<9} {mods}", profile.slug())));
    }
    if let Some(applied) = &instance.config.profile {
        println!(
            "{}",
            printable(&format!(
                "Applied: {} (profile data {})",
                applied.id, applied.revision
            ))
        );
        for s in &applied.skipped {
            println!("{}", skipped_line(s));
        }
    }
    Ok(())
}

/// Resolves the profile, shows the plan and what is left out, asks (unless `yes`), installs each
/// plan through the normal content install, then records the profile in `instance.json`.
async fn profile_apply(
    paths: &Paths,
    id: &str,
    profile: ProfileId,
    yes: bool,
) -> anyhow::Result<()> {
    let catalog = Catalog::shipped()?;
    let manifest = fetch_manifest(&http_client(), paths, MANIFEST_URL).await?;
    let endpoints = ContentEndpoints::default();
    let modrinth = Modrinth::new(http_client(), endpoints.modrinth);
    let curseforge = CurseForge::new(endpoints.curseforge, curseforge_key());
    let r = resolve_profile(
        paths,
        id,
        catalog,
        &manifest,
        profile,
        &modrinth,
        curseforge.is_available().then_some(&curseforge),
    )
    .await?;
    let files: Vec<_> = r.plans.iter().flat_map(|p| &p.files).collect();
    for f in &files {
        let role = if f.explicit { "" } else { " (dependency)" };
        println!(
            "{}",
            printable(&format!(
                "  install {} {}{role}, {}",
                f.title,
                f.version.file.file_name,
                megabytes(f.version.file.size)
            ))
        );
    }
    for p in &r.prereleases {
        println!("{}", prerelease_line(p));
    }
    for s in &r.skipped {
        println!("{}", skipped_line(s));
    }
    let total: u64 = r.plans.iter().map(|p| p.total_bytes()).sum();
    if !go_ahead(files.len(), total, yes, &mut std::io::stdin().lock()) {
        println!("Nothing installed.");
        return Ok(());
    }
    let sink: hengst_core::progress::ProgressSink = Arc::new(|event: Progress| {
        if let Some(line) = progress_line(&event) {
            eprintln!("{}", printable(&line));
        }
    });
    // A profile only adds files: nothing is ever replaced, so nothing goes to the Recycle Bin.
    let no_trash = |path: &std::path::Path| -> hengst_core::Result<()> {
        Err(hengst_core::Error::Io(std::io::Error::other(format!(
            "{} would be replaced; the command line never replaces mods",
            path.file_name().unwrap_or_default().to_string_lossy()
        ))))
    };
    let cancel = CancelFlag::new();
    let mut installed = 0;
    for plan in &r.plans {
        let done = install(
            paths,
            plan,
            &http_client(),
            &no_trash,
            sink.clone(),
            &cancel,
            unix_now(),
        )
        .await;
        match done {
            Ok(_) => installed += plan.files.len(),
            // An earlier plan stays installed (and in the book); say so instead of only failing.
            Err(e) if installed > 0 => {
                return Err(anyhow::Error::from(e).context(partial_failure(installed, files.len())))
            }
            Err(e) => return Err(e.into()),
        }
    }
    record(
        paths,
        id,
        profile,
        catalog.revision(),
        r.skipped,
        unix_now(),
    )?;
    println!(
        "{}",
        printable(&format!("Applied profile {profile} to {id}"))
    );
    Ok(())
}

/// Whether to go on: with `yes`, or after a yes read from `input`. Asked also when nothing is to
/// be installed, as the profile is then still written into `instance.json`.
fn go_ahead(files: usize, total: u64, yes: bool, input: &mut impl BufRead) -> bool {
    if yes {
        return true;
    }
    if files == 0 {
        eprint!("Nothing to install. Record the profile for this instance? [y/N] ");
    } else {
        eprint!("Install {files} files ({})? [y/N] ", megabytes(total));
    }
    confirmed(input)
}

/// The context of an error in a later plan, after earlier plans were installed.
fn partial_failure(installed: usize, planned: usize) -> String {
    format!(
        "installed {installed} of {planned} files before the error; the profile was not recorded. \
         Run the command again to install the rest: installed mods are skipped"
    )
}

/// Whether the answer read from `input` is yes (`y` or `yes`, any case). No answer is no.
fn confirmed(input: &mut impl BufRead) -> bool {
    let mut line = String::new();
    if input.read_line(&mut line).is_err() {
        return false;
    }
    matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

/// One line per slot that is not installed, `printable`.
fn skipped_line(s: &Skipped) -> String {
    let why = match &s.reason {
        SkipReason::NotAvailable => "no version for this game version and loader".to_string(),
        SkipReason::Conflict { with } => format!("conflicts with {with}"),
        SkipReason::Installed => "already installed".to_string(),
        SkipReason::Blocked => "its author allows downloads on CurseForge only".to_string(),
    };
    printable(&format!("  skipped {}: {why}", s.title))
}

/// The note for a slot that takes a beta or alpha, `printable`.
fn prerelease_line(p: &Prerelease) -> String {
    printable(&format!(
        "  note: {} has no stable release for this game version and loader; using {} {}",
        p.title, p.version_type, p.version
    ))
}

/// 1572864 -> "1.5 MB".
fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

/// 3402 -> "3,402".
fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The line printed to stderr for a progress event; `None` for events that stay silent.
fn progress_line(event: &Progress) -> Option<String> {
    Some(match event {
        Progress::ResolvingLoader { kind, game } => {
            format!("Resolving {} version for {game}", kind.display_name())
        }
        Progress::DownloadingInstaller { kind } => {
            format!("Downloading the {} installer", kind.display_name())
        }
        Progress::Downloading { what, count } => {
            let n = grouped(*count);
            match what {
                Transfer::GameFiles => format!("Downloading {n} game files"),
                Transfer::Assets => format!("Downloading {n} assets"),
                Transfer::Java => format!("Preparing the Java runtime ({n} files)"),
                Transfer::Content => format!("Downloading {n} mod files"),
            }
        }
        Progress::Downloaded { .. } => return None,
        Progress::InstallStarted {
            kind,
            version,
            game,
        } => format!(
            "Installing {} {version} for {game} (runs the official installer locally)",
            kind.display_name()
        ),
        Progress::InstallLog { path } => format!("Install log: {}", path.display()),
        Progress::InstallStep { index, total, name } => {
            format!("Step {index} of {total}: {name}")
        }
        Progress::VerifyingInstall => "Verifying the install".to_string(),
        Progress::InstallFinished { elapsed } => {
            format!(
                "Install finished in {} s",
                (elapsed.as_millis() + 500) / 1000
            )
        }
        Progress::InstallReused => "Install is up to date, reusing it".to_string(),
        Progress::Notice { kind, params } => kind.english(params),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;
    use hengst_core::content::VersionType;

    #[test]
    fn progress_events_become_plain_lines() {
        use std::time::Duration;
        let line = |e: Progress| progress_line(&e);
        assert_eq!(
            line(Progress::ResolvingLoader {
                kind: LoaderKind::Forge,
                game: "1.20.1".into()
            })
            .as_deref(),
            Some("Resolving Forge version for 1.20.1")
        );
        assert_eq!(
            line(Progress::DownloadingInstaller {
                kind: LoaderKind::NeoForge
            })
            .as_deref(),
            Some("Downloading the NeoForge installer")
        );
        assert_eq!(
            line(Progress::Downloading {
                what: Transfer::GameFiles,
                count: 142
            })
            .as_deref(),
            Some("Downloading 142 game files")
        );
        assert_eq!(
            line(Progress::Downloading {
                what: Transfer::Assets,
                count: 3402
            })
            .as_deref(),
            Some("Downloading 3,402 assets")
        );
        assert_eq!(
            line(Progress::Downloading {
                what: Transfer::Java,
                count: 1234567
            })
            .as_deref(),
            Some("Preparing the Java runtime (1,234,567 files)")
        );
        assert_eq!(
            line(Progress::Downloaded {
                what: Transfer::Assets
            }),
            None
        );
        assert_eq!(
            line(Progress::InstallStarted {
                kind: LoaderKind::Forge,
                version: "47.4.28".into(),
                game: "1.20.1".into()
            })
            .as_deref(),
            Some("Installing Forge 47.4.28 for 1.20.1 (runs the official installer locally)")
        );
        assert_eq!(
            line(Progress::InstallLog {
                path: PathBuf::from("logs").join("install.log")
            })
            .as_deref(),
            Some(
                format!(
                    "Install log: {}",
                    PathBuf::from("logs").join("install.log").display()
                )
                .as_str()
            )
        );
        assert_eq!(
            line(Progress::InstallStep {
                index: 3,
                total: 6,
                name: "jarsplitter".into()
            })
            .as_deref(),
            Some("Step 3 of 6: jarsplitter")
        );
        assert_eq!(
            line(Progress::VerifyingInstall).as_deref(),
            Some("Verifying the install")
        );
        assert_eq!(
            line(Progress::InstallFinished {
                elapsed: Duration::from_millis(26_400)
            })
            .as_deref(),
            Some("Install finished in 26 s")
        );
        assert_eq!(
            line(Progress::InstallReused).as_deref(),
            Some("Install is up to date, reusing it")
        );
        assert_eq!(
            line(Progress::Notice {
                kind: hengst_core::progress::NoticeKey::InstallLockWait,
                params: [
                    ("loader".to_string(), "Forge".to_string()),
                    ("game".to_string(), "1.20.1".to_string())
                ]
                .into()
            })
            .as_deref(),
            Some("another install of Forge for Minecraft 1.20.1 is running; waiting for it to finish")
        );
    }

    #[test]
    fn backup_commands_parse() {
        let cli = Cli::try_parse_from([
            "hengst",
            "backup",
            "restore",
            "1.21.11",
            "backup-5.zip",
            "--yes",
        ])
        .unwrap();
        match cli.cmd {
            Cmd::Backup {
                action:
                    BackupCmd::Restore {
                        instance,
                        name,
                        yes,
                        other_instance,
                    },
            } => {
                assert_eq!(instance, "1.21.11");
                assert_eq!(name, "backup-5.zip");
                assert!(yes);
                assert!(!other_instance);
            }
            _ => panic!("not backup restore"),
        }
        assert!(matches!(
            Cli::try_parse_from([
                "hengst",
                "backup",
                "restore",
                "x",
                "backup-1.zip",
                "--other-instance",
            ])
            .unwrap()
            .cmd,
            Cmd::Backup {
                action: BackupCmd::Restore {
                    other_instance: true,
                    ..
                }
            }
        ));
        for ok in [
            &["hengst", "backup", "create", "x"][..],
            &["hengst", "backup", "list", "x"],
            &["hengst", "backup", "delete", "x", "backup-1.zip"],
        ] {
            assert!(Cli::try_parse_from(ok).is_ok(), "{ok:?}");
        }
        assert!(Cli::try_parse_from(["hengst", "backup", "restore", "x"]).is_err());
    }

    #[test]
    fn unix_seconds_read_as_utc_dates() {
        assert_eq!(utc_text(0), "1970-01-01 00:00 UTC");
        assert_eq!(utc_text(951_782_400), "2000-02-29 00:00 UTC");
        assert_eq!(utc_text(1_700_000_000), "2023-11-14 22:13 UTC");
    }

    fn temp_home() -> (tempfile::TempDir, Paths, String) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        let inst = hengst_core::instances::create(
            &paths,
            &hengst_core::instances::NewInstance {
                name: "World".into(),
                game: "1.21.11".into(),
                loader: None,
            },
            1,
        )
        .unwrap();
        (dir, paths, inst.id)
    }

    #[test]
    fn backup_create_list_restore_and_delete_from_the_command_line() {
        let (_d, paths, id) = temp_home();
        std::fs::write(paths.instance(&id).join("options.txt"), "a").unwrap();
        let run =
            |action: BackupCmd, input: &str| backup_cmd(&paths, action, &mut input.as_bytes());

        let created = run(
            BackupCmd::Create {
                instance: id.clone(),
            },
            "",
        )
        .unwrap();
        assert!(
            created[0].starts_with(&format!("Backed up {id} as backup-")),
            "{created:?}"
        );
        let listed = run(
            BackupCmd::List {
                instance: id.clone(),
            },
            "",
        )
        .unwrap();
        assert_eq!(listed.len(), 1, "{listed:?}");
        let name = listed[0].split_whitespace().next().unwrap().to_string();

        std::fs::write(paths.instance(&id).join("options.txt"), "b").unwrap();
        // Without a yes nothing is restored.
        let no = run(
            BackupCmd::Restore {
                instance: id.clone(),
                name: name.clone(),
                yes: false,
                other_instance: false,
            },
            "n\n",
        )
        .unwrap();
        assert_eq!(no, ["Nothing restored."]);
        assert_eq!(
            std::fs::read_to_string(paths.instance(&id).join("options.txt")).unwrap(),
            "b"
        );
        let yes = run(
            BackupCmd::Restore {
                instance: id.clone(),
                name: name.clone(),
                yes: false,
                other_instance: false,
            },
            "y\n",
        )
        .unwrap();
        assert_eq!(yes, [format!("Restored {id} from {name}")]);
        assert_eq!(
            std::fs::read_to_string(paths.instance(&id).join("options.txt")).unwrap(),
            "a"
        );

        let kept = run(
            BackupCmd::Delete {
                instance: id.clone(),
                name: name.clone(),
                yes: false,
            },
            "",
        )
        .unwrap();
        assert_eq!(kept, ["Nothing deleted."]);
        run(
            BackupCmd::Delete {
                instance: id.clone(),
                name: name.clone(),
                yes: true,
            },
            "",
        )
        .unwrap();
        assert_eq!(
            run(
                BackupCmd::List {
                    instance: id.clone()
                },
                ""
            )
            .unwrap(),
            [format!("No backups of {id}.")]
        );
    }

    #[test]
    fn backup_restore_names_what_it_reset_and_asks_apart_for_an_earlier_instance() {
        let (_d, paths, id) = temp_home();
        let file = paths.instance(&id).join("instance.json");
        let mut config: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        config["java"] = serde_json::json!("C:/java/bin/javaw.exe");
        std::fs::write(&file, serde_json::to_vec(&config).unwrap()).unwrap();
        let run =
            |action: BackupCmd, input: &str| backup_cmd(&paths, action, &mut input.as_bytes());
        run(
            BackupCmd::Create {
                instance: id.clone(),
            },
            "",
        )
        .unwrap();
        let listed = run(
            BackupCmd::List {
                instance: id.clone(),
            },
            "",
        )
        .unwrap();
        assert!(!listed[0].contains("earlier instance"), "{listed:?}");
        let name = listed[0].split_whitespace().next().unwrap().to_string();
        let restore = |other_instance| BackupCmd::Restore {
            instance: id.clone(),
            name: name.clone(),
            yes: true,
            other_instance,
        };
        let lines = run(restore(false), "").unwrap();
        assert!(lines.iter().any(|l| l.contains("Java path")), "{lines:?}");
        assert_eq!(
            hengst_core::instances::load(&paths, &id)
                .unwrap()
                .config
                .java,
            None
        );

        // The instance is deleted and made again under the same id.
        hengst_core::instances::delete(&paths, &id, &|p| Ok(std::fs::remove_dir_all(p)?)).unwrap();
        let again = hengst_core::instances::create(
            &paths,
            &hengst_core::instances::NewInstance {
                name: "World".into(),
                game: "1.21.11".into(),
                loader: None,
            },
            2,
        )
        .unwrap();
        assert_eq!(again.id, id);
        let listed = run(
            BackupCmd::List {
                instance: id.clone(),
            },
            "",
        )
        .unwrap();
        assert!(listed[0].contains("earlier instance"), "{listed:?}");
        let err = run(restore(false), "").unwrap_err().to_string();
        assert!(err.contains("--other-instance"), "{err}");
        let done = run(restore(true), "").unwrap();
        assert_eq!(done[0], format!("Restored {id} from {name}"));
    }

    #[test]
    fn crash_explains_causes_with_hints_and_names_the_files() {
        assert!(matches!(
            Cli::try_parse_from(["hengst", "crash", "world"]).unwrap().cmd,
            Cmd::Crash { instance } if instance == "world"
        ));
        let (_d, paths, id) = temp_home();
        assert_eq!(
            crash_cmd(&paths, &id).unwrap(),
            [format!("No crash report or log found for {id}.")]
        );
        let dir = paths.instance(&id);
        std::fs::create_dir_all(dir.join("logs")).unwrap();
        std::fs::write(
            dir.join("logs/latest.log"),
            "[main/INFO]: hi\njava.lang.OutOfMemoryError: Java heap space --accessToken eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.SflKxwRJSMeKKF2QT4fw\n",
        )
        .unwrap();
        let lines = crash_cmd(&paths, &id).unwrap();
        let all = lines.join("\n");
        assert_eq!(lines[0], "Read: latest.log", "{all}");
        assert!(all.contains("Out of memory"), "{all}");
        assert!(all.contains("Give the instance more memory"), "{all}");
        assert!(all.contains("OutOfMemoryError"), "{all}");
        assert!(!all.contains("eyJhbGci"), "{all}");

        std::fs::write(dir.join("logs/latest.log"), "[main/INFO]: all fine\n").unwrap();
        assert_eq!(
            crash_cmd(&paths, &id).unwrap(),
            ["Read: latest.log", "No known cause found."]
        );
        assert!(crash_cmd(&paths, "missing").is_err());
    }

    #[test]
    fn server_and_join_arguments_parse_and_bad_addresses_are_refused() {
        for ok in [
            &["hengst", "server", "list"][..],
            &["hengst", "server", "list", "--instance", "x"],
            &[
                "hengst",
                "server",
                "add",
                "example.org:25570",
                "--name",
                "Hub",
            ],
            &["hengst", "server", "add", "[::1]", "--instance", "x"],
            &["hengst", "server", "remove", "10.0.0.1"],
            &["hengst", "server", "ping", "127.0.0.1:25565"],
            &["hengst", "launch", "1.21.11", "--join", "example.org"],
        ] {
            assert!(Cli::try_parse_from(ok).is_ok(), "{ok:?}");
        }
        for bad in [
            &["hengst", "server", "add", "user@example.org"][..],
            &["hengst", "server", "ping", "example.org:0"],
            &["hengst", "server", "ping"],
            &["hengst", "launch", "1.21.11", "--join", "a b"],
            &[
                "hengst",
                "launch",
                "1.21.11",
                "--join",
                "example.org",
                "--resolve-only",
            ],
        ] {
            assert!(Cli::try_parse_from(bad).is_err(), "{bad:?}");
        }
    }

    #[tokio::test]
    async fn server_lists_are_managed_from_the_command_line() {
        let (_d, paths, id) = temp_home();
        let a = |s: &str| s.parse::<ServerAddress>().unwrap();
        let run = |action| server_cmd(&paths, action);
        assert_eq!(
            run(ServerCmd::List { instance: None }).await.unwrap(),
            ["No favorites."]
        );
        assert_eq!(
            run(ServerCmd::Add {
                address: a("Example.org:25570"),
                name: Some("Hub".into()),
                instance: None,
            })
            .await
            .unwrap(),
            ["Added Hub (example.org:25570) to the favorites"]
        );
        assert_eq!(
            run(ServerCmd::Add {
                address: a("192.168.0.5"),
                name: None,
                instance: Some(id.clone()),
            })
            .await
            .unwrap(),
            [format!(
                "Added 192.168.0.5 (192.168.0.5) to the server list of {id}"
            )]
        );
        let favs = run(ServerCmd::List { instance: None }).await.unwrap();
        assert_eq!(favs.len(), 1);
        assert!(
            favs[0].starts_with("Hub") && favs[0].ends_with("example.org:25570"),
            "{favs:?}"
        );
        let own = run(ServerCmd::List {
            instance: Some(id.clone()),
        })
        .await
        .unwrap();
        assert_eq!(own.len(), 1, "{own:?}");
        assert_eq!(
            run(ServerCmd::Remove {
                address: a("example.org:25570"),
                instance: None,
            })
            .await
            .unwrap(),
            ["Removed Hub (example.org:25570) from the favorites"]
        );
        assert!(run(ServerCmd::Remove {
            address: a("example.org"),
            instance: Some(id.clone()),
        })
        .await
        .is_err());
        assert_eq!(
            run(ServerCmd::List {
                instance: Some("missing".into())
            })
            .await
            .map_err(|e| e.to_string())
            .unwrap_err(),
            "instance missing does not exist"
        );
    }

    #[test]
    fn skin_and_cape_commands_parse_and_say_they_are_unchecked() {
        for ok in [
            &["hengst", "skin", "show"][..],
            &[
                "hengst",
                "skin",
                "set",
                "skin.png",
                "--slim",
                "--account",
                "Steve",
            ],
            &["hengst", "skin", "reset"],
            &["hengst", "cape", "list"],
            &[
                "hengst",
                "cape",
                "use",
                "1981aad3-73b9-4b46-9ae8-7e1d8cbcc9f8",
            ],
            &["hengst", "cape", "hide"],
        ] {
            assert!(Cli::try_parse_from(ok).is_ok(), "{ok:?}");
        }
        assert!(Cli::try_parse_from(["hengst", "skin", "set"]).is_err());
        assert!(Cli::try_parse_from(["hengst", "cape", "use"]).is_err());
        let help = |name: &str| {
            let cmd = <Cli as clap::CommandFactory>::command();
            cmd.find_subcommand(name)
                .unwrap()
                .get_about()
                .unwrap()
                .to_string()
        };
        for name in ["skin", "cape"] {
            assert!(
                help(name).contains("Not yet checked against the real service"),
                "{name}"
            );
            assert!(!help(name).to_lowercase().contains("minecraft"), "{name}");
        }
    }

    #[tokio::test]
    async fn a_bad_skin_file_is_refused_before_any_account_is_used() {
        let (d, paths, _) = temp_home();
        let file = d.path().join("skin.png");
        std::fs::write(&file, b"GIF89a").unwrap();
        // No account is saved: an account lookup would fail differently.
        let err = skin_cmd(
            &paths,
            SkinCmd::Set {
                file,
                slim: false,
                account: None,
            },
        )
        .await
        .unwrap_err();
        assert!(err.to_string().starts_with("invalid skin"), "{err}");
    }

    #[test]
    fn profile_lines_show_the_active_skin_and_the_capes() {
        use hengst_core::auth::skins::{Cape, Skin, SkinProfile, Variant};
        let p = SkinProfile {
            id: "069a79f444e94726a5befca90e38aaf5".into(),
            name: "Steve".into(),
            skins: vec![
                Skin {
                    id: "old".into(),
                    active: false,
                    variant: Variant::Classic,
                    url: None,
                },
                Skin {
                    id: "new".into(),
                    active: true,
                    variant: Variant::Slim,
                    url: Some("https://textures.minecraft.net/texture/abc".into()),
                },
            ],
            capes: vec![
                Cape {
                    id: "c1".into(),
                    active: true,
                    alias: Some("Migrator".into()),
                    url: None,
                },
                Cape {
                    id: "c2".into(),
                    active: false,
                    alias: None,
                    url: None,
                },
            ],
        };
        assert_eq!(
            profile_lines(&p),
            [
                "Account: Steve (069a79f444e94726a5befca90e38aaf5)",
                "Skin: new (slim) https://textures.minecraft.net/texture/abc",
                "Cape: c1  Migrator  (shown)",
                "Cape: c2  -",
            ]
        );
        let bare = SkinProfile {
            skins: vec![],
            capes: vec![],
            ..p
        };
        assert_eq!(
            profile_lines(&bare),
            [
                "Account: Steve (069a79f444e94726a5befca90e38aaf5)",
                "Skin: default",
                "Cape: none",
            ]
        );
    }

    #[test]
    fn ping_lines_show_the_answer_as_plain_text() {
        let r = PingResult {
            version: Some("Paper 1.21.11".into()),
            protocol: Some(774),
            online: Some(3),
            max: Some(20),
            players: vec!["Steve".into(), "Alex".into()],
            motd: vec!["Welcome".into(), "line two".into()],
            favicon: Some(vec![1, 2, 3]),
            latency_ms: 42,
            legacy: false,
        };
        let address = "example.org".parse::<ServerAddress>().unwrap();
        assert_eq!(
            ping_lines(&address, &r),
            [
                "example.org answered in 42 ms",
                "Version: Paper 1.21.11",
                "Players: 3 of 20 (Steve, Alex)",
                "  Welcome",
                "  line two",
            ]
        );
        let old = PingResult {
            version: None,
            protocol: None,
            online: None,
            max: None,
            players: vec![],
            motd: vec![],
            favicon: None,
            latency_ms: 7,
            legacy: true,
        };
        assert_eq!(
            ping_lines(&address, &old),
            ["example.org answered in 7 ms (old protocol, 1.6 or older)"]
        );
    }

    fn import_args(dir: &std::path::Path, extra: &[&str]) -> ImportArgs {
        let mut argv = vec![
            "hengst".to_string(),
            "import".into(),
            dir.display().to_string(),
        ];
        argv.extend(extra.iter().map(|s| s.to_string()));
        match Cli::try_parse_from(argv).unwrap().cmd {
            Cmd::Import(args) => args,
            _ => panic!("not an import"),
        }
    }

    #[test]
    fn import_previews_asks_and_copies_a_prism_instance() {
        let (_d, paths, _) = temp_home();
        // Outside the data folder: nothing in it is ever imported.
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("prism");
        std::fs::create_dir_all(src.join("minecraft/mods")).unwrap();
        std::fs::write(
            src.join("instance.cfg"),
            "name=Pack\nOverrideMemory=true\nMaxMemAlloc=4096\nJvmArgs=-XX:+UseZGC\n",
        )
        .unwrap();
        std::fs::write(
            src.join("mmc-pack.json"),
            r#"{"components":[{"uid":"net.minecraft","version":"1.20.1"},{"uid":"net.fabricmc.fabric-loader","version":"0.15.11"}]}"#,
        )
        .unwrap();
        std::fs::write(src.join("minecraft/mods/a.jar"), "jar").unwrap();
        std::fs::write(src.join("minecraft/launcher_accounts.json"), "secret").unwrap();

        let no = import_cmd(&paths, import_args(&src, &[]), &mut "n\n".as_bytes()).unwrap();
        let all = no.join("\n");
        assert!(all.contains("Pack"), "{all}");
        assert!(all.contains("1.20.1"), "{all}");
        assert!(all.contains("1 files"), "{all}");
        assert!(all.contains("JVM arguments"), "{all}");
        assert!(all.contains("launcher_accounts.json"), "{all}");
        assert_eq!(no.last().unwrap(), "Nothing imported.");
        assert_eq!(hengst_core::instances::list(&paths).unwrap().items.len(), 1);

        let yes = import_cmd(
            &paths,
            import_args(&src, &["--format", "prism", "--yes"]),
            &mut "".as_bytes(),
        )
        .unwrap();
        let last = yes.last().unwrap();
        assert!(last.starts_with("Imported as "), "{yes:?}");
        // With --yes the preview names the folder and the size too.
        let shown = src.join("minecraft").display().to_string();
        assert!(
            yes[0].contains(&shown) && yes[0].contains("1 files"),
            "{yes:?}"
        );
        let id = last.trim_start_matches("Imported as ");
        let inst = hengst_core::instances::load(&paths, id).unwrap();
        assert_eq!(inst.config.memory_mb, Some(4096));
        assert!(inst.dir.join("mods/a.jar").exists());
        assert!(!inst.dir.join("launcher_accounts.json").exists());
    }

    #[test]
    fn import_lists_official_profiles_and_needs_a_game_for_a_plain_folder() {
        let (_d, paths, _) = temp_home();
        // Outside the data folder: nothing in it is ever imported.
        let d = tempfile::tempdir().unwrap();
        let official = d.path().join("official");
        std::fs::create_dir_all(&official).unwrap();
        std::fs::write(
            official.join("launcher_profiles.json"),
            r#"{"profiles":{"p1":{"name":"Mine","type":"custom","lastVersionId":"1.21.11"}},"authenticationDatabase":{"x":{"accessToken":"SECRET-1"}}}"#,
        )
        .unwrap();
        let listed = import_cmd(&paths, import_args(&official, &[]), &mut "".as_bytes()).unwrap();
        let all = listed.join("\n");
        assert!(
            all.contains("p1") && all.contains("Mine") && all.contains("--profile"),
            "{all}"
        );
        assert!(!all.contains("SECRET"), "{all}");

        let plain = d.path().join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        assert!(import_cmd(&paths, import_args(&plain, &[]), &mut "".as_bytes()).is_err());
        let done = import_cmd(
            &paths,
            import_args(&plain, &["--game", "1.21.11", "--yes"]),
            &mut "".as_bytes(),
        )
        .unwrap();
        assert!(done.last().unwrap().starts_with("Imported as "), "{done:?}");
    }

    #[test]
    fn profile_commands_parse() {
        let cli = Cli::try_parse_from([
            "hengst",
            "profile",
            "apply",
            "1.21.11-fabric",
            "max-fps",
            "--yes",
        ])
        .unwrap();
        match cli.cmd {
            Cmd::Profile {
                action:
                    ProfileCmd::Apply {
                        instance,
                        profile,
                        yes,
                    },
            } => {
                assert_eq!(instance, "1.21.11-fabric");
                assert_eq!(profile, ProfileId::MaxFps);
                assert!(yes);
            }
            _ => panic!("not profile apply"),
        }
        assert!(Cli::try_parse_from(["hengst", "profile", "apply", "x", "ultra"]).is_err());
        assert!(Cli::try_parse_from(["hengst", "profile", "list", "x"]).is_ok());
    }

    #[test]
    fn profile_apply_without_yes_installs_nothing() {
        // Only an explicit yes installs; no answer (end of input) and anything else do not.
        for no in ["", "\n", "n\n", "no\n", "nein\n", "yess\n", "y es\n"] {
            assert!(!confirmed(&mut no.as_bytes()), "{no:?}");
        }
        for yes in ["y\n", "Y\r\n", " yes \n", "YES"] {
            assert!(confirmed(&mut yes.as_bytes()), "{yes:?}");
        }
    }

    #[test]
    fn companion_add_without_yes_installs_nothing() {
        let cli = Cli::try_parse_from(["hengst", "companion", "add", "1.21.11-fabric"]).unwrap();
        let Cmd::Companion {
            action: CompanionCmd::Add { instance, yes },
        } = cli.cmd
        else {
            panic!("not companion add");
        };
        assert_eq!(instance, "1.21.11-fabric");
        assert!(!yes, "asks by default");
        // The plan always holds the jar: without a yes typed in, nothing is installed.
        for answer in ["", "\n", "n\n", "nein\n"] {
            assert!(
                !go_ahead(2, 1024, yes, &mut answer.as_bytes()),
                "{answer:?}"
            );
        }
        assert!(go_ahead(2, 1024, yes, &mut "y\n".as_bytes()));
        let cli = Cli::try_parse_from(["hengst", "companion", "add", "x", "--yes"]).unwrap();
        assert!(matches!(
            cli.cmd,
            Cmd::Companion {
                action: CompanionCmd::Add { yes: true, .. }
            }
        ));
        assert!(Cli::try_parse_from(["hengst", "companion", "status", "x"]).is_ok());
        assert!(Cli::try_parse_from(["hengst", "companion", "remove", "x"]).is_ok());
        assert!(Cli::try_parse_from(["hengst", "companion", "remove"]).is_err());
        assert!(Cli::try_parse_from(["hengst", "companion", "install", "x"]).is_err());
    }

    #[test]
    fn companion_status_lines_say_what_to_do() {
        use hengst_core::companion::Status;
        assert_eq!(
            companion_status_line(&Status::Unsupported),
            "not available for this instance's game version and loader in this build"
        );
        assert_eq!(
            companion_status_line(&Status::Available),
            "not installed; add it with \"hengst companion add <instance>\""
        );
        assert_eq!(
            companion_status_line(&Status::Installed {
                version: "0.9.0".into(),
                enabled: false
            }),
            "installed: 0.9.0 (switched off)"
        );
        assert_eq!(
            companion_status_line(&Status::UpdateAvailable {
                from: "0.8.0".into(),
                to: "0.9.0".into()
            }),
            "installed: 0.8.0, update to 0.9.0 with \"hengst companion add <instance>\""
        );
    }

    #[test]
    fn the_command_line_deletes_only_companion_jars() {
        let dir = std::env::temp_dir().join(format!("hengst-cli-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let known = vec![hengst_core::download::sha512_hex(b"PK")];
        let other = dir.join("sodium.jar");
        std::fs::write(&other, b"PK").unwrap();
        assert!(delete_companion_jar(&other, &known).is_err());
        assert!(other.exists());
        // A Hengst mod jar whose hash is no shipped one stays.
        let own = dir.join("hengst-mod-0.0.7+1.21.11.jar");
        std::fs::write(&own, b"PK my own build").unwrap();
        let err = delete_companion_jar(&own, &known).unwrap_err().to_string();
        assert!(err.contains("delete it by hand"), "{err}");
        assert!(own.exists());
        let ours = dir.join("hengst-mod-0.8.0+1.21.11.jar");
        std::fs::write(&ours, b"PK").unwrap();
        delete_companion_jar(&ours, &known).unwrap();
        assert!(!ours.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// An instance with a forged companion book entry for the user's own `hengst-mod-*` jar.
    fn instance_with_forged_entry(name: &str, recorded_sha512: &str) -> (PathBuf, Paths, String) {
        use hengst_core::content::book::{BookEntry, BOOK_FILE};
        use hengst_core::content::Provider;
        use hengst_core::instances::{create, InstanceLoader, NewInstance};
        let root = std::env::temp_dir().join(format!("hengst-cli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = Paths::new(root.join("root"));
        std::fs::create_dir_all(paths.root()).unwrap();
        let new = NewInstance {
            name: "Forged".into(),
            game: "1.21.11".into(),
            loader: Some(InstanceLoader {
                kind: LoaderKind::Fabric,
                version: None,
            }),
        };
        let id = create(&paths, &new, 0).unwrap().id;
        let dir = paths.instance(&id);
        std::fs::create_dir_all(dir.join("mods")).unwrap();
        let file = "hengst-mod-0.0.7+1.21.11.jar";
        std::fs::write(dir.join("mods").join(file), b"PK my own build").unwrap();
        let entry = BookEntry {
            provider: Provider::Companion,
            project_id: hengst_core::companion::PROJECT_ID.into(),
            version_id: "0.0.7".into(),
            title: "Hengst".into(),
            file_name: file.into(),
            sha1: None,
            sha512: Some(recorded_sha512.into()),
            enabled: true,
            explicit: true,
            installed_at: 1,
            requires: vec![],
            published: None,
        };
        let book = serde_json::json!({ "format": 1, "entries": [entry] });
        std::fs::write(dir.join(BOOK_FILE), book.to_string()).unwrap();
        (root, paths, id)
    }

    #[test]
    fn companion_remove_keeps_a_jar_the_launcher_did_not_ship() {
        let (root, paths, id) = instance_with_forged_entry("forged", &"a".repeat(128));
        let own = paths
            .instance(&id)
            .join("mods")
            .join("hengst-mod-0.0.7+1.21.11.jar");
        let known = shipped_jar_hashes(&paths, &id).unwrap();
        let err = hengst_core::companion::remove(&paths, &id, &|p| delete_companion_jar(p, &known))
            .unwrap_err()
            .to_string();
        assert!(err.contains("delete it by hand"), "{err}");
        assert_eq!(std::fs::read(&own).unwrap(), b"PK my own build");
        std::fs::remove_dir_all(&root).unwrap();

        // The file the book recorded (same SHA-512) is the launcher's: it goes.
        let recorded = hengst_core::download::sha512_hex(b"PK my own build");
        let (root, paths, id) = instance_with_forged_entry("recorded", &recorded);
        let known = shipped_jar_hashes(&paths, &id).unwrap();
        hengst_core::companion::remove(&paths, &id, &|p| delete_companion_jar(p, &known)).unwrap();
        assert!(!paths
            .instance(&id)
            .join("mods")
            .join("hengst-mod-0.0.7+1.21.11.jar")
            .exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// A temp folder with a small stand-in jar per supported game, named for `version`.
    fn dist_with_jars(name: &str, version: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hengst-cli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (game, _) in hengst_core::perf::bench::SUPPORTED {
            let file = hengst_core::companion::file_name(version, game);
            std::fs::write(dir.join(file), format!("PK jar for {game}")).unwrap();
        }
        dir
    }

    #[test]
    fn manifest_command_matches_the_schema() {
        use hengst_core::companion::{file_name, Manifest, URL_PREFIX};
        use hengst_core::download::sha512_hex;
        let dist = dist_with_jars("manifest-ok", "0.9.0");
        let text = release_manifest(&dist, "0.9.0").unwrap();
        // The launcher's own check accepts it: it can be copied into data/companion-mod.json.
        let manifest = Manifest::from_json(&text).unwrap();
        assert_eq!(manifest.mod_version(), "0.9.0");
        assert_eq!(manifest.entries().len(), 3);
        for (game, loader) in hengst_core::perf::bench::SUPPORTED {
            let e = manifest.entry(game, loader).unwrap();
            let bytes = std::fs::read(dist.join(file_name("0.9.0", game))).unwrap();
            assert_eq!(e.file, file_name("0.9.0", game));
            assert_eq!(e.size, bytes.len() as u64);
            assert_eq!(e.sha512, sha512_hex(&bytes));
            assert_eq!(e.url, format!("{URL_PREFIX}0.9.0/{}", e.file));
            assert_eq!(e.api, hengst_core::perf::bench::api_project(loader));
        }
        // Same layout and key order as data/companion-mod.json.
        assert!(
            text.starts_with("{\n  \"schema\": 1,\n  \"modVersion\": \"0.9.0\",\n  \"entries\": [")
        );
        let first = text.find("\"game\"").unwrap();
        let order = [
            "\"loader\"",
            "\"file\"",
            "\"size\"",
            "\"sha512\"",
            "\"url\"",
            "\"api\"",
        ];
        let mut at = first;
        for key in order {
            let next = text[at..].find(key).unwrap() + at;
            assert!(next > at, "{key} out of order");
            at = next;
        }
        std::fs::remove_dir_all(&dist).unwrap();
    }

    #[test]
    fn manifest_command_refuses_a_wrong_version_in_the_file_name() {
        let dist = dist_with_jars("manifest-wrong", "0.8.0");
        let err = release_manifest(&dist, "0.9.0").unwrap_err().to_string();
        assert!(err.contains("hengst-mod-0.8.0+"), "{err}");
        std::fs::remove_dir_all(&dist).unwrap();

        // A stray jar next to the three is refused too, and so is a version that is not x.y.z.
        let dist = dist_with_jars("manifest-extra", "0.9.0");
        std::fs::write(dist.join("hengst-mod-0.8.0+1.21.11.jar"), b"PK old").unwrap();
        let err = release_manifest(&dist, "0.9.0").unwrap_err().to_string();
        assert!(err.contains("hengst-mod-0.8.0+1.21.11.jar"), "{err}");
        std::fs::remove_dir_all(&dist).unwrap();

        // One of the three missing.
        let dist = dist_with_jars("manifest-missing", "0.9.0");
        std::fs::remove_file(dist.join("hengst-mod-0.9.0+26.3.jar")).unwrap();
        let err = release_manifest(&dist, "0.9.0").unwrap_err().to_string();
        assert!(err.contains("missing hengst-mod-0.9.0+26.3.jar"), "{err}");
        std::fs::remove_dir_all(&dist).unwrap();

        let dist = dist_with_jars("manifest-bad-version", "0.9.0");
        assert!(release_manifest(&dist, "0.09.0").is_err());
        assert!(release_manifest(&dist, "v0.9.0").is_err());
        std::fs::remove_dir_all(&dist).unwrap();

        assert!(Cli::try_parse_from([
            "hengst",
            "companion",
            "manifest",
            "--dist",
            "mod/dist",
            "--version",
            "0.9.0"
        ])
        .is_ok());
    }

    #[test]
    fn profile_lines_are_plain_text() {
        let s = |reason| Skipped {
            slot: "sodium".into(),
            title: "Sodium".into(),
            reason,
        };
        assert_eq!(
            skipped_line(&s(SkipReason::Conflict {
                with: "Opti\u{1b}[31mFine.jar".into()
            })),
            "  skipped Sodium: conflicts with Opti\u{fffd}[31mFine.jar"
        );
        assert_eq!(
            skipped_line(&s(SkipReason::NotAvailable)),
            "  skipped Sodium: no version for this game version and loader"
        );
        assert_eq!(
            skipped_line(&s(SkipReason::Installed)),
            "  skipped Sodium: already installed"
        );
        assert_eq!(
            skipped_line(&s(SkipReason::Blocked)),
            "  skipped Sodium: its author allows downloads on CurseForge only"
        );
        assert_eq!(megabytes(1_572_864), "1.5 MB");
    }

    #[test]
    fn nothing_is_written_without_a_yes_even_for_an_empty_plan() {
        // An empty plan (Vanilla, or every slot left out) still writes `instance.json`: it asks.
        for (files, answer, expected) in [
            (0, "", false),
            (0, "n\n", false),
            (0, "y\n", true),
            (3, "", false),
            (3, "yes\n", true),
        ] {
            assert_eq!(
                go_ahead(files, 1024, false, &mut answer.as_bytes()),
                expected,
                "{files} {answer:?}"
            );
        }
        assert!(go_ahead(0, 0, true, &mut "".as_bytes()));
        assert!(go_ahead(3, 0, true, &mut "n\n".as_bytes()));
    }

    #[test]
    fn a_later_plan_that_fails_says_what_was_installed() {
        assert_eq!(
            partial_failure(4, 5),
            "installed 4 of 5 files before the error; the profile was not recorded. \
             Run the command again to install the rest: installed mods are skipped"
        );
    }

    #[test]
    fn prerelease_slots_get_a_note() {
        let p = |version_type| Prerelease {
            slot: "starlight".into(),
            title: "ScalableLux".into(),
            version: "0.3.0-alpha\u{1b}[2J".into(),
            version_type,
        };
        assert_eq!(
            prerelease_line(&p(VersionType::Alpha)),
            "  note: ScalableLux has no stable release for this game version and loader; using alpha 0.3.0-alpha\u{fffd}[2J"
        );
        assert_eq!(
            prerelease_line(&p(VersionType::Beta)),
            "  note: ScalableLux has no stable release for this game version and loader; using beta 0.3.0-alpha\u{fffd}[2J"
        );
    }

    #[test]
    fn bench_arguments_parse() {
        let cli = Cli::try_parse_from([
            "hengst",
            "bench",
            "--game",
            "1.8.9",
            "--loader",
            "legacy-fabric",
            "--profiles",
            "max-fps,vanilla",
            "--runs",
            "2",
            "--mod-jar",
            "C:/m/h+1.8.9.jar",
            "--gc",
            "zgc",
            "--hud",
            "off,default",
        ])
        .unwrap();
        let Cmd::Bench {
            loader,
            profiles,
            runs,
            hud,
            gc,
            offline,
            ..
        } = cli.cmd
        else {
            panic!("not bench");
        };
        assert_eq!(loader, LoaderKind::LegacyFabric);
        assert_eq!(profiles, [ProfileId::MaxFps, ProfileId::Vanilla]);
        assert_eq!(hud, [Hud::Off, Hud::Default]);
        assert_eq!((runs, gc, offline), (2, GcMode::Zgc, None));
        let defaults = Cli::try_parse_from([
            "hengst",
            "bench",
            "--game",
            "26.3",
            "--loader",
            "fabric",
            "--mod-jar",
            "j.jar",
        ])
        .unwrap();
        let Cmd::Bench {
            profiles,
            runs,
            hud,
            ..
        } = defaults.cmd
        else {
            panic!("not bench");
        };
        assert_eq!(profiles, ProfileId::ALL);
        assert_eq!(runs, 3);
        assert_eq!(hud, [Hud::Off]);
        for bad in [
            &["--hud", "on"][..],
            &["--runs", "0"][..],
            &["--profiles", "fast"][..],
            &["--loader", "forge2"][..],
        ] {
            let mut args = vec![
                "hengst",
                "bench",
                "--game",
                "26.3",
                "--loader",
                "fabric",
                "--mod-jar",
                "j.jar",
            ];
            args.extend_from_slice(bad);
            assert!(Cli::try_parse_from(args).is_err(), "{bad:?}");
        }
        assert!(Cli::try_parse_from(["hengst", "bench", "--game", "26.3"]).is_err());
        // Without --mod-jar the run takes the shipped jar.
        let shipped =
            Cli::try_parse_from(["hengst", "bench", "--game", "26.3", "--loader", "fabric"])
                .unwrap();
        assert!(matches!(shipped.cmd, Cmd::Bench { mod_jar: None, .. }));
    }

    #[test]
    fn launch_account_and_offline_conflict() {
        assert!(Cli::try_parse_from([
            "hengst",
            "launch",
            "1.8.9",
            "--account",
            "a",
            "--offline",
            "b"
        ])
        .is_err());
        assert!(Cli::try_parse_from(["hengst", "accounts", "use", "Steve"]).is_ok());
        assert!(Cli::try_parse_from(["hengst", "logout", "Steve"]).is_ok());
        Cli::command().debug_assert();
    }

    #[test]
    fn parses_loader_options() {
        let cli = Cli::try_parse_from([
            "hengst",
            "launch",
            "1.20.1",
            "--loader",
            "forge",
            "--loader-version",
            "47.4.28",
        ])
        .unwrap();
        match cli.cmd {
            Cmd::Launch {
                version,
                loader,
                loader_version,
                ..
            } => {
                assert_eq!(version, "1.20.1");
                assert_eq!(loader, Some(LoaderKind::Forge));
                assert_eq!(loader_version.as_deref(), Some("47.4.28"));
            }
            _ => panic!("expected launch"),
        }
    }

    #[test]
    fn resolve_only_needs_no_account_and_refuses_launch_options() {
        let cli = Cli::try_parse_from([
            "hengst",
            "launch",
            "latest",
            "--loader",
            "fabric",
            "--resolve-only",
        ])
        .unwrap();
        match cli.cmd {
            Cmd::Launch { resolve_only, .. } => assert!(resolve_only),
            _ => panic!("expected launch"),
        }
        for extra in [
            &["--offline", "Dev"][..],
            &["--account", "Steve"],
            &["--dry-run"],
            &["--java", "java.exe"],
            &["--memory", "1024"],
            &["--instance", "x"],
        ] {
            let mut args = vec!["hengst", "launch", "1.21.11", "--resolve-only"];
            args.extend_from_slice(extra);
            assert!(Cli::try_parse_from(&args).is_err(), "{extra:?}");
        }
    }

    /// The start options of `launch`: memory, collector and priority.
    fn launch_flags(extra: &[&str]) -> Result<(Memory, GcMode, Priority), clap::Error> {
        let mut args = vec!["hengst", "launch", "1.21.11"];
        args.extend_from_slice(extra);
        match Cli::try_parse_from(&args)?.cmd {
            Cmd::Launch {
                memory,
                gc,
                priority,
                ..
            } => Ok((memory, gc, priority)),
            _ => panic!("expected launch"),
        }
    }

    #[test]
    fn memory_auto_is_the_default() {
        assert_eq!(
            launch_flags(&[]).unwrap(),
            (Memory::Auto, GcMode::Auto, Priority::Normal)
        );
        assert_eq!(launch_flags(&["--memory", "auto"]).unwrap().0, Memory::Auto);
    }

    #[test]
    fn memory_accepts_a_number() {
        assert_eq!(
            launch_flags(&["--memory", "4096"]).unwrap().0,
            Memory::Mb(4096)
        );
        for bad in ["256", "70000", "4g", "-1", ""] {
            assert!(launch_flags(&["--memory", bad]).is_err(), "{bad:?}");
        }
        assert_eq!(
            launch_flags(&["--gc", "zgc", "--priority", "above-normal"]).unwrap(),
            (Memory::Auto, GcMode::Zgc, Priority::AboveNormal)
        );
        assert_eq!(launch_flags(&["--gc", "none"]).unwrap().1, GcMode::None);
        for bad in [
            &["--gc", "shenandoah"][..],
            &["--priority", "high"],
            &["--priority", "realtime"],
        ] {
            assert!(launch_flags(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn resolve_only_conflicts_with_gc_and_priority() {
        for extra in [
            &["--gc", "g1"][..],
            &["--priority", "normal"],
            &["--memory", "auto"],
        ] {
            let mut args = vec!["hengst", "launch", "1.21.11", "--resolve-only"];
            args.extend_from_slice(extra);
            assert!(Cli::try_parse_from(&args).is_err(), "{extra:?}");
        }
    }

    #[test]
    fn a_resolution_is_one_json_line() {
        let vanilla = Resolution {
            game: "1.21.11".into(),
            loader: None,
            loader_list_from_cache: false,
        };
        assert_eq!(
            resolution_line(&vanilla),
            r#"{"game":"1.21.11","loader":null}"#
        );
        let fabric = Resolution {
            game: "1.21.11".into(),
            loader: Some(ResolvedLoader {
                kind: LoaderKind::LegacyFabric,
                version: LoaderVersion {
                    id: "0.17.3".into(),
                    maven: "net.fabricmc:fabric-loader:0.17.3".into(),
                    stable: true,
                },
            }),
            loader_list_from_cache: true,
        };
        assert_eq!(
            resolution_line(&fabric),
            r#"{"game":"1.21.11","loader":{"kind":"legacy-fabric","version":"0.17.3","stable":true}}"#
        );
    }

    #[test]
    fn loader_defaults_to_none() {
        let cli = Cli::try_parse_from(["hengst", "launch", "1.20.1"]).unwrap();
        match cli.cmd {
            Cmd::Launch {
                loader,
                loader_version,
                ..
            } => {
                assert_eq!(loader, None);
                assert_eq!(loader_version, None);
            }
            _ => panic!("expected launch"),
        }
    }

    #[test]
    fn loader_version_needs_loader() {
        assert!(
            Cli::try_parse_from(["hengst", "launch", "1.20.1", "--loader-version", "1"]).is_err()
        );
    }

    #[test]
    fn rejects_unknown_loader() {
        let err = Cli::try_parse_from(["hengst", "launch", "1.8.9", "--loader", "ornithe"])
            .err()
            .expect("unknown loader must be rejected")
            .to_string();
        assert!(
            err.contains("unknown loader 'ornithe' (expected fabric, quilt, legacy-fabric, neoforge or forge)"),
            "{err}"
        );
    }

    #[test]
    fn parses_loaders_command() {
        let cli =
            Cli::try_parse_from(["hengst", "loaders", "quilt", "1.21.11", "--limit", "5"]).unwrap();
        match cli.cmd {
            Cmd::Loaders {
                loader,
                version,
                limit,
            } => {
                assert_eq!(loader, LoaderKind::Quilt);
                assert_eq!(version, "1.21.11");
                assert_eq!(limit, 5u64);
            }
            _ => panic!("expected loaders"),
        }
        let cli = Cli::try_parse_from(["hengst", "loaders", "fabric", "1.21.11"]).unwrap();
        match cli.cmd {
            Cmd::Loaders { limit, .. } => assert_eq!(limit, 20u64),
            _ => panic!("expected loaders"),
        }
    }

    fn resolved(id: &str, stable: bool) -> ResolvedLoader {
        ResolvedLoader {
            kind: LoaderKind::Quilt,
            version: LoaderVersion {
                id: id.into(),
                maven: id.into(),
                stable,
            },
        }
    }

    #[test]
    fn notes_only_unrequested_unstable_picks() {
        assert_eq!(
            unstable_note(None, &resolved("0.31.0-beta.6", false), "1.21.11").as_deref(),
            Some("note: no stable quilt release for Minecraft 1.21.11, using 0.31.0-beta.6")
        );
        assert_eq!(
            unstable_note(None, &resolved("0.30.2", true), "1.21.11"),
            None
        );
        assert_eq!(
            unstable_note(
                Some("0.31.0-beta.6"),
                &resolved("0.31.0-beta.6", false),
                "1.21.11"
            ),
            None
        );
    }

    #[test]
    fn note_lookup_only_for_unrequested_unstable_picks() {
        assert!(note_applies(None, &resolved("0.31.0-beta.6", false)));
        assert!(!note_applies(None, &resolved("0.30.2", true)));
        assert!(!note_applies(Some("1"), &resolved("1", false)));
    }

    #[test]
    fn rejects_zero_limit() {
        assert!(
            Cli::try_parse_from(["hengst", "loaders", "fabric", "1.21.11", "--limit", "0"])
                .is_err()
        );
    }

    #[test]
    fn printable_replaces_every_control_character() {
        assert_eq!(printable("1.21.11 Pre-Release 1"), "1.21.11 Pre-Release 1");
        assert_eq!(
            printable("a\u{1b}[31mb\u{7}c\u{7f}d\u{9b}2Je\nf\tg\u{0}"),
            "a\u{fffd}[31mb\u{fffd}c\u{fffd}d\u{fffd}2Je\u{fffd}f\u{fffd}g\u{fffd}"
        );
        assert_eq!(printable("Größe x"), "Größe x");
    }

    /// Bidi controls are not control characters, but they reorder what the terminal shows: they
    /// are dropped.
    #[test]
    fn printable_drops_bidi_controls() {
        let bidi = "a\u{202a}b\u{202b}c\u{202c}d\u{202d}e\u{202e}f\u{2066}g\u{2067}h\u{2068}i\u{2069}j\u{200e}k\u{200f}l\u{61c}m";
        assert_eq!(printable(bidi), "abcdefghijklm");
        // Ordinary right-to-left text stays.
        assert_eq!(printable("שלום"), "שלום");
    }

    /// The dry run prints the Java path and every argument through `printable`: an instance or
    /// version name inside them cannot steer the terminal.
    #[test]
    fn dry_run_lines_are_printable() {
        let lines = dry_run_lines(
            std::path::Path::new("C:\\java\u{1b}[2J\\bin\\java.exe"),
            &["--gameDir".into(), "x\u{202e}y\u{7}".into()],
        );
        assert_eq!(
            lines,
            [
                "C:\\java\u{fffd}[2J\\bin\\java.exe",
                "  --gameDir",
                "  xy\u{fffd}"
            ]
        );
    }

    #[test]
    fn remote_text_reaches_the_terminal_without_control_characters() {
        let bad = "0.1\u{1b}]0;title\u{7}";
        let clean = |lines: &[String]| lines.iter().all(|l| !l.chars().any(char::is_control));
        let v = LoaderVersion {
            id: bad.into(),
            maven: bad.into(),
            stable: false,
        };
        assert!(clean(&loader_lines(std::slice::from_ref(&v), 5, bad)));
        assert!(clean(&loader_notes(
            None,
            &resolved(bad, false),
            true,
            Some("1\u{1b}c")
        )));
        let err = anyhow::Error::from(hengst_core::Error::UnsafePath(bad.into()));
        let text = error_text(&err.context("resolving the loader"));
        assert!(
            !text.replace('\n', "").chars().any(char::is_control),
            "{text:?}"
        );
        assert!(text.starts_with("Error: resolving the loader"), "{text}");
        assert!(text.contains("0.1\u{fffd}]0;title\u{fffd}"), "{text}");
    }

    #[test]
    fn loader_notes_are_the_cache_note_then_the_unstable_note() {
        let r = resolved("0.31.0-beta.6", false);
        assert_eq!(
            loader_notes(None, &r, true, Some("1.21.11")),
            [
                "note: the quilt version service is unreachable; picked 0.31.0-beta.6 from the last saved list",
                "note: no stable quilt release for Minecraft 1.21.11, using 0.31.0-beta.6",
            ]
        );
        // No game id (its lookup failed or was not needed): only the cache note.
        assert_eq!(loader_notes(None, &r, true, None).len(), 1);
        assert!(loader_notes(None, &resolved("0.30.2", true), false, Some("1.21.11")).is_empty());
    }

    #[test]
    fn formats_loader_lines() {
        let v = |id: &str, stable| LoaderVersion {
            id: id.into(),
            maven: id.into(),
            stable,
        };
        let list = [v("0.31.0-beta.6", false), v("0.30.2", true)];
        let lines = loader_lines(&list, 20, "0.30.2");
        assert_eq!(lines[0], format!("{:<24} unstable", "0.31.0-beta.6"));
        assert_eq!(lines[1], format!("{:<24} stable (default)", "0.30.2"));
        assert_eq!(loader_lines(&list, 1, "0.30.2").len(), 1);
    }
}
