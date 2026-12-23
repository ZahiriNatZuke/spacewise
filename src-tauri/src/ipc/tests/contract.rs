//! Contract between the Rust DTOs and `src/ipc/types.ts`.
//!
//! Every DTO the UI receives (and the one input it sends) is serialized here, with all its
//! optional fields set (`full`) and with them empty (`minimal`), and compared with the fixtures in
//! `src/ipc/__contract__/`. The vitest suite `src/ipc/contract.test.ts` checks those same files
//! against the types of `types.ts`, key by key. A DTO that changes on one side only fails one of
//! the two. To accept a change on the Rust side: `SPACEWISE_UPDATE_CONTRACT=1 cargo test -p
//! spacewise-app contract`, then adjust `types.ts` until vitest is green.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use crate::ipc::oplog::{OplogPage, OplogRun, RuleNameDto};
use crate::ipc::plan_files::{PlanFileDto, PlanFilesPage};
use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Serialize;
use serde_json::{Value, json};
use spacewise_cleaner::decide::{RejectReason, SkipReason};
use spacewise_cleaner::dry_run::{CommandNotRun, ItemResult};
use spacewise_cleaner::manual::{ManualItemReport, ManualReport};
use spacewise_cleaner::recycle::NotRecycledReason;
use spacewise_cleaner::scheduled_store::{
    Brake, BrakedRule, Outcome as TaskOutcome, RuleBytes, TaskMode, TaskResult,
};
use spacewise_rules::model::{Method, Risk};
use spacewise_scanner::categorize::Category;
use spacewise_scanner::view::{CategoryBytes, ExplorerView, NodeView, OthersView};

use crate::ipc::app::{DeleteLocalDataDto, SettingsDto};
use crate::ipc::clean::{
    ApprovedToolDto, CleanItemDto, CleanReportDto, CleanupOutputEvent, CleanupProgressEvent,
    EmptiedBinDto, ExportDto, GainDto, PreviewCommandDto, PreviewContainedDto, PreviewDto,
    PreviewItemDto, PreviewSkippedDto, ReasonDto, RecycleBinDto,
};
use crate::ipc::cleaned::CleanedSinceDto;
use crate::ipc::cloud::{
    CloudStorageDto, DriveFsDto, FreeUpDto, FreeUpGroupDto, FreeUpReportDto, SyncRootDto,
};
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::history::{
    FolderDeltaDto, GrowthDto, HistoryPointDto, ScanHistoryDto, VolumeHistoryDto,
};
use crate::ipc::manual::{
    DuplicateCopyDto, DuplicateGroupDto, DuplicatesDto, DuplicatesProgressEvent,
    DuplicatesSkippedDto, ManualItemDto, ManualReportDto,
};
use crate::ipc::read::{
    ActionabilityDto, CandidateDto, DisabledRuleDto, DriveDto, RecommendationsPage, ScanStarted,
};
use crate::ipc::saved::{LoadedScanDto, SavedScanDto, SavedScansSizeDto};
use crate::ipc::scan::{
    FinalStep, FinalizingDto, FinishedEvent, Outcome, ProgressEvent, RecommendationsChangedEvent,
    SavedEvent, TopDto,
};
use crate::ipc::zones::ProtectedZoneDto;
use crate::scheduled_ipc::{
    ApprovalDto, ScheduleDto, ScheduledDto, ScheduledInput, StaleTasksDto, WeekdayDto,
};
use crate::settings::Settings;
use crate::updater_ipc::{UpdateInfoDto, UpdatePhase, UpdateProgressEvent, UpdateStatus};

const UPDATE_VAR: &str = "SPACEWISE_UPDATE_CONTRACT";
/// Never a real path: the example user of every fixture.
const HOME: &str = r"C:\Users\user";

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("src")
        .join("ipc")
        .join("__contract__")
}

fn to_value<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).expect("DTO serializes")
}

/// Lists every variant of an enum; adding a variant breaks the build until it is listed here.
macro_rules! variants {
    ($ty:ty => $($v:path),+ $(,)?) => {{
        #[allow(dead_code)]
        fn exhaustive(x: $ty) {
            match x {
                $($v => {}),+
            }
        }
        vec![$(to_value(&$v)),+]
    }};
}

/// Name of the file, `full` and, when the DTO has optional fields, `minimal`.
struct Case {
    name: &'static str,
    full: Value,
    minimal: Option<Value>,
}

fn case<F: Serialize, M: Serialize>(name: &'static str, full: &F, minimal: Option<&M>) -> Case {
    Case {
        name,
        full: to_value(full),
        minimal: minimal.map(to_value),
    }
}

fn plain<F: Serialize>(name: &'static str, full: &F) -> Case {
    case::<F, F>(name, full, None)
}

fn node(id: u32, name: &str, kind: &'static str) -> NodeView {
    NodeView {
        id,
        name: name.to_owned(),
        kind,
        category: Category::Cache,
        logical: 1000,
        on_disk: 4096,
        flags: Vec::new(),
        children: Vec::new(),
        others: None,
        more: false,
        protected: false,
        excluded: false,
        tier: None,
        contains_system: false,
        inside: vec![],
    }
}

