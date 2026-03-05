use std::time::Duration;

use clap::Args;
use tokio::{net::TcpStream, time::timeout};
use tokio_tungstenite::connect_async;

use crate::{
    config::{default_config_path, CliConfig},
    error::CliResult,
};

const POLYMARKET_WS_URL: &str = "wss://ws-subscriptions-clob.polymarket.com/ws/market";

#[derive(Debug, Args)]
pub struct StatusArgs {
    #[arg(long, help = "Show more details")]
    pub verbose: bool,
}

pub async fn run(args: StatusArgs) -> CliResult {
    let config = CliConfig::load()?;
    let ws_status = check_ws().await;
    let db_status = check_database(&config).await;

    println!("PolyStream Status");
    println!("---------------");
    println!("Config path: {}", default_config_path().display());
    println!(
        "Subscriptions: {}",
        config.subscriptions.markets.len() + config.subscriptions.wallets.len()
    );
    println!(
        "Data collection: {}",
        if config.daemon.enabled {
            "enabled"
        } else {
            "disabled"
        }
    );
    println!("WebSocket: {ws_status}");
    println!("Database: {db_status}");

    if args.verbose {
        println!();
        println!("Verbose details:");
        println!("- DB type: {}", config.database.db_type);
        println!(
            "- DB host: {}:{}",
            config.database.host, config.database.port
        );
        println!("- DB name: {}", config.database.name);
        println!("- Auto discover: {}", config.collection.auto_discover);
        println!("- Collection tags: {}", config.collection.tags.join(", "));
        println!(
            "- Market subscriptions: {}",
            if config.subscriptions.markets.is_empty() {
                "-".to_string()
            } else {
                config.subscriptions.markets.join(", ")
            }
        );
        println!(
            "- Wallet subscriptions: {}",
            if config.subscriptions.wallets.is_empty() {
                "-".to_string()
            } else {
                config.subscriptions.wallets.join(", ")
            }
        );
    }

    Ok(())
}

async fn check_ws() -> String {
    let attempt = timeout(Duration::from_secs(4), connect_async(POLYMARKET_WS_URL)).await;
    match attempt {
        Ok(Ok((mut stream, _))) => {
            let _ = stream.close(None).await;
            "connected".to_string()
        }
        Ok(Err(err)) => format!("unreachable ({err})"),
        Err(_) => "timeout".to_string(),
    }
}

async fn check_database(config: &CliConfig) -> String {
    match config.database.db_type.as_str() {
        "postgresql" => {
            let addr = format!("{}:{}", config.database.host, config.database.port);
            match timeout(Duration::from_secs(2), TcpStream::connect(&addr)).await {
                Ok(Ok(_)) => "reachable".to_string(),
                Ok(Err(err)) => format!("unreachable ({err})"),
                Err(_) => "timeout".to_string(),
            }
        }
        "duckdb" => "configured (local file db)".to_string(),
        other => format!("unsupported ({other})"),
    }
}
