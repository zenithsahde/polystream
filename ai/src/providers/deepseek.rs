use std::{future::Future, pin::Pin};

use poly_stream_common::error::{PolyStreamError, Result};
use serde_json::json;

use crate::{
    config::{AiProviderConfig, AiProviderKind},
    AiRequest, AiResponse,
};

use super::{require_api_key, AiProvider};

const DEEPSEEK_URL: &str = "https://api.deepseek.com/v1/chat/completions";

pub struct DeepSeekProvider {
    client: reqwest::Client,
    api_key: String,
}

impl DeepSeekProvider {
    pub fn new(client: reqwest::Client, cfg: &AiProviderConfig) -> Result<Self> {
        Ok(Self {
            client,
            api_key: require_api_key("deepseek", &cfg.api_key)?,
        })
    }
}

impl AiProvider for DeepSeekProvider {
    fn kind(&self) -> AiProviderKind {
        AiProviderKind::Deepseek
    }

    fn send_message<'a>(
        &'a self,
        request: &'a AiRequest,
    ) -> Pin<Box<dyn Future<Output = Result<AiResponse>> + Send + 'a>> {
        Box::pin(async move {
            let body = json!({
                "model": request.model,
                "temperature": request.temperature,
                "max_tokens": request.max_tokens,
                "stream": request.stream,
                "messages": request
                    .messages
                    .iter()
                    .map(|m| json!({"role": m.role.as_str(), "content": m.content}))
                    .collect::<Vec<_>>()
            });

            let resp = self
                .client
                .post(DEEPSEEK_URL)
                .bearer_auth(&self.api_key)
                .json(&body)
                .send()
                .await
                .map_err(|e| PolyStreamError::Network(e.to_string()))?;

            let status = resp.status();
            let json: serde_json::Value = resp
                .json()
                .await
                .map_err(|e| PolyStreamError::AI(format!("deepseek invalid response: {e}")))?;

            if !status.is_success() {
                return Err(PolyStreamError::Api(format!(
                    "deepseek request failed: {status} {json}"
                )));
            }

            let content = json
                .get("choices")
                .and_then(|v| v.as_array())
                .and_then(|arr| arr.first())
                .and_then(|choice| choice.get("message"))
                .and_then(|msg| msg.get("content"))
                .and_then(|v| v.as_str())
                .map(ToOwned::to_owned)
                .ok_or_else(|| {
                    PolyStreamError::AI("deepseek response missing content".to_string())
                })?;

            Ok(AiResponse {
                content,
                raw: Some(json),
            })
        })
    }
}
