use std::{future::Future, pin::Pin};

use poly_stream_common::error::{PolyStreamError, Result};

use crate::{
    config::{AiConfig, AiProviderKind},
    AiRequest, AiResponse,
};

pub mod anthropic;
pub mod deepseek;
pub mod ollama;
pub mod openai;

pub trait AiProvider: Send + Sync {
    fn kind(&self) -> AiProviderKind;

    fn send_message<'a>(
        &'a self,
        request: &'a AiRequest,
    ) -> Pin<Box<dyn Future<Output = Result<AiResponse>> + Send + 'a>>;
}

pub fn create_provider(provider: AiProviderKind, config: &AiConfig) -> Result<Box<dyn AiProvider>> {
    let client = reqwest::Client::new();

    match provider {
        AiProviderKind::Anthropic => Ok(Box::new(anthropic::AnthropicProvider::new(
            client,
            config.provider_config(&AiProviderKind::Anthropic),
        )?)),
        AiProviderKind::Openai => Ok(Box::new(openai::OpenAiProvider::new(
            client,
            config.provider_config(&AiProviderKind::Openai),
        )?)),
        AiProviderKind::Deepseek => Ok(Box::new(deepseek::DeepSeekProvider::new(
            client,
            config.provider_config(&AiProviderKind::Deepseek),
        )?)),
        AiProviderKind::Ollama => Ok(Box::new(ollama::OllamaProvider::new(
            client,
            config.provider_config(&AiProviderKind::Ollama),
        ))),
    }
}

fn missing_key(provider: &str) -> PolyStreamError {
    PolyStreamError::Config(format!(
        "missing api_key for provider `{provider}` (set in [ai.providers.{provider}])"
    ))
}

pub(crate) fn require_api_key(provider: &str, key: &Option<String>) -> Result<String> {
    key.clone().ok_or_else(|| missing_key(provider))
}
