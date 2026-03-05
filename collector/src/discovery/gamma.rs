use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use poly_stream_common::types::Market;
use reqwest::Client;
use serde::Deserialize;

#[derive(Debug, Clone)]
pub struct GammaDiscovery {
    client: Client,
    config: GammaDiscoveryConfig,
}

#[derive(Debug, Clone)]
pub struct GammaDiscoveryConfig {
    pub base_url: String,
}

#[derive(Debug, Deserialize)]
struct GammaMarket {
    #[serde(rename = "conditionId", alias = "condition_id")]
    condition_id: String,
    question: String,
    slug: String,
    category: Option<String>,
    #[serde(rename = "outcomeYesTokenId", alias = "outcome_yes_token_id")]
    outcome_yes_token_id: Option<String>,
    #[serde(rename = "outcomeNoTokenId", alias = "outcome_no_token_id")]
    outcome_no_token_id: Option<String>,
    #[serde(rename = "closeTime", alias = "closed_time")]
    close_time: Option<String>,
    #[serde(rename = "endDate", alias = "end_date")]
    end_date: Option<String>,
    active: Option<bool>,
    closed: Option<bool>,
    #[serde(rename = "volume24hr", alias = "volume_24hr")]
    volume_24hr: Option<f64>,
    liquidity: Option<f64>,
}

impl GammaDiscovery {
    pub fn new(config: GammaDiscoveryConfig) -> Self {
        Self {
            client: Client::new(),
            config,
        }
    }

    pub async fn fetch_active_markets(&self, limit: usize) -> Result<Vec<Market>> {
        let url = format!(
            "{}/markets?active=true&closed=false&limit={}",
            self.config.base_url.trim_end_matches('/'),
            limit
        );

        let payload = self
            .client
            .get(url)
            .send()
            .await
            .context("failed to request gamma markets")?
            .error_for_status()
            .context("gamma market request returned non-success status")?
            .json::<Vec<GammaMarket>>()
            .await
            .context("failed to decode gamma markets")?;

        Ok(payload.into_iter().map(Into::into).collect())
    }
}

impl Default for GammaDiscoveryConfig {
    fn default() -> Self {
        Self {
            base_url: "https://gamma-api.polymarket.com".to_string(),
        }
    }
}

impl Default for GammaDiscovery {
    fn default() -> Self {
        Self::new(GammaDiscoveryConfig::default())
    }
}

impl From<GammaMarket> for Market {
    fn from(value: GammaMarket) -> Self {
        Self {
            condition_id: value.condition_id,
            question: value.question,
            slug: value.slug,
            category: value.category,
            outcome_yes_token_id: value.outcome_yes_token_id,
            outcome_no_token_id: value.outcome_no_token_id,
            closed_time: parse_datetime(value.close_time),
            end_date: parse_datetime(value.end_date),
            active: value.active.unwrap_or(true),
            closed: value.closed.unwrap_or(false),
            volume_24hr: value.volume_24hr,
            liquidity: value.liquidity,
        }
    }
}

fn parse_datetime(raw: Option<String>) -> Option<DateTime<Utc>> {
    raw.and_then(|value| DateTime::parse_from_rfc3339(&value).ok())
        .map(|dt| dt.with_timezone(&Utc))
}