fn candidate(full: bool) -> CandidateDto {
    CandidateDto {
        id: 3,
        rule_id: "npm-cache".to_owned(),
        name_es: full.then(|| "Caché de npm".to_owned()),
        name_en: full.then(|| "npm cache".to_owned()),
        loss_es: full.then(|| "Hay que volver a descargar los paquetes".to_owned()),
        loss_en: full.then(|| "Packages have to be downloaded again".to_owned()),
        desc_es: full.then(|| "Paquetes de Node descargados por npm".to_owned()),
        desc_en: full.then(|| "Node packages downloaded by npm".to_owned()),
        category: Category::Dev,
        has_settings_action: full,
        steps_es: full.then(|| "Abre PowerShell como administrador y pega el comando.".to_owned()),
        steps_en: full
            .then(|| "Open PowerShell as administrator and paste the command.".to_owned()),
        guide_text: full.then(|| "npm cache clean --force".to_owned()),
        official_action: full.then(|| "Disk Cleanup".to_owned()),
        node_id: 7,
        path: format!(r"{HOME}\AppData\Local\npm-cache"),
        risk: Risk::Safe,
        method: Method::Recycle,
        regenerates: true,
        actionability: if full {
            ActionabilityDto {
                kind: "informative",
                reason: Some("requires_admin"),
            }
        } else {
            ActionabilityDto {
                kind: "executable",
                reason: None,
            }
        },
        preselected: true,
        permanent_delete_allowed: false,
        freeable_bytes: 4096,
        logical_bytes: 1000,
        files: 12,
        shared_files: 1,
        cloud_files: 2,
        unreadable_files: 3,
        from_tree_only: false,
        protected: false,
        nested_in: full.then_some(1),
    }
}

fn item(full: bool) -> CleanItemDto {
    CleanItemDto {
        id: 1,
        rule_id: "npm-cache".to_owned(),
        path: format!(r"{HOME}\AppData\Local\npm-cache"),
        size_on_disk: 4096,
        action: if full { "command" } else { "recycle" },
        command_line: full.then(|| "npm cache clean --force".to_owned()),
        result: recycled_token(),
        untrusted_after: full.then(|| "the package changed".to_owned()),
        contents_recycled: full.then_some(5),
        contents_kept: full.then_some(1),
        contents_failed: full.then_some(0),
        contents_bytes: full.then_some(3072),
        reasons: if full { vec![reason_dto()] } else { Vec::new() },
        detail: full.then(|| "InUse".to_owned()),
        disk_freed: full.then_some(2048),
        bin_overflowed: false,
    }
}

fn reason_dto() -> ReasonDto {
    ReasonDto {
        code: "config_file",
        params: [("path", format!(r"{HOME}\.yarnrc"))].into_iter().collect(),
    }
}

/// The token the engine writes for an item sent whole to the Recycle Bin: the examples use it,
/// never a hand-written one, so the UI cannot key on a token the engine does not send.
fn recycled_token() -> String {
    ItemResult::MovedToRecycleBin {
        bin_path: PathBuf::from(r"C:\$Recycle.Bin\S-1-5-21\$R0001"),
    }
    .token()
}

/// One example of every result of an item; a new variant breaks the build until it is listed.
fn item_results() -> Vec<ItemResult> {
    fn exhaustive(x: &ItemResult) {
        match x {
            ItemResult::DryRun
            | ItemResult::MovedToRecycleBin { .. }
            | ItemResult::ContentsMovedToRecycleBin { .. }
            | ItemResult::Freed { .. }
            | ItemResult::PartiallyFreed { .. }
            | ItemResult::NotRecycled(_)
            | ItemResult::Unverified
            | ItemResult::Skipped(_)
            | ItemResult::Rejected(_)
            | ItemResult::Failed(_)
            | ItemResult::CommandRan { .. }
            | ItemResult::CommandNotRun { .. }
            | ItemResult::NotStarted => {}
        }
    }
    let all = vec![
        ItemResult::DryRun,
        ItemResult::MovedToRecycleBin {
            bin_path: PathBuf::from(r"C:\$Recycle.Bin\S-1-5-21\$R0001"),
        },
        ItemResult::ContentsMovedToRecycleBin {
            recycled: 3,
            kept: 1,
            failed: 0,
            sent_paths: Vec::new(),
            kept_paths: vec![PathBuf::from(format!(r"{HOME}\Downloads\old\keep"))],
            failed_paths: Vec::new(),
        },
        ItemResult::Freed {
            entries: 1,
            kept: 1,
        },
        ItemResult::PartiallyFreed {
            deleted: 1,
            failed: 1,
        },
        ItemResult::NotRecycled(NotRecycledReason::Cloud),
        ItemResult::Unverified,
        ItemResult::Skipped(SkipReason::InUse),
        ItemResult::Rejected(RejectReason::NotExecutable),
        ItemResult::Failed(5),
        ItemResult::CommandRan {
            exit_code: Some(0),
            timed_out: false,
            sha256: None,
            approved_by_user: false,
            untrusted_after: None,
        },
        ItemResult::CommandNotRun {
            reason: CommandNotRun::HashChanged,
            detail: "hash".to_owned(),
        },
        ItemResult::NotStarted,
    ];
    all.iter().for_each(exhaustive);
    all
}

