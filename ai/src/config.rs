use std::{
    env, fs,
    path::{Path, PathBuf},
};

use poly_stream_common::error::{PolyStreamError, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AiProviderKind {
    Anthropic,
    Openai,
    Deepseek,
    Ollama,
}

impl AiProviderKind {
    pub fn parse(input: &str) -> Result<Self> {
        match input.trim().to_lowercase().as_str() {
            "anthropic" => Ok(Self::Anthropic),
            "openai" => Ok(Self::Openai),
            "deepseek" => Ok(Self::Deepseek),
            "ollama" => Ok(Self::Ollama),
            other => Err(PolyStreamError::Validation(format!(
                "unsupported AI provider `{other}`"
            ))),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            Self::Openai => "openai",
            Self::Deepseek => "deepseek",
            Self::Ollama => "ollama",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiConfig {
    pub enabled: bool,
    pub default_provider: AiProviderKind,
    pub providers: AiProvidersConfig,
    pub default: AiDefaultConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiProvidersConfig {
    pub anthropic: AiProviderConfig,
    pub openai: AiProviderConfig,
    pub deepseek: AiProviderConfig,
    pub ollama: AiProviderConfig,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AiProviderConfig {
    pub api_key: Option<String>,
    pub default_model: Option<String>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiDefaultConfig {
    pub temperature: f64,
    pub max_tokens: u32,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            default_provider: AiProviderKind::Anthropic,
            providers: AiProvidersConfig::default(),
            default: AiDefaultConfig::default(),
        }
    }
}

impl Default for AiProvidersConfig {
    fn default() -> Self {
        Self {
            anthropic: AiProviderConfig {
                api_key: None,
                default_model: Some("claude-sonnet-4-20250514".to_string()),
                url: None,
            },
            openai: AiProviderConfig {
                api_key: None,
                default_model: Some("gpt-4o".to_string()),
                url: None,
            },
            deepseek: AiProviderConfig {
                api_key: None,
                default_model: Some("deepseek-chat".to_string()),
                url: None,
            },
            ollama: AiProviderConfig {
                api_key: None,
                default_model: Some("llama2".to_string()),
                url: Some("http://localhost:11434".to_string()),
            },
        }
    }
}

impl Default for AiDefaultConfig {
    fn default() -> Self {
        Self {
            temperature: 0.7,
            max_tokens: 4096,
        }
    }
}

impl AiConfig {
    pub fn load() -> Result<Self> {
        for path in config_candidates() {
            if path.exists() {
                return Self::load_from_path(path);
            }
        }
        Ok(Self::default())
    }

    pub fn load_from_path<P: AsRef<Path>>(path: P) -> Result<Self> {
        let path_ref = path.as_ref();
        let content = fs::read_to_string(path_ref).map_err(|e| {
            PolyStreamError::Config(format!(
                "failed to read AI config `{}`: {e}",
                path_ref.display()
            ))
        })?;

        let value: toml::Value = toml::from_str(&content).map_err(|e| {
            PolyStreamError::Config(format!(
                "failed to parse AI config `{}`: {e}",
                path_ref.display()
            ))
        })?;

        let mut ai_value = value.get("ai").cloned().unwrap_or(value);
        expand_env_in_value(&mut ai_value);

        ai_value.try_into().map_err(|e| {
            PolyStreamError::Config(format!(
                "failed to decode AI config `{}`: {e}",
                path_ref.display()
            ))
        })
    }

    pub fn default_model_for(&self, provider: &AiProviderKind) -> Option<String> {
        match provider {
            AiProviderKind::Anthropic => self.providers.anthropic.default_model.clone(),
            AiProviderKind::Openai => self.providers.openai.default_model.clone(),
            AiProviderKind::Deepseek => self.providers.deepseek.default_model.clone(),
            AiProviderKind::Ollama => self.providers.ollama.default_model.clone(),
        }
    }

    pub fn provider_config(&self, provider: &AiProviderKind) -> &AiProviderConfig {
        match provider {
            AiProviderKind::Anthropic => &self.providers.anthropic,
            AiProviderKind::Openai => &self.providers.openai,
            AiProviderKind::Deepseek => &self.providers.deepseek,
            AiProviderKind::Ollama => &self.providers.ollama,
        }
    }
}

fn config_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();

    if let Ok(path) = env::var("POLY_STREAM_AI_CONFIG") {
        out.push(PathBuf::from(path));
    }

    if let Some(mut base) = dirs::config_dir() {
        base.push("poly-stream");
        out.push(base.join("ai.toml"));
        out.push(base.join("config.toml"));
    }

    out.push(PathBuf::from("ai.toml"));
    out.push(PathBuf::from("config.toml"));
    out
}

fn expand_env_in_value(value: &mut toml::Value) {
    match value {
        toml::Value::String(s) => *s = expand_env_tokens(s),
        toml::Value::Array(items) => {
            for item in items {
                expand_env_in_value(item);
            }
        }
        toml::Value::Table(table) => {
            for (_, entry) in table.iter_mut() {
                expand_env_in_value(entry);
            }
        }
        _ => {}
    }
}

fn expand_env_tokens(input: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0usize;

    while i < chars.len() {
        if chars[i] == '$' && i + 1 < chars.len() && chars[i + 1] == '{' {
            let mut j = i + 2;
            while j < chars.len() && chars[j] != '}' {
                j += 1;
            }
            if j < chars.len() && chars[j] == '}' {
                let key: String = chars[i + 2..j].iter().collect();
                if let Ok(val) = env::var(&key) {
                    out.push_str(&val);
                }
                i = j + 1;
                continue;
            }
        }

        out.push(chars[i]);
        i += 1;
    }

    out
}
