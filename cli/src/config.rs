use std::{fs, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{CliError, CliResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CliConfig {
    pub database: DatabaseConfig,
    pub polygon: PolygonConfig,
    pub collection: CollectionConfig,
    pub collector: CollectorConfig,
    pub subscriptions: SubscriptionConfig,
    pub storage: StorageConfig,
    pub ai: AiConfig,
    pub monitoring: MonitoringConfig,
    pub daemon: DaemonConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DatabaseConfig {
    #[serde(rename = "type")]
    pub db_type: String,
    pub host: String,
    pub port: u16,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PolygonConfig {
    pub rpc_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CollectionConfig {
    pub auto_discover: bool,
    pub tags: Vec<String>,
    pub wallet_watch: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CollectorConfig {
    pub enabled: bool,
    pub buffer_size: usize,
    pub flush_interval_ms: u64,
    pub ws: CollectorWsConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CollectorWsConfig {
    pub url: String,
    pub reconnect_delay_ms: u64,
    pub max_reconnect_attempts: usize,
}

impl Default for CollectorWsConfig {
    fn default() -> Self {
        Self {
            url: "wss://ws-subscriptions-clob.polymarket.com/ws/market".to_string(),
            reconnect_delay_ms: 5_000,
            max_reconnect_attempts: 10,
        }
    }
}

impl Default for CollectorConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            buffer_size: 1_000,
            flush_interval_ms: 1_000,
            ws: CollectorWsConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StorageConfig {
    pub compress: bool,
    pub backup_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SubscriptionConfig {
    pub markets: Vec<String>,
    pub wallets: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiConfig {
    pub enabled: bool,
    pub default_provider: String,
    pub providers: AiProvidersConfig,
    pub default: AiDefaultConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiProvidersConfig {
    pub anthropic: AiProviderProfile,
    pub openai: AiProviderProfile,
    pub deepseek: AiProviderProfile,
    pub ollama: AiProviderProfile,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AiProviderProfile {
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

impl Default for AiDefaultConfig {
    fn default() -> Self {
        Self {
            temperature: 0.7,
            max_tokens: 4096,
        }
    }
}

impl Default for AiProvidersConfig {
    fn default() -> Self {
        Self {
            anthropic: AiProviderProfile {
                api_key: Some("${ANTHROPIC_API_KEY}".to_string()),
                default_model: Some("claude-sonnet-4-20250514".to_string()),
                url: None,
            },
            openai: AiProviderProfile {
                api_key: Some("${OPENAI_API_KEY}".to_string()),
                default_model: Some("gpt-4o".to_string()),
                url: None,
            },
            deepseek: AiProviderProfile {
                api_key: Some("${DEEPSEEK_API_KEY}".to_string()),
                default_model: Some("deepseek-chat".to_string()),
                url: None,
            },
            ollama: AiProviderProfile {
                api_key: None,
                default_model: Some("llama2".to_string()),
                url: Some("http://localhost:11434".to_string()),
            },
        }
    }
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            default_provider: "anthropic".to_string(),
            providers: AiProvidersConfig::default(),
            default: AiDefaultConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MonitoringConfig {
    pub alert_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DaemonConfig {
    pub enabled: bool,
}

impl Default for CliConfig {
    fn default() -> Self {
        Self {
            database: DatabaseConfig {
                db_type: "postgresql".to_string(),
                host: "localhost".to_string(),
                port: 5432,
                name: "poly_stream".to_string(),
            },
            polygon: PolygonConfig {
                rpc_url: "https://polygon-rpc.com".to_string(),
            },
            collection: CollectionConfig {
                auto_discover: true,
                tags: vec!["crypto".to_string(), "politics".to_string()],
                wallet_watch: Vec::new(),
            },
            collector: CollectorConfig::default(),
            subscriptions: SubscriptionConfig::default(),
            storage: StorageConfig {
                compress: true,
                backup_enabled: false,
            },
            ai: AiConfig::default(),
            monitoring: MonitoringConfig {
                alert_enabled: false,
            },
            daemon: DaemonConfig { enabled: false },
        }
    }
}

impl CliConfig {
    pub fn load() -> CliResult<Self> {
        let path = default_config_path();
        if !path.exists() {
            return Ok(Self::default());
        }

        let content = fs::read_to_string(&path).map_err(|source| CliError::ConfigRead {
            path: path.clone(),
            source,
        })?;

        toml::from_str(&content).map_err(|source| CliError::ConfigParse { path, source })
    }

    pub fn save(&self) -> CliResult<PathBuf> {
        let path = default_config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|source| CliError::ConfigCreateDir {
                path: parent.to_path_buf(),
                source,
            })?;
        }

        let content = toml::to_string_pretty(self)?;
        fs::write(&path, content).map_err(|source| CliError::ConfigWrite {
            path: path.clone(),
            source,
        })?;

        Ok(path)
    }

    pub fn reset() -> CliResult<PathBuf> {
        Self::default().save()
    }
}

pub fn default_config_path() -> PathBuf {
    if let Some(mut base) = dirs::config_dir() {
        base.push("poly-stream");
        base.push("config.toml");
        base
    } else {
        PathBuf::from("config.toml")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config_values() {
        let cfg = CliConfig::default();
        assert_eq!(cfg.database.db_type, "postgresql");
        assert_eq!(cfg.database.port, 5432);
        assert_eq!(cfg.collector.buffer_size, 1_000);
        assert!(!cfg.ai.enabled);
    }

    #[test]
    fn test_config_toml_roundtrip() {
        let cfg = CliConfig::default();
        let content = toml::to_string_pretty(&cfg).expect("serialize config");
        let parsed: CliConfig = toml::from_str(&content).expect("parse config");

        assert_eq!(parsed.database.name, cfg.database.name);
        assert_eq!(parsed.collector.ws.url, cfg.collector.ws.url);
        assert_eq!(parsed.ai.default_provider, cfg.ai.default_provider);
    }

    #[test]
    fn test_default_config_path_filename() {
        let path = default_config_path();
        assert_eq!(
            path.file_name().and_then(|s| s.to_str()),
            Some("config.toml")
        );
    }
}
