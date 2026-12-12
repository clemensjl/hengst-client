use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

/// What went wrong, as a stable code the web view translates. Later tasks add the codes of their
/// own commands (browser login, instances, busy states).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    Internal,
    /// A value the user or the web view sent is not acceptable; `params.field` names it.
    InvalidInput,
    Network,
    Offline,
    ServerError,
    ChecksumMismatch,
    UnsafeData,
    UnknownVersion,
    NoJavaRuntime,
    OfflineAccountBlocked,
    NoLoaderVersions,
    UnknownLoaderVersion,
    LoaderUnsupported,
    InstallerInvalid,
    InstallFailed,
    InstallStepFailed,
    NativesInUse,
    LockTimeout,
    CredentialStore,
    /// No Microsoft client id in this build. It cannot happen in a build of this repository (the id is
    /// built in and an empty override falls back to it); the state exists for forks that remove
    /// the id. DESIGN.md 11.6 describes the "build without client id" block.
    MissingClientId,
    AppMisconfigured,
    AppNotApproved,
    LoginDeclined,
    LoginExpired,
    DeviceCodeExpired,
    BrowserLoginTimedOut,
    /// The core could not listen on the loopback address; the sign-in dialog offers the code instead.
    LoopbackUnavailable,
    /// `params.code` is the sanitized `error` of the authorization response.
    BrowserLoginFailed,
    NoXboxAccount,
    XboxRegionBlocked,
    XboxAdultVerification,
    XboxChildAccount,
    XboxRefused,
    GameNotOwned,
    NoProfile,
    AccountNotFound,
    NoAccount,
    Cancelled,
    FileSystem,
    /// The system refused to open a link in the browser (`open_url`).
    OpenFailed,
    /// No instance with this id (also: an id that is not a folder name at all); `params.id`.
    InstanceNotFound,
    /// Every folder name for this version is taken; `params.id` is the first one.
    InstanceExists,
    /// Saved by a newer build; `params.id` and `params.format`.
    InstanceFormatTooNew,
    InvalidInstanceName,
    /// The instance's file is damaged or cannot be read; `params.id`.
    InstanceUnreadable,
    /// The instance's folder is a link (junction or symlink), which the app does not follow;
    /// `params.id`.
    InstanceLinked,
    /// A failed move to the Recycle Bin took part of the instance with it; `params.id`.
    RecycleBinPartial,
    /// The Recycle Bin did not take the folder (too large for it, a drive without one, the
    /// Windows setting "Don't move files to the Recycle Bin", the folder in use). Nothing was
    /// deleted; `params.id` and `params.reason` (`tooLarge`, `binOff`, `noBin`, `inUse`, `other`, `unchecked`).
    RecycleBinFailed,
    /// The folder is gone, but Windows did not report putting it into the Recycle Bin and the app
    /// did not find it there: it may have been removed permanently. `params.id`.
    RecycleBinUnconfirmed,
    /// The Recycle Bin call did not report a result (it timed out or stopped unexpectedly). The
    /// folder may be gone, partly moved or untouched; nothing is claimed. `params.id`.
    RecycleBinUnknown,
    /// An earlier Recycle Bin call has not ended; this call started nothing. `params.id`.
    RecycleBinPending,
    /// The instance is being prepared or runs; it cannot be deleted now. `params.id`.
    InstanceRunning,
    /// The Java path cannot be used: chosen in the dialog (`params.reason`: `location`, `name`,
    /// `missing`, `notStarted`) or stored and refused when a game starts (then with the action
    /// `openSettings`). The path itself is never in the error.
    JavaInvalid,
    /// Another create or delete of an instance is in progress, or (`play`) a game is already being
    /// prepared or running: one game at a time. Also: a content operation already runs on this
    /// instance (one at a time per instance), or `play` while one does.
    Busy,
    /// The instance has no mod loader: no mod search or install.
    ContentNeedsLoader,
    /// This build has no access to the provider (CurseForge without API key); `params.provider`.
    ContentUnavailable,
    /// The platform limits requests right now; `params.provider`. Action `retry`.
    RateLimited,
    /// No version of `params.project` fits the instance's game version and loader.
    NoCompatibleVersion,
    /// `params.project` is incompatible with the installed or planned `params.with`.
    IncompatibleContent,
    /// `params.project` may only be downloaded on CurseForge itself.
    DistributionBlocked,
    /// `params.project` needs more than `params.limit` files at once.
    TooManyDependencies,
    /// A file named `params.file` is already in the mods folder and is left as it is.
    ContentFileExists,
    /// `params.file` is not in the mods folder (or not in the list the web view was given).
    ContentNotFound,
    /// The `.mrpack` file is damaged, not a modpack, or changed since its preview.
    PackInvalid,
    /// The modpack wants a file from `params.host`, which is not an allowed download host.
    PackHostRefused,
    /// The modpack is larger than the launcher accepts.
    PackTooLarge,
    /// The modpack needs `params.name` (a loader), which the launcher does not support.
    PackUnsupportedLoader,
    /// A performance profile other than Vanilla was asked for an instance without a mod loader.
    ProfileNeedsLoader,
    /// No performance profile covers `params.loader` for game version `params.game`.
    ProfileNoRange,
    /// The Windows graphics preference for Java could not be changed.
    GpuPreference,
    /// A Hengst mod jar `params.file` was put into the mods folder by hand; the shipped one is not
    /// installed next to it.
    CompanionManualCopy,
    /// This build has no Hengst mod for `params.loader` on game version `params.game`.
    CompanionUnsupported,
    /// The backup is damaged, unsafe, of another instance or from a newer build; nothing was
    /// changed. The reason is in the detail only.
    BackupInvalid,
    /// The backup (or the instance to back up) is larger than the launcher accepts.
    BackupTooLarge,
    /// The named backup is not one of the instance's own (any more).
    BackupNotFound,
    /// The backup was made of an earlier instance with the same id; restoring it needs
    /// `otherInstance`.
    BackupOtherInstance,
    /// The drive lacks space: `params.neededMb` and `params.freeMb` (whole MiB).
    NotEnoughSpace,
    /// A folder to import from another launcher was refused; nothing was copied. `params.reason`
    /// (optional) is one of `tooBroad`, `changed`, `version`, `loader`, `latestProfile`,
    /// `profileFolder`, `unreadable`, `missing`; the core's English reason is in the detail.
    ImportInvalid,
    /// The folder to import has more or larger files than the launcher accepts.
    ImportTooLarge,
    /// A server list (`servers.dat` of an instance or the launcher's favorites) cannot be read or
    /// is full. The reason is in the detail only.
    ServerListInvalid,
    /// Not a server address the launcher can use (host name or IP address, optional port).
    ServerAddressInvalid,
    /// The address is not in the instance's list or the favorites (any more).
    ServerNotFound,
    /// The server could not be reached (no such name, refused, no route).
    ServerUnreachable,
    /// The server did not answer in time.
    ServerTimeout,
    /// The server's answer could not be read (damaged, not a status, too large).
    ServerAnswerInvalid,
    /// Joining a server at start does not work for game version `params.game`.
    JoinUnsupported,
    /// The skin file was refused (not a PNG, not 64 x 64 or 64 x 32 pixels, larger than 24 KiB,
    /// an unknown cape). The core's English reason is in the detail only.
    SkinInvalid,
    /// Skins and capes need a Microsoft account.
    SkinsNeedMicrosoft,
    /// The skin service asks to wait before the next change.
    SkinsRateLimited,
}

/// A page the web view may ask the app to open. The addresses are fixed in Rust (`open::resolve_url`);
/// JavaScript never supplies a URL.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum UrlTarget {
    Repository,
    SignInHelp,
    XboxSignup,
    MinecraftProfile,
    DeviceLogin,
    BuildHelp,
    /// The page of a project on Modrinth or CurseForge; the address is built in Rust from the
    /// checked slug (`open::project_page_url`).
    ProjectPage {
        provider: crate::dto::content::ProviderDto,
        slug: String,
    },
}

/// The one thing the user can do about an error, besides trying again on their own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ErrorAction {
    Retry,
    SignIn,
    OpenUrl {
        target: UrlTarget,
    },
    OpenSettings,
    /// Opens the log of a failed installer step, relative to the data folder (the form of
    /// `PlayEvent::InstallLog`). The web view hands it back as `OpenTarget::LogFile`, which goes
    /// through `open::resolve_log_path` like any other path from it.
    OpenLog {
        path: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ErrorDto {
    pub code: ErrorCode,
    pub params: BTreeMap<String, String>,
    pub action: Option<ErrorAction>,
    /// English core text for the "Details" disclosure. No tokens, authorization headers or URL
    /// query parts; local paths may appear.
    pub detail: String,
}
