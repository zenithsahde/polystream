use anyhow::Result;
use poly_stream_common::types::{MarketTrade, TradeSource};
use sqlx::PgPool;

use super::PostgresClient;

#[derive(Debug, Clone)]
pub struct PostgresTradesStore {
    pool: PgPool,
}

impl PostgresTradesStore {
    pub fn new(client: &PostgresClient) -> Self {
        Self {
            pool: client.pool().clone(),
        }
    }

    pub async fn insert_trade(&self, trade: &MarketTrade) -> Result<()> {
        sqlx::query(
            r#"
            INSERT INTO trades (
                timestamp,
                condition_id,
                token_id,
                price,
                size,
                side,
                taker_side,
                tx_hash,
                maker_address,
                taker_address,
                source
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
            "#,
        )
        .bind(trade.timestamp.to_rfc3339())
        .bind(&trade.condition_id)
        .bind(&trade.token_id)
        .bind(trade.price)
        .bind(trade.size)
        .bind(trade.side.as_str())
        .bind(trade.taker_side.map(|side| side.as_str().to_string()))
        .bind(&trade.tx_hash)
        .bind(&trade.maker_address)
        .bind(&trade.taker_address)
        .bind(source_as_str(trade.source))
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    pub async fn insert_many(&self, trades: &[MarketTrade]) -> Result<usize> {
        let mut inserted = 0usize;
        for trade in trades {
            self.insert_trade(trade).await?;
            inserted += 1;
        }
        Ok(inserted)
    }
}

fn source_as_str(source: TradeSource) -> &'static str {
    match source {
        TradeSource::Websocket => "websocket",
        TradeSource::Blockchain => "blockchain",
        TradeSource::Subgraph => "subgraph",
        TradeSource::Api => "api",
    }
}
