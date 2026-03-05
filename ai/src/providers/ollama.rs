use std::{future::Future, pin::Pin};

use poly_stream_common::error::{PolyStreamError, Result};
use serde_json::json;

use crate::{
    config::{AiProviderConfig, AiProviderKind},
    AiRequest, AiResponse,
};

use super::AiProvider;

pub struct OllamaProvider {
    client: reqwest::Client,
    base_url: String,
}

impl OllamaProvider {
    pub fn new(client: reqwest::Client, cfg: &AiProviderConfig) -> Self {
        Self {
            client,
            base_url: cfg
                .url
                .clone()
                .unwrap_or_else(|| "http://localhost:11434".to_string()),
        }
    }
}

impl AiProvider for OllamaProvider {
    fn kind(&self) -> AiProviderKind {
        AiProviderKind::Ollama
    }

    fn send_message<'a>(
        &'a self,
        request: &'a AiRequest,
    ) -> Pin<Box<dyn Future<Output = Result<AiResponse>> + Send + 'a>> {
        Box::pin(async move {
            let url = format!("{}/api/chat", self.base_url.trim_end_matches('/'));
            let body = json!({
                "model": request.model,
                "stream": request.stream,
                "messages": request
                    .messages
                    .iter()
                    .map(|m| json!({"role": m.role.as_str(), "content": m.content}))
                    .collect::<Vec<_>>(),
                "options": {
                    "temperature": request.temperature,
                    "num_predict": request.max_tokens,
                }
            });

            let resp = self
                .client
                .post(url)
                .json(&body)
                .send()
                .await
                .map_err(|e| PolyStreamError::Network(e.to_string()))?;

            let status = resp.status();
            let json: serde_json::Value = resp
                .json()
                .await
                .map_err(|e| PolyStreamError::AI(format!("ollama invalid response: {e}")))?;

            if !status.is_success() {
                return Err(PolyStreamError::Api(format!(
                    "ollama request failed: {status} {json}"
                )));
            }

            let content = json
                .get("message")
                .and_then(|msg| msg.get("content"))
                .and_then(|v| v.as_str())
                .map(ToOwned::to_owned)
                .ok_or_else(|| {
                    PolyStreamError::AI("ollama response missing content".to_string())
                })?;

            Ok(AiResponse {
                content,
                raw: Some(json),
            })
        })
    }
}
