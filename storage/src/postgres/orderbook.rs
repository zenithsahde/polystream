use anyhow::Result;
use poly_stream_common::types::OrderbookSnapshot;
use sqlx::PgPool;

use super::PostgresClient;

#[derive(Debug, Clone)]
pub struct PostgresOrderbookStore {
    pool: PgPool,
}

impl PostgresOrderbookStore {
    pub fn new(client: &PostgresClient) -> Self {
        Self {
            pool: client.pool().clone(),
        }
    }

    pub async fn insert_snapshot(&self, snapshot: &OrderbookSnapshot) -> Result<()> {
        let bids = serde_json::to_value(&snapshot.bids)?;
        let asks = serde_json::to_value(&snapshot.asks)?;

        sqlx::query(
            r#"
            INSERT INTO orderbook_snapshots (
                condition_id,
                token_id,
                timestamp,
                bids,
                asks,
                hash
            )
            VALUES ($1, $2, $3, $4, $5, $6)
            "#,
        )
        .bind(&snapshot.condition_id)
        .bind(&snapshot.token_id)
        .bind(snapshot.timestamp.to_rfc3339())
        .bind(bids)
        .bind(asks)
        .bind(None::<String>)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    pub async fn insert_many(&self, snapshots: &[OrderbookSnapshot]) -> Result<usize> {
        let mut inserted = 0usize;
        for snapshot in snapshots {
            self.insert_snapshot(snapshot).await?;
            inserted += 1;
        }
        Ok(inserted)
    }
}
