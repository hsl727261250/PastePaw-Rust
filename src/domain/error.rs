use std::fmt;

/// Domain-level error shared across core rules, application services, and adapters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainError {
    ClipNotFound(String),
    UnsupportedAiContent,
    MissingAiApiKey,
    EmptyPrompt,
    Storage(String),
    Clipboard(String),
    External(String),
}

impl fmt::Display for DomainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ClipNotFound(id) => write!(f, "Clip not found: {id}"),
            Self::UnsupportedAiContent => write!(f, "AI Q&A only supports text clips"),
            Self::MissingAiApiKey => write!(f, "AI API key is missing in settings"),
            Self::EmptyPrompt => write!(f, "Prompt cannot be empty"),
            Self::Storage(msg) => write!(f, "Storage error: {msg}"),
            Self::Clipboard(msg) => write!(f, "Clipboard error: {msg}"),
            Self::External(msg) => write!(f, "External error: {msg}"),
        }
    }
}

impl std::error::Error for DomainError {}

pub type DomainResult<T> = Result<T, DomainError>;
