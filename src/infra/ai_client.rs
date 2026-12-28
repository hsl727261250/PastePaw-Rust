use crate::domain::ai::{AiRequest, AiSettings};
use crate::domain::error::{DomainError, DomainResult};
use crate::domain::ports::AiClient;

/// OpenAI-compatible HTTP client supporting custom `base_url`, `api_key`, and `model`.
#[derive(Default)]
pub struct OpenAiCompatibleClient;

impl AiClient for OpenAiCompatibleClient {
    fn ask(&self, _request: &AiRequest, _config: &AiSettings) -> DomainResult<String> {
        Err(DomainError::External(
            "OpenAiCompatibleClient not implemented yet".to_string(),
        ))
    }
}
