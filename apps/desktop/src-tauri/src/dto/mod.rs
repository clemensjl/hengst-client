//! Serializable types the web view sees. Core types never cross the IPC boundary.

pub mod accounts;
pub mod app;
pub mod backups;
pub mod bench;
pub mod companion;
pub mod content;
pub mod crash;
pub mod error;
pub mod instances;
pub mod log;
pub mod packs;
pub mod play;
pub mod profiles;
pub mod settings;
pub mod versions;

use ts_rs::{Config, ExportError, TS};

/// Every type the TypeScript side gets, with the function that renders it (and its
/// dependencies). `tests/bindings.rs` renders all of them and compares with the checked-in files.
pub type Export = fn(&Config) -> Result<(), ExportError>;

pub const ALL_TYPES: &[Export] = &[
    app::AppInfo::export_all,
    accounts::AccountKindDto::export_all,
    accounts::AccountDto::export_all,
    accounts::AccountsDto::export_all,
    accounts::LoginMethod::export_all,
    accounts::OperationId::export_all,
    accounts::LoginEvent::export_all,
    instances::LoaderKindDto::export_all,
    instances::LoaderInfoDto::export_all,
    instances::LoaderVersionDto::export_all,
    instances::LoaderVersionsDto::export_all,
    instances::InstanceLoaderDto::export_all,
    instances::InstanceStatus::export_all,
    instances::InstanceDto::export_all,
    instances::InstancesDto::export_all,
    instances::LoaderRequestDto::export_all,
    instances::CreateInstanceRequest::export_all,
    instances::OpenTarget::export_all,
    versions::VersionFilter::export_all,
    versions::GameVersionKind::export_all,
    versions::GameVersionDto::export_all,
    versions::GameVersionsDto::export_all,
    error::ErrorCode::export_all,
    error::ErrorAction::export_all,
    error::UrlTarget::export_all,
    error::ErrorDto::export_all,
    crate::events::DataScope::export_all,
    crate::events::NoticeKind::export_all,
    crate::events::AppEvent::export_all,
    crate::settings::Language::export_all,
    crate::settings::Theme::export_all,
    crate::settings::SettingsNotice::export_all,
    crate::settings::GcSetting::export_all,
    crate::settings::PrioritySetting::export_all,
    crate::java::JavaProblem::export_all,
    settings::JavaOverrideDto::export_all,
    settings::SettingsDto::export_all,
    settings::JavaChoice::export_all,
    settings::JavaPhase::export_all,
    settings::SettingsPatch::export_all,
    settings::GpuStatusDto::export_all,
    profiles::ProfileIdDto::export_all,
    profiles::SkipReasonDto::export_all,
    profiles::SkippedSlotDto::export_all,
    profiles::VersionTypeDto::export_all,
    profiles::PrereleaseDto::export_all,
    profiles::ProfileRecordDto::export_all,
    profiles::ProfilesDto::export_all,
    profiles::ProfilePlanDto::export_all,
    play::RunId::export_all,
    play::TransferDto::export_all,
    play::NoticeKeyDto::export_all,
    play::PlayEvent::export_all,
    play::LastExit::export_all,
    play::GameStateDto::export_all,
    play::StopResult::export_all,
    log::LogLevelDto::export_all,
    log::LogStreamDto::export_all,
    log::LogTimeDto::export_all,
    log::LogLineDto::export_all,
    log::LogEnd::export_all,
    log::LogBatch::export_all,
    log::LogRunStateDto::export_all,
    log::LogRunDto::export_all,
    log::LogFilter::export_all,
    log::LogCopyDto::export_all,
    content::ProviderDto::export_all,
    content::ContentQueryDto::export_all,
    content::ProjectHitDto::export_all,
    content::SearchPageDto::export_all,
    content::SearchResultDto::export_all,
    content::CategoryDto::export_all,
    content::ContentVersionDto::export_all,
    content::PlannedFileDto::export_all,
    content::InstallPlanDto::export_all,
    content::OriginDto::export_all,
    content::InstalledItemDto::export_all,
    content::RemoveResultDto::export_all,
    content::UpdateCandidateDto::export_all,
    content::UpdateResultDto::export_all,
    content::ContentEvent::export_all,
    packs::PackPreviewDto::export_all,
    packs::PackChoice::export_all,
    packs::PackEvent::export_all,
    companion::CompanionPairDto::export_all,
    companion::CompanionOfferDto::export_all,
    companion::CompanionStatusDto::export_all,
    companion::CompanionPlanDto::export_all,
    bench::BenchOfferDto::export_all,
    bench::BenchProblemDto::export_all,
    bench::BenchRunDto::export_all,
    bench::BenchRowDto::export_all,
    bench::BenchEnvironmentDto::export_all,
    bench::BenchReportDto::export_all,
    bench::BenchEvent::export_all,
    backups::BackupDto::export_all,
    backups::BackupEvent::export_all,
    backups::BackupResetDto::export_all,
    backups::RestoredDto::export_all,
    crash::CrashCauseDto::export_all,
    crash::CrashFindingDto::export_all,
    crash::CrashSourceKindDto::export_all,
    crash::CrashSourceDto::export_all,
    crash::CrashReportDto::export_all,
    crash::CrashExportResult::export_all,
];
