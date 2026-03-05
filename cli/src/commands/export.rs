use std::path::PathBuf;

use clap::{Args, ValueEnum};

use crate::{
    commands::download::{self, DownloadArgs, DownloadFormat},
    error::CliResult,
};

#[derive(Debug, Clone, ValueEnum)]
pub enum ExportFormat {
    Csv,
    Parquet,
}

#[derive(Debug, Args)]
pub struct ExportArgs {
    #[arg(long, value_enum, default_value = "csv", help = "Export format")]
    pub format: ExportFormat,
    #[arg(long, help = "Output file path")]
    pub output: PathBuf,
    #[arg(long, help = "Market to export (condition ID, slug, or URL)")]
    pub market: String,
}

pub async fn run(args: ExportArgs) -> CliResult {
    let mapped = match args.format {
        ExportFormat::Csv => DownloadFormat::Csv,
        ExportFormat::Parquet => DownloadFormat::Parquet,
    };

    let today = chrono::Utc::now().date_naive().to_string();
    download::run(DownloadArgs {
        market: Some(args.market),
        wallet: None,
        trades: false,
        subgraph: false,
        start: Some("1970-01-01".to_string()),
        end: Some(today),
        output: args.output,
        format: mapped,
        decode: false,
        token: None,
        skip_rpc: false,
        all: false,
    })
    .await
}
