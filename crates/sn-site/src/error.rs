use std::fmt;
use std::io;

#[derive(Debug)]
pub enum SiteError {
    Io(io::Error),
    CliUsage(String),
    InvalidManifest(String),
    SecurityViolation(String),
    BrokenLink(String),
    BudgetExceeded(String),
    CompilerError(String),
    DeployFailure(String),
}

impl fmt::Display for SiteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::CliUsage(m) => write!(f, "{m}"),
            Self::InvalidManifest(m) => write!(f, "Invalid manifest: {m}"),
            Self::SecurityViolation(m) => write!(f, "Security check failed: {m}"),
            Self::BrokenLink(m) => write!(f, "Broken link: {m}"),
            Self::BudgetExceeded(m) => write!(f, "Budget exceeded: {m}"),
            Self::CompilerError(m) => write!(f, "Compiler error: {m}"),
            Self::DeployFailure(m) => write!(f, "Deploy failed: {m}"),
        }
    }
}

impl std::error::Error for SiteError {}

impl From<io::Error> for SiteError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}
