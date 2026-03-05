use anyhow::Result;
use sqlx::{postgres::PgPoolOptions, PgPool};

use crate::StorageConfig;

#[derive(Debug, Clone)]
pub struct PostgresClient {
    pool: PgPool,
}

impl PostgresClient {
    pub async fn connect(config: &StorageConfig) -> Result<Self> {
        Self::connect_with_url(&config.postgres_url()).await
    }

    pub async fn connect_with_url(url: &str) -> Result<Self> {
        let pool = PgPoolOptions::new()
            .max_connections(10)
            .connect(url)
            .await?;

        Ok(Self { pool })
    }

    pub fn from_pool(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    pub async fn ping(&self) -> Result<()> {
        sqlx::query("SELECT 1").execute(&self.pool).await?;
        Ok(())
    }

    pub async fn execute_sql(&self, sql: &str) -> Result<()> {
        sqlx::raw_sql(sql).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn apply_embedded_schema(&self) -> Result<()> {
        self.execute_sql(include_str!("../../schema.sql")).await
    }
}
