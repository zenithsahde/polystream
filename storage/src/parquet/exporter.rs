use anyhow::Result;
use poly_stream_common::types::{MarketTrade, OrderbookSnapshot};
use std::{
    fs::{self, File},
    io::Write,
    path::PathBuf,
};

use crate::ParquetConfig;

#[derive(Debug, Clone)]
pub struct ParquetExporter {
    output_dir: PathBuf,
}

impl ParquetExporter {
    pub fn new(config: &ParquetConfig) -> Self {
        Self {
            output_dir: PathBuf::from(&config.output_dir),
        }
    }

    pub fn output_dir(&self) -> &PathBuf {
        &self.output_dir
    }

    pub fn export_trades_csv(&self, filename: &str, trades: &[MarketTrade]) -> Result<PathBuf> {
        fs::create_dir_all(&self.output_dir)?;
        let file_path = self.output_dir.join(filename);
        let mut file = File::create(&file_path)?;

        writeln!(
            file,
            "timestamp,condition_id,token_id,price,size,side,taker_side,tx_hash,maker_address,taker_address,source"
        )?;

        for trade in trades {
            let taker_side = trade
                .taker_side
                .map(|s| s.as_str().to_string())
                .unwrap_or_default();
            writeln!(
                file,
                "{},{},{},{},{},{},{},{},{},{},{}",
                trade.timestamp.to_rfc3339(),
                trade.condition_id,
                trade.token_id,
                trade.price,
                trade.size,
                trade.side.as_str(),
                taker_side,
                trade.tx_hash.clone().unwrap_or_default(),
                trade.maker_address.clone().unwrap_or_default(),
                trade.taker_address.clone().unwrap_or_default(),
                format!("{:?}", trade.source).to_lowercase(),
            )?;
        }

        Ok(file_path)
    }

    pub fn export_orderbook_csv(
        &self,
        filename: &str,
        snapshots: &[OrderbookSnapshot],
    ) -> Result<PathBuf> {
        fs::create_dir_all(&self.output_dir)?;
        let file_path = self.output_dir.join(filename);
        let mut file = File::create(&file_path)?;

        writeln!(file, "timestamp,condition_id,token_id,bids_json,asks_json")?;

        for snapshot in snapshots {
            let bids = serde_json::to_string(&snapshot.bids)?;
            let asks = serde_json::to_string(&snapshot.asks)?;
            writeln!(
                file,
                "{},{},{},\"{}\",\"{}\"",
                snapshot.timestamp.to_rfc3339(),
                snapshot.condition_id,
                snapshot.token_id,
                bids.replace('"', "\"\""),
                asks.replace('"', "\"\""),
            )?;
        }

        Ok(file_path)
    }
}
