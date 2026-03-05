//! PolyStream storage module

pub mod duckdb;
pub mod parquet;
pub mod postgres;

use anyhow::Result;
use serde::{Deserialize, Serialize};

pub use duckdb::DuckDbClient;
pub use parquet::ParquetExporter;
pub use postgres::{PostgresClient, PostgresOrderbookStore, PostgresTradesStore};

pub const MODULE_NAME: &str = "poly-stream-storage";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum StorageType {
    #[default]
    #[serde(rename = "postgresql")]
    Postgresql,
    #[serde(rename = "duckdb")]
    Duckdb,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct StorageConfig {
    #[serde(rename = "type")]
    pub storage_type: StorageType,
    pub host: String,
    pub port: u16,
    pub database: String,
    pub username: String,
    pub password: String,
    pub duckdb: DuckDbConfig,
    pub parquet: ParquetConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DuckDbConfig {
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ParquetConfig {
    pub output_dir: String,
}

impl Default for DuckDbConfig {
    fn default() -> Self {
        Self {
            path: "./data/poly_stream.duckdb".to_string(),
        }
    }
}

impl Default for ParquetConfig {
    fn default() -> Self {
        Self {
            output_dir: "./data/exports".to_string(),
        }
    }
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            storage_type: StorageType::Postgresql,
            host: "localhost".to_string(),
            port: 5432,
            database: "poly_stream".to_string(),
            username: "postgres".to_string(),
            password: String::new(),
            duckdb: DuckDbConfig::default(),
            parquet: ParquetConfig::default(),
        }
    }
}

impl StorageConfig {
    pub fn postgres_url(&self) -> String {
        format!(
            "postgres://{}:{}@{}:{}/{}",
            self.username, self.password, self.host, self.port, self.database
        )
    }
}

#[derive(Debug, Clone)]
pub enum StorageEngine {
    Postgres(PostgresClient),
    Duckdb(DuckDbClient),
}

impl StorageEngine {
    pub async fn connect(config: &StorageConfig) -> Result<Self> {
        match config.storage_type {
            StorageType::Postgresql => {
                let client = PostgresClient::connect(config).await?;
                Ok(Self::Postgres(client))
            }
            StorageType::Duckdb => {
                let client = DuckDbClient::connect(config).await?;
                Ok(Self::Duckdb(client))
            }
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::Postgres(_) => "postgresql",
            Self::Duckdb(_) => "duckdb",
        }
    }
}
