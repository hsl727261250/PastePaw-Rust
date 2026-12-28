/// Connection settings for an OpenAI-compatible AI endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiSettings {
    pub api_key: String,
    pub model: String,
    pub base_url: String,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            model: "gpt-4o-mini".to_string(),
            base_url: "https://api.openai.com/v1".to_string(),
        }
    }
}

/// Request sent when the user asks AI about a selected text clip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiRequest {
    pub context_text: String,
    pub prompt: String,
}

/// Quick-action prompts optionally surfaced in the Ask AI panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickPrompt {
    Summarize,
    Translate,
    ExplainCode,
    FixGrammar,
}

impl QuickPrompt {
    pub fn label(self) -> &'static str {
        match self {
            Self::Summarize => "Summarize",
            Self::Translate => "Translate",
            Self::ExplainCode => "Explain Code",
            Self::FixGrammar => "Fix Grammar",
        }
    }

    pub fn prompt(self) -> &'static str {
        match self {
            Self::Summarize => "Summarize this content concisely.",
            Self::Translate => "Translate this content clearly.",
            Self::ExplainCode => "Explain what this code does.",
            Self::FixGrammar => "Fix grammar and improve clarity.",
        }
    }
}
