//! Core of the Hengst Client launcher: version metadata, downloads,
//! Java runtimes and launch argument construction.
//!
//! # Public surface
//!
//! What the CLI, the desktop app, the test kit and the integration tests use:
//!
//! - [`launch`]: prepare a version (`prepare*`, `LaunchOptions`, `Endpoints`, `Prepared`), resolve
//!   it from metadata alone (`resolve`, `Resolution`), start it (`run`, `ensure_launch_allowed`).
//! - [`game`] and [`gamelog`]: a started game with its parsed, redacted output.
//! - [`instances`], [`paths`], [`runlock`]: the data folder and the instances in it.
//! - [`backup`]: instance backups (create, list, restore, delete).
//! - [`import`]: instances from other launchers (preview, then copy into a new instance).
//! - [`crash`]: local crash analysis of an instance (causes with a hint, redacted evidence).
//! - [`servers`]: server lists (`servers.dat` per instance, launcher favorites), status ping and
//!   the arguments that join a server at start.
//! - [`content`]: mod search, versions and files of Modrinth and CurseForge.
//! - [`perf`]: performance profiles (`profiles::Catalog`, `profiles::ProfileId`).
//! - [`manifest`], [`loaders`]: version and loader metadata; [`loaders::forge`] only names the
//!   install marker and log files.
//! - [`auth`]: sign-in (`MicrosoftAuth`, browser and device code), the account store and the
//!   launch account, with `DeviceCode`, `MsaTokens` and `Profile`.
//! - [`process`]: job objects and the process runners of installer processors
//!   (`ProcessRunner`, `SystemRunner`, `JobRunner`).
//! - [`args::Account`], [`secret::Secret`], [`progress`], [`download::http_client`],
//!   [`download::sha1_hex`], [`libraries::maven_path`], [`Error`] and [`Result`].
//!
//! Types holding tokens (`Secret`, `MsaTokens`, `LoginSession`, `Account`) never print them in
//! `Debug` and do not implement `Serialize`.

pub mod args;
mod assets;
pub mod auth;
pub mod backup;
pub mod companion;
pub mod content;
pub mod crash;
pub mod download;
pub mod error;
pub mod game;
pub mod gamelog;
pub mod import;
pub mod instances;
mod java;
pub mod launch;
pub mod libraries;
pub mod loaders;
pub mod manifest;
pub mod paths;
pub mod perf;
pub mod process;
pub mod progress;
mod rules;
pub mod runlock;
pub mod secret;
pub mod servers;
mod text;
mod version;

pub use error::{Error, Result};