/// The token without its reason (`command_not_run:hash_changed` is `command_not_run`).
fn token_root(result: &ItemResult) -> String {
    let token = result.token();
    token.split(':').next().unwrap_or_default().to_owned()
}

/// The results a manual order counts as sent to the Recycle Bin, asked to the engine's own
/// report rather than listed by hand.
fn in_recycle_bin_tokens() -> Vec<String> {
    item_results()
        .into_iter()
        .filter(|result| {
            let report = ManualReport {
                items: vec![ManualItemReport {
                    node: 1,
                    path: format!(r"{HOME}\Downloads\old"),
                    size_on_disk: 4096,
                    result: result.clone(),
                    kept_bytes: 0,
                    failed_bytes: 0,
                }],
                cancelled: false,
                lock_was_abandoned: false,
                log_errors: 0,
            };
            report.moved_to_recycle_bin_bytes() > 0
        })
        .map(|result| token_root(&result))
        .collect()
}

fn brake() -> Brake {
    Brake {
        enabled: true,
        factor: 3,
        min_bytes: 1_073_741_824,
        runs: 5,
    }
}

fn task_result() -> TaskResult {
    let mut result = TaskResult::new(
        "task1",
        "2026-12-02T12:00:00Z",
        TaskMode::Clean,
        TaskOutcome::Cleaned,
    );
    result.reason = Some("reason".to_owned());
    result.found_bytes = 10;
    result.moved_to_recycle_bin_bytes = 8;
    result.items_total = 3;
    result.items_done = 2;
    result.items_skipped = 1;
    result.rules = vec![RuleBytes {
        rule_id: "npm-cache".to_owned(),
        bytes: 8,
    }];
    result.braked = vec![BrakedRule {
        rule_id: "temp".to_owned(),
        planned_bytes: 100,
        reference_bytes: 10,
    }];
    result.warnings = vec!["warning".to_owned()];
    result.log_ref = Some("2026-12-02".to_owned());
    result.lock_was_abandoned = true;
    result
}

