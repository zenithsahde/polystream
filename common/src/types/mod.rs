//! PolyStream Common Types

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Market condition ID (Polymarket)
pub type ConditionId = String;

/// Token ID (CLOB token)
pub type TokenId = String;
/// Asset/Token identifier used by Polymarket CLOB orderbook
pub type AssetId = String;

/// Wallet address
pub type WalletAddress = String;

/// Transaction hash
pub type TxHash = String;
pub type TimestampMillis = i64;

/// Canonical representation of a fully enriched OrderFilled trade coming
/// from the Polymarket CLOB. This mirrors the exported CSV schema the CLI
/// generates.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderFilledTrade {
    pub event_name: String,
    pub project: String,
    pub protocol: String,
    pub exchange_type: String,
    pub condition_id: ConditionId,
    pub market_address: String,
    pub order_hash: String,
    pub maker: WalletAddress,
    pub taker: WalletAddress,
    pub asset_id: AssetId,
    pub collateral_amount_raw: String,
    pub token_amount_raw: String,
    pub price_str: String,
    pub price: f64,
    pub maker_amount_raw: String,
    pub taker_amount_raw: String,
    pub maker_direction: String,
    pub taker_direction: String,
    pub fee_raw: String,
    pub collateral_token_address: String,
    pub collateral_token_name: String,
    pub collateral_token_symbol: String,
    pub collateral_token_decimals: u8,
    pub collateral_amount: f64,
    pub fee_amount: f64,
    pub usd_exchange_rate: f64,
    pub usd_collateral_amount: f64,
    pub usd_fee_amount: f64,
    pub transaction_index: u64,
    pub transaction_hash: TxHash,
    pub log_index: u64,
    pub block_timestamp: String,
    pub block_number: u64,
    pub block_hash: String,
    pub unique_id: String,
    pub created_at: String,
    pub url: String,
    pub outcome: String,
}

/// Trade side
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Buy,
    Sell,
}

/// Event type for normalized stream messages
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EventType {
    Trade,
    OrderbookSnapshot,
    Heartbeat,
    Unknown,
}

impl Side {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Buy => "buy",
            Self::Sell => "sell",
        }
    }
}

/// Market Trade
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketTrade {
    pub id: String,
    pub condition_id: ConditionId,
    pub token_id: TokenId,
    pub price: f64,
    pub size: f64,
    pub side: Side,
    pub taker_side: Option<Side>,
    pub timestamp: DateTime<Utc>,
    pub block_number: Option<u64>,
    pub tx_hash: Option<TxHash>,
    pub maker_address: Option<WalletAddress>,
    pub taker_address: Option<WalletAddress>,
    pub source: TradeSource,
}

/// Trade data source
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TradeSource {
    Websocket,
    Blockchain,
    Subgraph,
    Api,
}

impl MarketTrade {
    pub fn new(
        condition_id: ConditionId,
        token_id: TokenId,
        price: f64,
        size: f64,
        side: Side,
    ) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            condition_id,
            token_id,
            price,
            size,
            side,
            taker_side: None,
            timestamp: Utc::now(),
            block_number: None,
            tx_hash: None,
            maker_address: None,
            taker_address: None,
            source: TradeSource::Websocket,
        }
    }
}

/// Orderbook Level
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderLevel {
    pub price: f64,
    pub size: f64,
}

/// Orderbook Snapshot
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderbookSnapshot {
    pub condition_id: ConditionId,
    pub token_id: TokenId,
    pub timestamp: DateTime<Utc>,
    pub bids: Vec<OrderLevel>,
    pub asks: Vec<OrderLevel>,
}

/// Market metadata
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Market {
    pub condition_id: ConditionId,
    pub question: String,
    pub slug: String,
    pub category: Option<String>,
    pub outcome_yes_token_id: Option<TokenId>,
    pub outcome_no_token_id: Option<TokenId>,
    pub closed_time: Option<DateTime<Utc>>,
    pub end_date: Option<DateTime<Utc>>,
    pub active: bool,
    pub closed: bool,
    pub volume_24hr: Option<f64>,
    pub liquidity: Option<f64>,
}

/// Subscription
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Subscription {
    pub id: Uuid,
    pub subscription_type: SubscriptionType,
    pub condition_id: Option<ConditionId>,
    pub token_id: Option<TokenId>,
    pub wallet_address: Option<WalletAddress>,
    pub event_type: Option<String>,
    pub status: SubscriptionStatus,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SubscriptionType {
    Market,
    Wallet,
    Combined,
    Tag,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SubscriptionStatus {
    Active,
    Paused,
    Completed,
    Failed,
}

/// Basic service health status
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum HealthStatus {
    Healthy,
    Degraded,
    Unhealthy,
}

impl Subscription {
    pub fn new_market(condition_id: ConditionId) -> Self {
        Self {
            id: Uuid::new_v4(),
            subscription_type: SubscriptionType::Market,
            condition_id: Some(condition_id),
            token_id: None,
            wallet_address: None,
            event_type: None,
            status: SubscriptionStatus::Active,
            created_at: Utc::now(),
        }
    }

    pub fn new_wallet(wallet_address: WalletAddress) -> Self {
        Self {
            id: Uuid::new_v4(),
            subscription_type: SubscriptionType::Wallet,
            condition_id: None,
            token_id: None,
            wallet_address: Some(wallet_address),
            event_type: None,
            status: SubscriptionStatus::Active,
            created_at: Utc::now(),
        }
    }

    pub fn new_tag(tag: String) -> Self {
        Self {
            id: Uuid::new_v4(),
            subscription_type: SubscriptionType::Tag,
            condition_id: None,
            token_id: None,
            wallet_address: None,
            event_type: Some(tag),
            status: SubscriptionStatus::Active,
            created_at: Utc::now(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_side_as_str() {
        assert_eq!(Side::Buy.as_str(), "buy");
        assert_eq!(Side::Sell.as_str(), "sell");
    }

    #[test]
    fn test_market_trade_new() {
        let trade = MarketTrade::new(
            "cond_123".to_string(),
            "token_456".to_string(),
            0.65,
            100.0,
            Side::Buy,
        );

        assert_eq!(trade.condition_id, "cond_123");
        assert_eq!(trade.token_id, "token_456");
        assert_eq!(trade.price, 0.65);
        assert_eq!(trade.size, 100.0);
        assert_eq!(trade.side, Side::Buy);
        assert_eq!(trade.source, TradeSource::Websocket);
        assert!(trade.id.len() > 10);
    }
}
