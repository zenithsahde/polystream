use std::{future::Future, pin::Pin};

use poly_stream_common::error::{PolyStreamError, Result};
use serde_json::json;

use crate::{
    config::{AiProviderConfig, AiProviderKind},
    AiRequest, AiResponse,
};

use super::{require_api_key, AiProvider};

const DEFAULT_ANTHROPIC_URL: &str = "https://api.anthropic.com/v1/messages";

pub struct AnthropicProvider {
    client: reqwest::Client,
    api_key: String,
    url: String,
}

impl AnthropicProvider {
    pub fn new(client: reqwest::Client, cfg: &AiProviderConfig) -> Result<Self> {
        let url = cfg
            .url
            .as_deref()
            .map(|u| {
                if u.ends_with("/v1/messages") {
                    u.to_string()
                } else {
                    format!("{}/v1/messages", u.trim_end_matches('/'))
                }
            })
            .unwrap_or_else(|| DEFAULT_ANTHROPIC_URL.to_string());
        Ok(Self {
            client,
            api_key: require_api_key("anthropic", &cfg.api_key)?,
            url,
        })
    }
}

impl AiProvider for AnthropicProvider {
    fn kind(&self) -> AiProviderKind {
        AiProviderKind::Anthropic
    }

    fn send_message<'a>(
        &'a self,
        request: &'a AiRequest,
    ) -> Pin<Box<dyn Future<Output = Result<AiResponse>> + Send + 'a>> {
        Box::pin(async move {
            let system_text: String = request
                .messages
                .iter()
                .filter(|m| matches!(m.role, crate::AiRole::System))
                .map(|m| m.content.as_str())
                .collect::<Vec<_>>()
                .join("\n");

            let mut body = json!({
                "model": request.model,
                "max_tokens": request.max_tokens,
                "temperature": request.temperature,
                "messages": request
                    .messages
                    .iter()
                    .filter(|m| !matches!(m.role, crate::AiRole::System))
                    .map(|m| json!({"role": m.role.as_str(), "content": m.content}))
                    .collect::<Vec<_>>()
            });

            if !system_text.is_empty() {
                body["system"] = json!(system_text);
            }

            let resp = self
                .client
                .post(&self.url)
                .header("x-api-key", &self.api_key)
                .header("anthropic-version", "2023-06-01")
                .json(&body)
                .send()
                .await
                .map_err(|e| PolyStreamError::Network(e.to_string()))?;

            let status = resp.status();
            let json: serde_json::Value = resp
                .json()
                .await
                .map_err(|e| PolyStreamError::AI(format!("anthropic invalid response: {e}")))?;

            if !status.is_success() {
                return Err(PolyStreamError::Api(format!(
                    "anthropic request failed: {status} {json}"
                )));
            }

            let content = json
                .get("content")
                .and_then(|v| v.as_array())
                .and_then(|arr| {
                    arr.iter().find_map(|item| {
                        if item.get("type").and_then(|v| v.as_str()) == Some("text") {
                            item.get("text")
                                .and_then(|v| v.as_str())
                                .map(ToOwned::to_owned)
                        } else {
                            None
                        }
                    })
                })
                .ok_or_else(|| {
                    PolyStreamError::AI("anthropic response missing content".to_string())
                })?;

            Ok(AiResponse {
                content,
                raw: Some(json),
            })
        })
    }
}
