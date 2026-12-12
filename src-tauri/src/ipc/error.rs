//! Typed error of every IPC command (REQ-057, REQ-061). The UI branches on `code`; `message` is
//! plain Spanish text and never carries a stack trace or a panic payload.

use serde::Serialize;

/// What went wrong, in a closed list the UI can switch on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ErrorCode {
    /// An argument is out of bounds, too long or not one of the allowed values.
    InvalidArgument,
    /// The id does not exist (drive, scan, node) or belongs to an older scan.
    NotFound,
    /// There is no finished scan to read from.
    NoScan,
    /// Another scan or cleanup is running (REQ-078).
    Busy,
    /// The order does not match the stored plan, or asks for something the seed does not
    /// allow (REQ-026, REQ-050, REQ-076). Nothing was touched.
    Rejected,
    /// The user answered «Cancelar» in a native confirmation. Nothing was done.
    Cancelled,
    /// The settings file comes from a newer version and cannot be rewritten.
    ReadOnly,
    /// The operation was valid but failed (disk, file system).
    Failed,
    /// Scheduling needs the installed app: this copy has no `spacewise-cli.exe` next to it
    /// (portable mode, REQ-079). Nothing was touched.
    UnsupportedInPortable,
    /// A bug: the command panicked and the app kept running.
    Internal,
}

/// Error returned by the commands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[error("{code:?}: {message}")]
pub struct IpcError {
    pub code: ErrorCode,
    pub message: String,
}

impl IpcError {
    fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidArgument, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, message)
    }

    pub fn no_scan() -> Self {
        Self::new(ErrorCode::NoScan, "no hay un análisis terminado")
    }

    pub fn rejected(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Rejected, message)
    }

    pub fn cancelled(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Cancelled, message)
    }

    pub fn busy(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Busy, message)
    }

    pub fn failed(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Failed, message)
    }

    pub fn read_only(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::ReadOnly, message)
    }

    pub fn unsupported_in_portable() -> Self {
        Self::new(
            ErrorCode::UnsupportedInPortable,
            "la programación de tareas necesita la versión instalada, o la portable con el fichero «portable» en una carpeta solo tuya de una unidad fija",
        )
    }

    pub fn unsupported_in_portable_update() -> Self {
        Self::new(
            ErrorCode::UnsupportedInPortable,
            "esta versión no trae el paquete portable firmado: descarga la nueva desde la página de versiones",
        )
    }

    pub fn internal() -> Self {
        Self::new(
            ErrorCode::Internal,
            "fallo interno inesperado; la aplicación sigue funcionando",
        )
    }
}

pub type IpcResult<T> = Result<T, IpcError>;
