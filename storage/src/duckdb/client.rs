use anyhow::{anyhow, Result};
use std::path::{Path, PathBuf};

use crate::StorageConfig;

/// DuckDB client for local analytical queries.
///
/// When compiled with the `duckdb` feature, uses the native duckdb crate for
/// real SQL execution. Without the feature, methods return informative errors.
#[derive(Debug, Clone)]
pub struct DuckDbClient {
    path: PathBuf,
}

impl DuckDbClient {
    pub async fn connect(config: &StorageConfig) -> Result<Self> {
        let db_path = config.duckdb.path.trim();
        if db_path.is_empty() {
            return Err(anyhow!("duckdb path cannot be empty"));
        }

        let path = PathBuf::from(db_path);

        // Ensure parent directory exists
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }

        // Validate we can open the database
        #[cfg(feature = "duckdb")]
        {
            let conn = duckdb::Connection::open(&path)?;
            conn.execute_batch("SELECT 1")?;
            drop(conn);
        }

        Ok(Self { path })
    }

    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    pub async fn ping(&self) -> Result<()> {
        #[cfg(feature = "duckdb")]
        {
            let conn = self.open()?;
            conn.execute_batch("SELECT 1")?;
            return Ok(());
        }

        #[cfg(not(feature = "duckdb"))]
        {
            if self.path.as_os_str().is_empty() {
                return Err(anyhow!("duckdb path is not initialized"));
            }
            Ok(())
        }
    }

    pub async fn execute(&self, sql: &str) -> Result<u64> {
        if sql.trim().is_empty() {
            return Err(anyhow!("duckdb query cannot be empty"));
        }

        #[cfg(feature = "duckdb")]
        {
            let conn = self.open()?;
            let rows_affected = conn.execute(sql, [])?;
            return Ok(rows_affected as u64);
        }

        #[cfg(not(feature = "duckdb"))]
        {
            Err(anyhow!(
                "duckdb feature is not enabled; rebuild with --features duckdb"
            ))
        }
    }

    pub async fn query_rows(&self, sql: &str) -> Result<Vec<Vec<String>>> {
        if sql.trim().is_empty() {
            return Err(anyhow!("duckdb query cannot be empty"));
        }

        #[cfg(feature = "duckdb")]
        {
            let conn = self.open()?;
            let mut stmt = conn.prepare(sql)?;
            let column_count = stmt.column_count();
            let mut rows: Vec<Vec<String>> = Vec::new();

            let row_iter = stmt.query_map([], |row| {
                let mut values = Vec::with_capacity(column_count);
                for i in 0..column_count {
                    let val: String = row
                        .get::<_, duckdb::types::Value>(i)
                        .map(|v| format!("{v:?}"))
                        .unwrap_or_else(|_| "NULL".to_string());
                    values.push(val);
                }
                Ok(values)
            })?;

            for row in row_iter {
                rows.push(row?);
            }

            return Ok(rows);
        }

        #[cfg(not(feature = "duckdb"))]
        {
            Err(anyhow!(
                "duckdb feature is not enabled; rebuild with --features duckdb"
            ))
        }
    }

    /// Create the trades table matching the PostgreSQL schema.
    pub async fn create_trades_table(&self) -> Result<()> {
        let sql = r#"
            CREATE TABLE IF NOT EXISTS trades (
                timestamp        TIMESTAMP,
                condition_id     VARCHAR,
                token_id         VARCHAR,
                price            DOUBLE,
                size             DOUBLE,
                side             VARCHAR,
                taker_side       VARCHAR,
                tx_hash          VARCHAR,
                maker_address    VARCHAR,
                taker_address    VARCHAR,
                source           VARCHAR
            )
        "#;
        self.execute(sql).await?;
        Ok(())
    }

    /// Import a CSV file using DuckDB's native read_csv_auto.
    pub async fn import_csv(&self, csv_path: &Path) -> Result<u64> {
        if !csv_path.exists() {
            return Err(anyhow!("CSV file not found: {}", csv_path.display()));
        }

        let sql = format!(
            "INSERT INTO trades SELECT * FROM read_csv_auto('{}')",
            csv_path.display()
        );
        self.execute(&sql).await
    }

    #[cfg(feature = "duckdb")]
    fn open(&self) -> Result<duckdb::Connection> {
        let conn = duckdb::Connection::open(&self.path)?;
        Ok(conn)
    }
}
