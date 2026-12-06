use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("request to {url} failed: {source}")]
    Http {
        url: String,
        #[source]
        source: reqwest::Error,
    },
    #[error("request to {url} returned HTTP {status}")]
    Status { url: String, status: u16 },
    #[error("checksum mismatch for {path}: expected {expected}, got {actual}")]
    Checksum {
        path: PathBuf,
        expected: String,
        actual: String,
    },
    #[error("unsafe path from metadata: {0}")]
    UnsafePath(String),
    #[error("unknown Minecraft version: {0}")]
    UnknownVersion(String),
    #[error("no Java runtime '{component}' available for {platform}")]
    NoRuntime { component: String, platform: String },
    #[error("offline accounts can only start the game in development builds (cargo feature dev-offline)")]
    OfflineLaunchDisabled,
    #[error("no {loader} versions available for Minecraft {game}{}", hint_suffix(.hint))]
    NoLoaderVersions {
        loader: String,
        game: String,
        /// A likely reason the launcher can tell without asking anything.
        hint: Option<crate::loaders::LoaderHint>,
    },
    #[error("{loader} {version} is not available for Minecraft {game} (see `hengst loaders {loader} {game}`)")]
    UnknownLoaderVersion {
        loader: String,
        game: String,
        version: String,
    },
    #[error("{loader} for Minecraft {game} is not supported ({reason})")]
    LoaderUnsupported {
        loader: String,
        game: String,
        reason: String,
    },
    #[error("{path} is missing, damaged or cannot be verified, and {url} cannot be reached: the launcher is offline or the server is unreachable ({source})")]
    Offline {
        path: PathBuf,
        url: String,
        #[source]
        source: reqwest::Error,
    },
    #[error(
        "{url} sends more than {limit} bytes, which is more than the launcher accepts from it"
    )]
    TooLarge { url: String, limit: usize },
    #[error("checksum file {url} does not contain a SHA-1")]
    InvalidChecksumFile { url: String },
    #[error("no checksum available for {url}; refusing to download it unverified")]
    NoChecksum { url: String },
    #[error("loader profile inherits from {found}, expected {expected}")]
    ParentMismatch { expected: String, found: String },
    #[error("{version} uses the launch argument placeholder ${{{key}}}, which the launcher does not know")]
    UnknownPlaceholder { version: String, key: String },
    #[error("invalid loader installer: {0}")]
    Installer(String),
    #[error("cannot replace {dir}: this game version appears to be running already, close it and try again")]
    NativesInUse { dir: PathBuf },
    #[error("loader install failed: {0}")]
    InstallFailed(String),
    #[error("loader installer step {jar} failed with exit code {code}, see {log}")]
    Processor {
        jar: String,
        code: i32,
        log: PathBuf,
    },
    #[error("another install of {label} is still running after {waited_secs} s (lock {}); try again later", .lock.display())]
    LockTimeout {
        label: String,
        waited_secs: u64,
        lock: PathBuf,
    },
    #[error("instance {id} does not exist")]
    InstanceNotFound { id: String },
    #[error("instance folder {id} already exists")]
    InstanceExists { id: String },
    #[error("instance {id} was saved by a newer Hengst Client (format {format})")]
    InstanceFormatTooNew { id: String, format: u32 },
    #[error("invalid instance name: {0}")]
    InvalidInstanceName(String),
    #[error("instance {id} cannot be read: {reason}")]
    InstanceUnreadable { id: String, reason: String },
    #[error("instance folder {id} is a link, which the launcher does not follow")]
    InstanceLinked { id: String },
    #[error("the game of instance {id} is running; close it first")]
    InstanceRunning { id: String },
    #[error("instance {id} was only partly moved to the Recycle Bin")]
    InstancePartlyMoved { id: String },
    #[error("moving instance {id} to the Recycle Bin failed, and what it left behind could not be checked")]
    InstanceMoveUnknown { id: String },
    #[error("the operation was cancelled")]
    Cancelled,
    #[error("this instance has no mod loader; mods need Fabric, Quilt, Legacy Fabric, Forge or NeoForge")]
    ContentNeedsLoader,
    #[error("{provider} is not available in this build")]
    ContentUnavailable { provider: crate::content::Provider },
    #[error("{provider} is limiting requests right now; try again in a moment")]
    RateLimited { provider: crate::content::Provider },
    #[error("no version of {project} fits the game version and loader of this instance")]
    NoCompatibleVersion { project: String },
    #[error("{project} is incompatible with the installed {with}")]
    IncompatibleContent { project: String, with: String },
    #[error("{project} may only be downloaded on CurseForge itself")]
    DistributionBlocked { project: String },
    #[error(
        "{project} needs more than {limit} files at once, which the launcher does not install"
    )]
    TooManyDependencies { project: String, limit: usize },
    #[error("a file named {file} is already in the mods folder; it is left as it is")]
    ContentFileExists { file: String },
    #[error("{file} is not in the mods folder")]
    ContentNotFound { file: String },
    #[error("invalid modpack: {0}")]
    PackInvalid(String),
    #[error("the modpack wants a file from {host}, which is not an allowed download host")]
    PackHostRefused { host: String },
    #[error("the modpack is larger than the launcher accepts")]
    PackTooLarge,
    #[error("the modpack needs {name}, which the launcher does not support")]
    PackUnsupportedLoader { name: String },
    /// The profile data is invalid. The text is fixed and never quotes the data.
    #[error("the performance profile data is invalid: {0}")]
    ProfileData(String),
    #[error("this instance has no mod loader; performance profiles other than Vanilla need one")]
    ProfileNeedsLoader,
    #[error("no performance profile covers {loader} for game version {game}")]
    ProfileNoRange { game: String, loader: String },
    #[error("the Windows graphics preference could not be changed: {0}")]
    GpuPreference(String),
    #[error("the benchmark run is invalid: {0}")]
    BenchInvalid(String),
    #[error("benchmarks are not supported for {loader} on game version {game}")]
    BenchUnsupported { game: String, loader: String },
    /// The companion mod data is invalid. The text is fixed and never quotes the data.
    #[error("the Hengst mod data is invalid: {0}")]
    CompanionData(String),
    #[error("the Hengst mod is not available for {loader} on game version {game}")]
    CompanionUnsupported { game: String, loader: String },
    #[error("{file} in the mods folder is a Hengst mod added by hand; remove it first so that two copies never load")]
    CompanionManualCopy { file: String },
    /// The text is fixed and never quotes the archive's content.
    #[error("invalid backup: {0}")]
    BackupInvalid(String),
    #[error("the backup is larger than the launcher accepts")]
    BackupTooLarge,
    #[error("there is no backup named {name} for this instance")]
    BackupNotFound { name: String },
    #[error("backup {name} was made of an earlier instance with this id, not of the current one; restoring it needs its own confirmation")]
    BackupOtherInstance { name: String },
    #[error("not enough free disk space: {needed_mb} MiB needed, {free_mb} MiB free")]
    NotEnoughSpace { needed_mb: u64, free_mb: u64 },
    /// The text is fixed and never quotes the foreign files' content.
    #[error("cannot import: {0}")]
    ImportInvalid(String),
    #[error("the folder to import is larger than the launcher accepts")]
    ImportTooLarge,
    /// A `servers.dat` or the favorites file. The text is fixed and never quotes the file.
    #[error("the server list is invalid: {0}")]
    ServerListInvalid(String),
    #[error("invalid server address; use host, host:port or [IPv6]:port")]
    ServerAddressInvalid,
    #[error("there is no server {address} in this list")]
    ServerNotFound { address: String },
    #[error("the server cannot be reached")]
    ServerUnreachable,
    #[error("the server did not answer in time")]
    ServerTimeout,
    /// The text is fixed and never quotes the server's answer.
    #[error("the server sent an answer the launcher cannot read: {0}")]
    ServerAnswerInvalid(String),
    #[error("the server sent more than the launcher accepts")]
    ServerAnswerTooLarge,
    #[error("joining a server at start is not supported for game version {game}")]
    JoinUnsupported { game: String },
    /// The text is fixed and never quotes the file.
    #[error("invalid skin: {0}")]
    SkinInvalid(String),
    #[error("skins and capes need a Microsoft account")]
    SkinsNeedMicrosoft,
    #[error("the profile service is limiting requests right now; try again in a moment")]
    SkinsRateLimited,
    #[error("Windows Credential Manager error: {0}")]
    CredentialStore(String),
    #[error(transparent)]
    Auth(#[from] crate::auth::AuthError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Zip(#[from] zip::result::ZipError),
}

fn hint_suffix(hint: &Option<crate::loaders::LoaderHint>) -> String {
    hint.map(|h| format!(" ({h})")).unwrap_or_default()
}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_timeout_and_cancel_keep_their_texts() {
        let e = Error::LockTimeout {
            label: "forge for Minecraft 1.20.1".into(),
            waited_secs: 600,
            lock: PathBuf::from("C:/h/tmp/x.lock"),
        };
        assert_eq!(
            e.to_string(),
            "another install of forge for Minecraft 1.20.1 is still running after 600 s (lock C:/h/tmp/x.lock); try again later"
        );
        assert_eq!(Error::Cancelled.to_string(), "the operation was cancelled");
    }
}