fn cases() -> Vec<Case> {
    let mut parent = node(0, r"C:\", "dir");
    parent.flags = vec!["hardlink", "cloud_only", "unreadable"];
    parent.others = Some(OthersView {
        count: 4,
        logical: 10,
        on_disk: 40,
    });
    parent.more = true;
    parent.protected = true;
    parent.excluded = true;
    parent.tier = Some("system");
    parent.contains_system = true;
    parent.inside = vec![Category::Games, Category::Cache];
    parent.children = vec![node(1, "Users", "dir"), node(2, "pagefile.sys", "file")];
    let minimal_node = node(0, r"C:\", "dir");

    let settings = Settings {
        markers: BTreeMap::from([("Projects".to_owned(), r"D:\Projects".to_owned())]),
        language: spacewise_cleaner::language::Language::En,
        theme: crate::settings::Theme::Dark,
        exclusions: vec![r"%LOCALAPPDATA%\Keep\**".to_owned()],
        accent: crate::settings::Accent::Windows,
        crash_reports: crate::settings::CrashReports::Always,
        material: crate::settings::Material::Mica,
        ..Settings::default()
    };
    let point = HistoryPointDto {
        taken_at_ms: 1_765_000_000_000,
        capacity: 1_000_000,
        used: 600_000,
        categories: [1, 2, 3, 4, 5, 6, 7, 8],
    };
    let history_full = ScanHistoryDto {
        volumes: vec![VolumeHistoryDto {
            letter: "C".to_owned(),
            scan_id: Some(1),
            points: vec![point.clone()],
            growth: Some(GrowthDto {
                from_ms: 1_764_000_000_000,
                to_ms: 1_765_000_000_000,
                grew: vec![FolderDeltaDto {
                    path: r"Users\user\Downloads".to_owned(),
                    before: 100,
                    after: 300,
                    nodes: Some(vec![3, 7]),
                }],
                shrank: vec![FolderDeltaDto {
                    path: "Games".to_owned(),
                    before: 500,
                    after: 0,
                    nodes: Some(vec![8]),
                }],
            }),
            unreadable: true,
        }],
    };
    let history_minimal = ScanHistoryDto {
        volumes: vec![VolumeHistoryDto {
            letter: "D".to_owned(),
            scan_id: None,
            points: vec![point],
            growth: None,
            unreadable: false,
        }],
    };
    let delete_local = DeleteLocalDataDto {
        removed_files: 3,
        removed_dirs: 1,
        failed_count: 1,
        failed: vec!["reason".to_owned()],
        tasks_removed: 1,
        tasks_failed_count: 1,
        tasks_failed: vec!["reason".to_owned()],
    };
    let scheduled_full = ScheduledDto {
        id: "task1".to_owned(),
        mode: TaskMode::Clean,
        target: r"C:\".to_owned(),
        rules: vec!["npm-cache".to_owned()],
        brake: brake(),
        preview_bytes: BTreeMap::from([("npm-cache".to_owned(), 4096)]),
        approval: Some(ApprovalDto {
            items: 2,
            bytes: 4096,
        }),
        schedule: Some(ScheduleDto::Weekly {
            days: vec![WeekdayDto::Monday, WeekdayDto::Sunday],
            hour: 9,
            minute: 30,
        }),
        next_run: Some("2026-12-05T09:30:00".to_owned()),
    };
    let scheduled_minimal = ScheduledDto {
        approval: None,
        schedule: Some(ScheduleDto::Daily {
            hour: 9,
            minute: 30,
        }),
        next_run: None,
        ..scheduled_full.clone()
    };
    let scheduled_missing = ScheduledDto {
        schedule: None,
        next_run: None,
        ..scheduled_full.clone()
    };

    let plan_item_full = PreviewItemDto {
        id: 1,
        candidate_id: 3,
        rule_id: "npm-cache".to_owned(),
        path: format!(r"{HOME}\AppData\Local\npm-cache"),
        size_on_disk: 4096,
        action: "command",
        permanent_allowed: true,
        command: Some(PreviewCommandDto {
            command_line: "npm cache clean --force".to_owned(),
            manual_line: r"& 'C:\tools\node.exe' 'C:\tools\npm-cli.js' cache clean --force"
                .to_owned(),
            tool: "npm".to_owned(),
            exe: r"C:\tools\npm.cmd".to_owned(),
            verification: "unknown",
            reason: Some("first time".to_owned()),
            reasons: vec![ReasonDto {
                code: "folder_writable",
                params: [("path", r"C:\x".to_owned())].into_iter().collect(),
            }],
            sha256: Some("0".repeat(64)),
        }),
    };
    let plan_item_min = PreviewItemDto {
        action: "recycle",
        command: None,
        ..plan_item_full.clone()
    };

    // `ScheduledInput` is only deserialized: the example is read back (with
    // `deny_unknown_fields`), so a key the Rust side does not know fails here.
    let input_full = json!({
        "drive": "C",
        "mode": "clean",
        "rules": ["npm-cache"],
        "brake": { "enabled": true, "factor": 3, "min_bytes": 1_073_741_824u64, "runs": 5 },
        "preview_bytes": { "npm-cache": 4096 },
        "plan_id": "0123456789abcdef0123456789abcdef",
        "schedule": { "kind": "weekly", "days": ["monday"], "hour": 9, "minute": 30 },
    });
    let input_minimal = json!({
        "drive": "C",
        "schedule": { "kind": "daily", "hour": 9, "minute": 30 },
    });
    for input in [&input_full, &input_minimal] {
        serde_json::from_value::<ScheduledInput>(input.clone()).expect("input is accepted");
    }

    let progress = ProgressEvent {
        scan_id: 1,
        entries: 10,
        directories: 2,
        logical_bytes: 1000,
        allocated_bytes: 4096,
        access_denied: 1,
        categories: [0, 0, 0, 0, 1024, 0, 3072, 0],
        elapsed_ms: 250,
        top: vec![TopDto {
            name: "Users".to_owned(),
            allocated_bytes: 4096,
            category: Category::Other,
        }],
        done: false,
        cancelled: false,
        current_path: Some(r"D:\Juegos\Steam".to_owned()),
        finalizing: Some(FinalizingDto {
            step: FinalStep::Rules,
            done: 3,
            total: 85,
        }),
    };
    let progress_final = ProgressEvent {
        current_path: None,
        finalizing: None,
        done: true,
        ..progress.clone()
    };

    vec![
        case("scan_history", &history_full, Some(&history_minimal)),
        case(
            "explorer_view",
            &ExplorerView {
                version: 1,
                root: parent,
                category_bytes: Some(CategoryBytes {
                    logical: [1, 2, 3, 4, 5, 6, 7, 8],
                    on_disk: [10, 20, 30, 40, 50, 60, 70, 80],
                }),
            },
            Some(&ExplorerView {
                version: 1,
                root: minimal_node,
                category_bytes: None,
            }),
        ),
        case(
            "drive",
            &DriveDto {
                letter: "C".to_owned(),
                root: r"C:\".to_owned(),
                class: "fixed",
                recycle_bin: false,
                scannable: true,
                cloud: Some("google_drive"),
                total_bytes: 1000,
                free_bytes: 400,
                label: "Windows".to_owned(),
                filesystem: "NTFS".to_owned(),
                media: "nvme",
            },
            Some(&DriveDto {
                letter: "E".to_owned(),
                root: r"E:\".to_owned(),
                class: "removable",
                recycle_bin: true,
                scannable: true,
                cloud: None,
                total_bytes: 500,
                free_bytes: 100,
                label: String::new(),
                filesystem: String::new(),
                media: "unknown",
            }),
        ),
        plain("scan_started", &ScanStarted { scan_id: 1 }),
        case(
            "recommendations_page",
            &RecommendationsPage {
                scan_id: 1,
                total: 1,
                offset: 0,
                total_freeable_bytes: 4096,
                items: vec![candidate(true)],
                protected_zones: vec![ProtectedZoneDto {
                    node_id: 2,
                    name: "Windows".to_owned(),
                    path: r"C:\Windows".to_owned(),
                    name_es: Some("Carpeta de Windows".to_owned()),
                    name_en: Some("Windows folder".to_owned()),
                    on_disk: 24_000_000_000,
                    logical: 23_000_000_000,
                    is_dir: true,
                }],
                disabled: vec![DisabledRuleDto {
                    id: "old-rule".to_owned(),
                    reason: "reason".to_owned(),
                    marker: Some("SteamLibrary".to_owned()),
                }],
                rules_note: Some("note".to_owned()),
                estimated_from_ms: Some(1_764_750_000_000),
            },
            Some(&RecommendationsPage {
                scan_id: 1,
                total: 1,
                offset: 0,
                total_freeable_bytes: 4096,
                items: vec![candidate(false)],
                protected_zones: Vec::new(),
                disabled: Vec::new(),
                rules_note: None,
                estimated_from_ms: None,
            }),
        ),
        plain(
            "saved_scan",
            &SavedScanDto {
                letter: "C".to_owned(),
                finished_at_ms: 1_764_750_000_000,
                elapsed_ms: 38_000,
                entries: 10,
                files: 8,
                logical_bytes: 900,
                allocated_bytes: 1000,
                category_bytes: CategoryBytes {
                    logical: [1, 2, 3, 4, 5, 6, 7, 8],
                    on_disk: [8, 7, 6, 5, 4, 3, 2, 1],
                },
                total_bytes: 4000,
                free_bytes: 1500,
                file_bytes: 512,
                cleaned_bytes: 64,
                cleaned_items: 2,
            },
        ),
        plain(
            "cleaned_since",
            &CleanedSinceDto {
                scan_id: 2,
                ids: vec![0, 3],
                bytes: 96,
                freed_by_category: [0, 0, 0, 64, 0, 0, 0, 0],
            },
        ),
        plain(
            "loaded_scan",
            &LoadedScanDto {
                scan_id: 2,
                read_only: true,
                finished_at_ms: 1_764_750_000_000,
                elevated: true,
            },
        ),
        plain(
            "saved_scans_size",
            &SavedScansSizeDto {
                files: 2,
                bytes: 4096,
            },
        ),
        plain(
            "settings_dto",
            &SettingsDto {
                settings,
                read_only: false,
                rejected: Some("reason".to_owned()),
                portable: true,
                keeps_scheduled: true,
                scheduling: true,
            },
        ),
        plain("delete_local_data", &delete_local),
        case(
            "preview",
            &PreviewDto {
                plan_id: "plan1".to_owned(),
                items: vec![plan_item_full],
                total_bytes: 4096,
                skipped: vec![PreviewSkippedDto {
                    candidate_id: 4,
                    rule_id: "pip-cache".to_owned(),
                    reason: "tool_not_found",
                    tool: "pip".to_owned(),
                }],
                contained: vec![PreviewContainedDto {
                    candidate_id: 5,
                    inside: 3,
                }],
            },
            Some(&PreviewDto {
                plan_id: "plan1".to_owned(),
                items: vec![plan_item_min],
                total_bytes: 4096,
                skipped: Vec::new(),
                contained: Vec::new(),
            }),
        ),
        case(
            "clean_report",
            &CleanReportDto {
                plan_id: "plan1".to_owned(),
                dry_run: false,
                items: vec![item(true)],
                cancelled: false,
                lock_was_abandoned: false,
                log_errors: 0,
                freed_bytes: 0,
                moved_to_recycle_bin_bytes: 4096,
                gain: GainDto {
                    kind: "estimated",
                    bytes: 4096,
                    incomplete: true,
                },
            },
            Some(&CleanReportDto {
                plan_id: "plan1".to_owned(),
                dry_run: true,
                items: vec![item(false)],
                cancelled: false,
                lock_was_abandoned: false,
                log_errors: 0,
                freed_bytes: 0,
                moved_to_recycle_bin_bytes: 0,
                gain: GainDto {
                    kind: "none",
                    bytes: 0,
                    incomplete: false,
                },
            }),
        ),
        case(
            "manual_report",
            &ManualReportDto {
                items: vec![ManualItemDto {
                    node_id: 7,
                    path: format!(r"{HOME}\Downloads\old"),
                    size_on_disk: 4096,
                    result: "contents_moved_to_recycle_bin".to_owned(),
                    contents_recycled: Some(3),
                    contents_kept: Some(1),
                    contents_failed: Some(0),
                    kept_bytes: 1024,
                    failed_bytes: 0,
                }],
                cancelled: false,
                lock_was_abandoned: false,
                log_errors: 0,
                moved_to_recycle_bin_bytes: 3072,
                kept_bytes: 1024,
            },
            Some(&ManualReportDto {
                items: vec![ManualItemDto {
                    node_id: 7,
                    path: format!(r"{HOME}\Downloads\old"),
                    size_on_disk: 4096,
                    result: "skipped".to_owned(),
                    contents_recycled: None,
                    contents_kept: None,
                    contents_failed: None,
                    kept_bytes: 0,
                    failed_bytes: 0,
                }],
                cancelled: true,
                lock_was_abandoned: true,
                log_errors: 1,
                moved_to_recycle_bin_bytes: 0,
                kept_bytes: 0,
            }),
        ),
        case(
            "duplicates",
            &DuplicatesDto {
                search_id: 2,
                scan_id: 1,
                min_size: 1_048_576,
                groups: vec![DuplicateGroupDto {
                    size: 2_000_000,
                    recoverable: 2_002_944,
                    copies: vec![
                        DuplicateCopyDto {
                            node_id: 10,
                            path: format!(r"{HOME}\Documents\a.jpg"),
                            on_disk: 2_002_944,
                            modified_ms: 1_765_000_000_000,
                            tier: Some("user_data"),
                        },
                        DuplicateCopyDto {
                            node_id: 11,
                            path: format!(r"{HOME}\Pictures\a.jpg"),
                            on_disk: 2_002_944,
                            modified_ms: 1_765_000_100_000,
                            tier: Some("user_data"),
                        },
                    ],
                }],
                groups_dropped: 0,
                recoverable: 2_002_944,
                skipped: DuplicatesSkippedDto {
                    cloud: 1,
                    system: 2,
                    hardlinks: 3,
                    reparse: 4,
                    excluded: 5,
                    unreadable: 6,
                },
                cancelled: false,
            },
            Some(&DuplicatesDto {
                search_id: 2,
                scan_id: 1,
                min_size: 65_536,
                groups: vec![DuplicateGroupDto {
                    size: 70_000,
                    recoverable: 73_728,
                    copies: vec![DuplicateCopyDto {
                        node_id: 10,
                        path: r"D:\a.bin".to_owned(),
                        on_disk: 73_728,
                        modified_ms: 0,
                        tier: None,
                    }],
                }],
                groups_dropped: 3,
                recoverable: 73_728,
                skipped: DuplicatesSkippedDto {
                    cloud: 0,
                    system: 0,
                    hardlinks: 0,
                    reparse: 0,
                    excluded: 0,
                    unreadable: 0,
                },
                cancelled: true,
            }),
        ),
        plain(
            "duplicates_progress_event",
            &DuplicatesProgressEvent {
                scan_id: 1,
                phase: "partial",
                files_done: 3,
                files_total: 10,
                bytes_done: 196_608,
                bytes_total: 655_360,
            },
        ),
        plain(
            "cleanup_progress_event",
            &CleanupProgressEvent {
                plan_id: "plan1".to_owned(),
                done: 1,
                total: 4,
                id: 2,
                rule_id: "uv-cache".to_owned(),
                finished: Some(item(true)),
            },
        ),
        case(
            "update_progress_event",
            &UpdateProgressEvent {
                phase: UpdatePhase::Downloading,
                received: 1024,
                total: Some(4096),
            },
            Some(&UpdateProgressEvent {
                phase: UpdatePhase::Installing,
                received: 4096,
                total: None,
            }),
        ),
        plain(
            "cleanup_output_event",
            &CleanupOutputEvent {
                plan_id: "plan1".to_owned(),
                id: 2,
                lines: vec!["Pruning cache".to_owned()],
                freed: Some(2048),
            },
        ),
        case(
            "recycle_bin",
            &Some(RecycleBinDto {
                bytes: 4096,
                items: 2,
                capacity: Some(12_884_901_888),
            }),
            Some(&None::<RecycleBinDto>),
        ),
        plain(
            "plan_files_page",
            &PlanFilesPage {
                scanned_at_ms: 1,
                total: 2,
                bytes: 4096,
                unreadable: 1,
                matched: 2,
                matched_bytes: 4096,
                offset: 0,
                items: vec![PlanFileDto {
                    folder: String::new(),
                    name: ".git".to_owned(),
                    dir: true,
                    bytes: 0,
                    why: Some("protected"),
                }],
            },
        ),
        case(
            "approved_tool",
            &ApprovedToolDto {
                id: "aa".to_owned(),
                path: Some(r"C:\uv.exe".to_owned()),
                approved_at_ms: Some(1),
            },
            Some(&ApprovedToolDto {
                id: "aa".to_owned(),
                path: None,
                approved_at_ms: None,
            }),
        ),
        plain(
            "emptied_bin",
            &EmptiedBinDto {
                bytes: 4096,
                items: 2,
                gain: GainDto {
                    kind: "measured",
                    bytes: 4096,
                    incomplete: false,
                },
            },
        ),
        plain(
            "oplog_page",
            &OplogPage {
                total: 2,
                offset: 0,
                next: Some(1),
                runs: vec![OplogRun {
                    id: "19b1-1-0".to_owned(),
                    day: false,
                    records: vec![json!({ "event": "item", "result": recycled_token() })],
                    omitted: Some(4),
                }],
                rules: vec![RuleNameDto {
                    rule_id: "uv-cache".to_owned(),
                    name_es: "Caché de uv".to_owned(),
                    name_en: "uv cache".to_owned(),
                }],
            },
        ),
        plain(
            "export",
            &ExportDto {
                exported: true,
                lines: 3,
            },
        ),
        case("progress_event", &progress, Some(&progress_final)),
        case(
            "finished_event",
            &FinishedEvent {
                scan_id: 1,
                outcome: Outcome::Failed,
                message: Some("reason".to_owned()),
                entries: 0,
                files: 0,
                elapsed_ms: 1200,
                finished_at_ms: 1_764_750_000_000,
                elevated: false,
                reason: Some("drive_gone"),
            },
            Some(&FinishedEvent {
                scan_id: 1,
                outcome: Outcome::Completed,
                message: None,
                entries: 10,
                files: 8,
                elapsed_ms: 38_000,
                finished_at_ms: 1_764_750_038_000,
                elevated: true,
                reason: None,
            }),
        ),
        case(
            "saved_event",
            &SavedEvent {
                scan_id: 1,
                save_error: Some("disk_full"),
            },
            Some(&SavedEvent {
                scan_id: 1,
                save_error: None,
            }),
        ),
        plain(
            "recommendations_changed_event",
            &RecommendationsChangedEvent {
                scan_id: 1,
                ids: vec![Some(1), None, Some(0)],
            },
        ),
        plain(
            "ipc_error",
            &IpcError {
                code: ErrorCode::Busy,
                message: "message".to_owned(),
            },
        ),
        case("scheduled", &scheduled_full, Some(&scheduled_minimal)),
        plain("scheduled_without_schedule", &scheduled_missing),
        Case {
            name: "scheduled_input",
            full: input_full,
            minimal: Some(input_minimal),
        },
        plain(
            "task_result",
            &crate::scheduled_ipc::ScheduledResultDto {
                result: task_result(),
                seen: true,
            },
        ),
        case(
            "update_info",
            &UpdateInfoDto {
                status: UpdateStatus::Available,
                version: Some("1.2.3".to_owned()),
                notes: Some("notes".to_owned()),
                portable: true,
                releases_url: Some("https://example.com/releases".to_owned()),
                portable_package: true,
                message: Some("message".to_owned()),
            },
            Some(&UpdateInfoDto {
                status: UpdateStatus::Disabled,
                version: None,
                notes: None,
                portable: false,
                releases_url: None,
                portable_package: false,
                message: None,
            }),
        ),
        case(
            "cloud_storage",
            &CloudStorageDto {
                roots: vec![SyncRootDto {
                    id: 0,
                    provider: "onedrive",
                    name: "OneDrive - Personal".to_owned(),
                    path: format!(r"{HOME}\OneDrive"),
                    measured: true,
                    local_bytes: 4096,
                    online_only_bytes: 8192,
                    pinned_bytes: 1024,
                    files: 3,
                    online_only_files: 1,
                    can_free_up: true,
                }],
                drivefs: Some(DriveFsDto {
                    drive: "C".to_owned(),
                    content_cache_bytes: 2048,
                    total_bytes: 4096,
                    accounts: 1,
                }),
            },
            Some(&CloudStorageDto {
                roots: Vec::new(),
                drivefs: None,
            }),
        ),
        plain(
            "free_up",
            &FreeUpDto {
                scan_id: 7,
                groups: vec![FreeUpGroupDto {
                    id: 0,
                    root: "OneDrive - Personal".to_owned(),
                    folder: format!(r"{HOME}\OneDrive\Fotos"),
                    bytes: 4096,
                    files: 2,
                }],
                total_bytes: 4096,
                total_files: 2,
                truncated: false,
            },
        ),
        plain(
            "free_up_report",
            &FreeUpReportDto {
                requested: 2,
                requested_bytes: 4096,
                freed_bytes: 4096,
                pending: 0,
                skipped: 1,
                failed: 0,
            },
        ),
        plain("stale_tasks", &StaleTasksDto { count: 1 }),
        case(
            "appearance",
            &crate::appearance::AppearanceDto {
                accent: Some("#0078d4".to_owned()),
                material: crate::settings::Material::Solid,
                blocked: Some(crate::appearance::Blocked::Transparency),
            },
            Some(&crate::appearance::AppearanceDto {
                accent: None,
                material: crate::settings::Material::Acrylic,
                blocked: None,
            }),
        ),
        plain(
            "about",
            &crate::ipc::about::AboutDto {
                version: "0.5.0".to_owned(),
                install: "portable",
                windows_build: 26200,
                arch: "x86_64",
            },
        ),
        plain(
            "crash_reports",
            &crate::reports::service::CrashReportsDto {
                available: true,
                permission: crate::settings::CrashReports::Ask,
                saved: true,
                reports: vec![crate::reports::service::CrashReportDto {
                    id: "0123456789abcdef0123456789abcdef".to_owned(),
                    kind: crate::reports::model::Kind::Panic,
                    payload: "{\n  \"schema\": 1\n}".to_owned(),
                }],
            },
        ),
        Case {
            name: "enums",
            full: json!({
                "error_code": variants!(ErrorCode => ErrorCode::InvalidArgument, ErrorCode::NotFound,
                    ErrorCode::NoScan, ErrorCode::Busy, ErrorCode::Rejected, ErrorCode::Cancelled,
                    ErrorCode::ReadOnly, ErrorCode::Failed, ErrorCode::UnsupportedInPortable,
                    ErrorCode::Internal),
                "category": Category::BAR_ORDER.iter().map(to_value).collect::<Vec<_>>(),
                "risk": variants!(Risk => Risk::Safe, Risk::Review, Risk::Dangerous),
                "method": variants!(Method => Method::Command, Method::Delete, Method::Recycle),
                "final_step": variants!(FinalStep => FinalStep::Tree, FinalStep::Rules,
                    FinalStep::Protected, FinalStep::Sizes),
                "scan_outcome": variants!(Outcome => Outcome::Completed, Outcome::Cancelled,
                    Outcome::Failed),
                "update_status": variants!(UpdateStatus => UpdateStatus::Disabled,
                    UpdateStatus::UpToDate, UpdateStatus::Available, UpdateStatus::Failed),
                "weekday": variants!(WeekdayDto => WeekdayDto::Monday, WeekdayDto::Tuesday,
                    WeekdayDto::Wednesday, WeekdayDto::Thursday, WeekdayDto::Friday,
                    WeekdayDto::Saturday, WeekdayDto::Sunday),
                "accent": variants!(crate::settings::Accent => crate::settings::Accent::Spacewise,
                    crate::settings::Accent::Windows),
                "crash_reports": variants!(crate::settings::CrashReports =>
                    crate::settings::CrashReports::Ask, crate::settings::CrashReports::Always,
                    crate::settings::CrashReports::Never),
                "material": variants!(crate::settings::Material => crate::settings::Material::Solid,
                    crate::settings::Material::Mica, crate::settings::Material::Acrylic),
                "appearance_blocked": variants!(crate::appearance::Blocked =>
                    crate::appearance::Blocked::Windows, crate::appearance::Blocked::Transparency,
                    crate::appearance::Blocked::Contrast),
                "crash_kind": variants!(crate::reports::model::Kind =>
                    crate::reports::model::Kind::Panic, crate::reports::model::Kind::Startup,
                    crate::reports::model::Kind::Ui),
                "task_mode": variants!(TaskMode => TaskMode::ScanOnly, TaskMode::Clean),
                "task_outcome": variants!(TaskOutcome => TaskOutcome::Scanned,
                    TaskOutcome::Cleaned, TaskOutcome::Skipped, TaskOutcome::Invalid,
                    TaskOutcome::Failed, TaskOutcome::Started),
                "update_phase": variants!(UpdatePhase => UpdatePhase::Downloading,
                    UpdatePhase::Installing),
                "item_result": item_results().iter().map(token_root).collect::<Vec<_>>(),
                "item_result_in_recycle_bin": in_recycle_bin_tokens(),
            }),
            minimal: None,
        },
    ]
}

/// Same rendering the files are written with: two-space JSON and a final newline.
fn render(case: &Case) -> String {
    let mut body = serde_json::Map::new();
    body.insert("full".to_owned(), case.full.clone());
    if let Some(minimal) = &case.minimal {
        body.insert("minimal".to_owned(), minimal.clone());
    }
    let mut text = serde_json::to_string_pretty(&Value::Object(body)).expect("renders");
    text.push('\n');
    text
}

#[test]
fn the_dto_fixtures_match_what_rust_serializes() {
    let update = std::env::var_os(UPDATE_VAR).is_some_and(|v| v == "1");
    let dir = dir();
    let mut stale = Vec::new();
    for case in cases() {
        let path = dir.join(format!("{}.json", case.name));
        let want = render(&case);
        let have = std::fs::read_to_string(&path).ok();
        if have.as_deref() == Some(want.as_str()) {
            continue;
        }
        if update {
            std::fs::create_dir_all(&dir).expect("fixture folder");
            std::fs::write(&path, want).expect("fixture written");
        } else {
            stale.push(case.name);
        }
    }
    assert!(
        stale.is_empty(),
        "the IPC contract fixtures are stale or missing: {stale:?}. A DTO changed: run \
         `{UPDATE_VAR}=1 cargo test -p spacewise-app contract`, then update src/ipc/types.ts \
         until `pnpm vitest run src/ipc/contract` passes"
    );
}

#[test]
fn no_fixture_is_left_without_a_dto() {
    let names: Vec<String> = cases().iter().map(|c| format!("{}.json", c.name)).collect();
    let Ok(read) = std::fs::read_dir(dir()) else {
        return; // The other test reports the missing folder.
    };
    for entry in read.flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        assert!(
            names.contains(&file),
            "{file} is in __contract__ but no DTO produces it: delete it"
        );
    }
}
