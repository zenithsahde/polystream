//! PolyStream collector module

pub mod collector;
pub mod discovery;
pub mod scheduler;
pub mod sources;

use serde::{Deserialize, Serialize};

pub use self::collector::Collector;

pub const MODULE_NAME: &str = "poly-stream-collector";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CollectorConfig {
    pub enabled: bool,
    pub buffer_size: usize,
    pub flush_interval_ms: u64,
    pub ws: WebSocketConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WebSocketConfig {
    pub url: String,
    pub reconnect_delay_ms: u64,
    pub max_reconnect_attempts: usize,
}

impl Default for WebSocketConfig {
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
            ws: WebSocketConfig::default(),
        }
    }
}
