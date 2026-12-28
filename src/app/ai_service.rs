use std::sync::Arc;

use crate::app::settings_service::SettingsService;
use crate::domain::ai::AiRequest;
use crate::domain::clip::ClipId;
use crate::domain::error::{DomainError, DomainResult};
use crate::domain::ports::{AiClient, ClipRepository};

/// Orchestrates asking AI about a selected text clip.
pub struct AiService {
    repo: Arc<dyn ClipRepository>,
    settings: Arc<SettingsService>,
    client: Arc<dyn AiClient>,
}

impl AiService {
    pub fn new(
        repo: Arc<dyn ClipRepository>,
        settings: Arc<SettingsService>,
        client: Arc<dyn AiClient>,
    ) -> Self {
        Self {
            repo,
            settings,
            client,
        }
    }

    pub fn ask_about_clip(&self, clip_id: &ClipId, prompt: &str) -> DomainResult<String> {
        let trimmed_prompt = prompt.trim();
        if trimmed_prompt.is_empty() {
            return Err(DomainError::EmptyPrompt);
        }

        let clip = self
            .repo
            .get(clip_id)?
            .ok_or_else(|| DomainError::ClipNotFound(clip_id.0.clone()))?;

        let text = clip
            .content
            .as_ai_input_text()
            .ok_or(DomainError::UnsupportedAiContent)?;

        let ai_settings = self.settings.get().ai;
        if ai_settings.api_key.trim().is_empty() {
            return Err(DomainError::MissingAiApiKey);
        }

        self.client.ask(
            &AiRequest {
                context_text: text.to_string(),
                prompt: trimmed_prompt.to_string(),
            },
            &ai_settings,
        )
    }
}
