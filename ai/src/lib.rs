//! PolyStream AI module

pub mod config;
pub mod executor;
pub mod memory;
pub mod prompt;
pub mod providers;

use poly_stream_common::error::{PolyStreamError, Result};

pub use config::{AiConfig, AiDefaultConfig, AiProviderConfig, AiProviderKind};
pub use executor::{execute_command, CommandExecution};
pub use memory::AiMemory;
pub use prompt::{build_chat_messages, build_system_prompt, parse_natural_language, PromptIntent};
pub use providers::AiProvider;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiRole {
    System,
    User,
    Assistant,
}

impl AiRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::System => "system",
            Self::User => "user",
            Self::Assistant => "assistant",
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AiMessage {
    pub role: AiRole,
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct AiRequest {
    pub model: String,
    pub messages: Vec<AiMessage>,
    pub temperature: f64,
    pub max_tokens: u32,
    pub stream: bool,
}

#[derive(Debug, Clone)]
pub struct AiResponse {
    pub content: String,
    pub raw: Option<serde_json::Value>,
}

pub struct AiService {
    provider: Box<dyn AiProvider>,
    provider_kind: AiProviderKind,
    model: String,
    config: AiConfig,
}

impl AiService {
    pub fn new(provider: Option<&str>, model: Option<&str>) -> Result<Self> {
        let config = AiConfig::load()?;
        Self::from_config(config, provider, model)
    }

    pub fn from_config(
        config: AiConfig,
        provider: Option<&str>,
        model: Option<&str>,
    ) -> Result<Self> {
        if !config.enabled {
            return Err(PolyStreamError::AI(
                "AI module is disabled in configuration".to_string(),
            ));
        }

        let provider_kind = provider
            .map(AiProviderKind::parse)
            .transpose()?
            .unwrap_or(config.default_provider.clone());

        let provider_impl = providers::create_provider(provider_kind.clone(), &config)?;

        let resolved_model = model
            .map(ToOwned::to_owned)
            .or_else(|| config.default_model_for(&provider_kind))
            .ok_or_else(|| {
                PolyStreamError::Config(format!(
                    "missing default model for provider `{}`",
                    provider_kind.as_str()
                ))
            })?;

        Ok(Self {
            provider: provider_impl,
            provider_kind,
            model: resolved_model,
            config,
        })
    }

    pub async fn chat(&self, input: &str) -> Result<AiResponse> {
        let messages = build_chat_messages(input);
        self.send_messages(messages).await
    }

    pub async fn chat_with_history(
        &self,
        history: &[AiMessage],
        input: &str,
        notes_context: Option<&str>,
    ) -> Result<AiResponse> {
        let mut system = build_system_prompt();
        if let Some(notes) = notes_context {
            system.push_str("\n\n");
            system.push_str(notes);
        }
        let mut messages = vec![AiMessage {
            role: AiRole::System,
            content: system,
        }];
        messages.extend_from_slice(history);
        messages.push(AiMessage {
            role: AiRole::User,
            content: input.to_string(),
        });
        self.send_messages(messages).await
    }

    async fn send_messages(&self, messages: Vec<AiMessage>) -> Result<AiResponse> {
        let req = AiRequest {
            model: self.model.clone(),
            messages,
            temperature: self.config.default.temperature,
            max_tokens: self.config.default.max_tokens,
            stream: false,
        };
        self.provider.send_message(&req).await
    }

    pub fn provider_kind(&self) -> &AiProviderKind {
        &self.provider_kind
    }

    pub fn model(&self) -> &str {
        &self.model
    }
}
