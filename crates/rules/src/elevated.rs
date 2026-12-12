//! What the elevated helper does for each rule with `requires_admin` (REQ-093).
//!
//! The table is compiled into the binary. The helper receives a rule id and nothing else; the
//! action, the paths and the exception to the protected list all come from here and from the
//! embedded seed. A rule that is not in the table stays informative.

/// What the helper does for a rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ElevatedAction {
    /// Empties the folders (or deletes the single file) the rule designates.
    DeleteContents,
    /// Stops the Windows Update service, empties the folder and starts the service again.
    UpdateCache,
    /// `Delete-DeliveryOptimizationCache`, the official cmdlet.
    DeliveryOptimization,
    /// Compacts the virtual disks the rule designates; it never deletes them.
    CompactVirtualDisks,
    /// Windows' own disk cleanup, only for the previous installation of Windows.
    PreviousWindows,
    /// `DISM /Online /Cleanup-Image /StartComponentCleanup`.
    ComponentCleanup,
    /// `powercfg /h off`.
    HibernateOff,
}

impl ElevatedAction {
    /// The helper deletes files itself, so the protected list and REQ-031 apply to every item.
    #[must_use]
    pub const fn deletes_files(self) -> bool {
        matches!(self, Self::DeleteContents | Self::UpdateCache)
    }
}

struct Entry {
    rule: &'static str,
    action: ElevatedAction,
    /// Exact folders or files carved out of the protected list, for this rule only.
    except: &'static [&'static str],
}

/// Not listed on purpose, so they stay informative: `prefetch` and `package-cache` (dangerous,
/// with no official tool that cleans them) and `pagefile` (its official way is a settings
/// dialog).
const TABLE: &[Entry] = &[
    Entry {
        rule: "docker-vhdx",
        action: ElevatedAction::CompactVirtualDisks,
        except: &[],
    },
    Entry {
        rule: "wsl-distro-vhdx",
        action: ElevatedAction::CompactVirtualDisks,
        except: &[],
    },
    Entry {
        rule: "windows-temp",
        action: ElevatedAction::DeleteContents,
        except: &["%SystemRoot%\\Temp"],
    },
    Entry {
        rule: "windows-update-cache",
        action: ElevatedAction::UpdateCache,
        except: &["%SystemRoot%\\SoftwareDistribution\\Download"],
    },
    Entry {
        rule: "delivery-optimization",
        action: ElevatedAction::DeliveryOptimization,
        except: &[],
    },
    Entry {
        rule: "wer-reports",
        action: ElevatedAction::DeleteContents,
        except: &[],
    },
    Entry {
        rule: "kernel-dumps",
        action: ElevatedAction::DeleteContents,
        except: &[
            "%SystemRoot%\\MEMORY.DMP",
            "%SystemRoot%\\Minidump",
            "%SystemRoot%\\LiveKernelReports",
        ],
    },
    Entry {
        rule: "windows-logs",
        action: ElevatedAction::DeleteContents,
        except: &["%SystemRoot%\\Logs"],
    },
    Entry {
        rule: "nvidia-app-ota",
        action: ElevatedAction::DeleteContents,
        except: &[],
    },
    Entry {
        rule: "game-pso-libs",
        action: ElevatedAction::DeleteContents,
        except: &[],
    },
    Entry {
        rule: "hiberfil",
        action: ElevatedAction::HibernateOff,
        except: &[],
    },
    Entry {
        rule: "winsxs",
        action: ElevatedAction::ComponentCleanup,
        except: &[],
    },
    Entry {
        rule: "windows-old",
        action: ElevatedAction::PreviousWindows,
        except: &[],
    },
];

/// The action of a rule, or `None` when the helper does nothing for it.
#[must_use]
pub fn action(rule_id: &str) -> Option<ElevatedAction> {
    TABLE.iter().find(|e| e.rule == rule_id).map(|e| e.action)
}

/// Paths the rule may empty although the protected list covers them (templates).
#[must_use]
pub fn exceptions(rule_id: &str) -> &'static [&'static str] {
    TABLE
        .iter()
        .find(|e| e.rule == rule_id)
        .map_or(&[], |e| e.except)
}

/// Ids of the table, in order.
pub fn rule_ids() -> impl Iterator<Item = &'static str> {
    TABLE.iter().map(|e| e.rule)
}
