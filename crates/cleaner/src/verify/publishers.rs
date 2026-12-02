//! What each executable must be (REQ-073): the expected Authenticode publisher, or the table key
//! whose hashes identify an unsigned build, or "local build" (never verifiable).

use spacewise_rules::model::ToolId;

use crate::command::LaunchForm;

/// Expected identity of the executable that is started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExeExpectation {
    /// Signed by one of these publishers (certificate simple display name, exact match).
    Publisher(&'static [&'static str]),
    /// Unsigned official build: its SHA-256 must be a file of this table key.
    Table(&'static str),
    /// Built locally (`cargo install`): no signature and no publishable hash.
    LocalBuild,
}

/// `node.exe`.
pub const NODE: ExeExpectation = ExeExpectation::Publisher(&["OpenJS Foundation"]);
/// `python.exe`.
pub const PYTHON: ExeExpectation = ExeExpectation::Publisher(&["Python Software Foundation"]);
/// `dotnet.exe`.
pub const DOTNET: ExeExpectation = ExeExpectation::Publisher(&["Microsoft Corporation"]);

/// Expectation for the executable of `tool` launched as `form`.
#[must_use]
pub fn expectation(tool: ToolId, form: LaunchForm) -> ExeExpectation {
    match form {
        LaunchForm::NodeScript { .. } => NODE,
        LaunchForm::PythonPip => PYTHON,
        LaunchForm::Exe { .. } => match tool {
            ToolId::Dotnet => DOTNET,
            ToolId::Uv => ExeExpectation::Table("uv"),
            ToolId::Pnpm => ExeExpectation::Table("pnpm-standalone"),
            ToolId::CargoCache | ToolId::Npm | ToolId::Yarn | ToolId::Pip => {
                ExeExpectation::LocalBuild
            }
        },
    }
}

/// Table key of the package verified file by file (JS tools and `pip`).
#[must_use]
pub fn package_key(tool: ToolId) -> Option<&'static str> {
    match tool {
        ToolId::Npm => Some("npm"),
        ToolId::Pnpm => Some("pnpm"),
        ToolId::Yarn => Some("yarn"),
        ToolId::Pip => Some("pip"),
        ToolId::Uv | ToolId::Dotnet | ToolId::CargoCache => None,
    }
}
