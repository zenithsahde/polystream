use anyhow::{Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone)]
pub struct PolymarketApiSource {
    client: Client,
    base_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiMarket {
    #[serde(rename = "conditionId", alias = "condition_id")]
    pub condition_id: String,
    pub question: Option<String>,
    pub slug: Option<String>,
    pub active: Option<bool>,
    pub closed: Option<bool>,
    pub liquidity: Option<f64>,
    #[serde(rename = "volume24hr", alias = "volume_24hr")]
    pub volume_24hr: Option<f64>,
}

impl PolymarketApiSource {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            client: Client::new(),
            base_url: base_url.into(),
        }
    }

    pub async fn get_markets(&self, limit: usize) -> Result<Vec<ApiMarket>> {
        let url = format!(
            "{}/markets?limit={}",
            self.base_url.trim_end_matches('/'),
            limit
        );
        self.client
            .get(url)
            .send()
            .await
            .context("failed to request markets")?
            .error_for_status()
            .context("market request returned non-success status")?
            .json::<Vec<ApiMarket>>()
            .await
            .context("failed to decode market list response")
    }

    pub async fn get_market(&self, condition_id: &str) -> Result<ApiMarket> {
        let url = format!(
            "{}/markets/{}",
            self.base_url.trim_end_matches('/'),
            condition_id
        );

        self.client
            .get(url)
            .send()
            .await
            .context("failed to request market")?
            .error_for_status()
            .context("market request returned non-success status")?
            .json::<ApiMarket>()
            .await
            .context("failed to decode market response")
    }
}

impl Default for PolymarketApiSource {
    fn default() -> Self {
        Self::new("https://clob.polymarket.com")
    }
}
