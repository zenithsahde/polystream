use std::io::Write;
use std::path::PathBuf;

use clap::{Args, ValueEnum};
use futures::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::protocol::Message;

use crate::error::CliResult;

const POLYMARKET_WS_URL: &str = "wss://ws-subscriptions-clob.polymarket.com/ws/market";
const MAX_RECONNECT_ATTEMPTS: u32 = 10;
const INITIAL_BACKOFF_MS: u64 = 1000;

#[derive(Debug, Clone, ValueEnum)]
pub enum ListenFormat {
    Json,
    Table,
}

#[derive(Debug, Clone, ValueEnum)]
pub enum ListenSource {
    Websocket,
    Api,
}

#[derive(Debug, Args)]
#[command(group(
    clap::ArgGroup::new("scope")
        .required(true)
        .args(["market", "all"])
))]
pub struct ListenArgs {
    #[arg(long, help = "Market condition ID to subscribe")]
    pub market: Option<String>,
    #[arg(long, help = "Subscribe to all markets")]
    pub all: bool,
    #[arg(long, value_enum, default_value = "table", help = "Output format")]
    pub format: ListenFormat,
    #[arg(long, help = "Also write messages to CSV file (append mode)")]
    pub output: Option<PathBuf>,
    #[arg(long, value_enum, default_value = "websocket", help = "Data source")]
    pub source: ListenSource,
}

pub async fn run(args: ListenArgs) -> CliResult {
    match args.source {
        ListenSource::Websocket => run_websocket(args).await,
        ListenSource::Api => {
            println!("API source is not yet implemented. Use --source websocket.");
            Ok(())
        }
    }
}

async fn run_websocket(args: ListenArgs) -> CliResult {
    let mut attempt = 0u32;
    let mut backoff_ms = INITIAL_BACKOFF_MS;

    // Prepare file output if requested
    let mut file_writer = if let Some(ref path) = args.output {
        let file_exists = path.exists();
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;

        // Write CSV header if file is new
        if !file_exists {
            let mut f = file;
            writeln!(f, "timestamp,event_type,market,price,size,raw")?;
            Some(f)
        } else {
            Some(file)
        }
    } else {
        None
    };

    loop {
        attempt += 1;
        if attempt > 1 {
            println!(
                "Reconnecting (attempt {attempt}/{MAX_RECONNECT_ATTEMPTS}, backoff {backoff_ms}ms) ..."
            );
            tokio::time::sleep(std::time::Duration::from_millis(backoff_ms)).await;
        }

        println!("Connecting to {POLYMARKET_WS_URL} ...");
        let ws_result = connect_async(POLYMARKET_WS_URL).await;

        let (mut ws, _) = match ws_result {
            Ok(conn) => {
                attempt = 0;
                backoff_ms = INITIAL_BACKOFF_MS;
                conn
            }
            Err(e) => {
                eprintln!("Connection failed: {e}");
                if attempt >= MAX_RECONNECT_ATTEMPTS {
                    return Err(e.into());
                }
                backoff_ms = (backoff_ms * 2).min(30_000);
                continue;
            }
        };

        println!("Connected. Waiting for stream data (Ctrl+C to stop).");

        // Subscribe
        for channel in ["trades", "book"] {
            let mut payload = json!({
                "type": "subscribe",
                "channel": channel,
            });

            if let Some(market) = &args.market {
                payload["market"] = Value::String(market.clone());
            }
            if args.all {
                payload["all"] = Value::Bool(true);
            }

            ws.send(Message::Text(payload.to_string().into())).await?;
        }

        // Message loop
        let disconnected = loop {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {
                    println!("Stopping listener...");
                    let _ = ws.close(None).await;
                    return Ok(());
                }
                msg = ws.next() => {
                    match msg {
                        Some(Ok(Message::Text(text))) => {
                            print_message(&text, &args.format)?;
                            if let Some(ref mut f) = file_writer {
                                write_csv_line(f, &text)?;
                            }
                        }
                        Some(Ok(Message::Binary(bin))) => {
                            let text = String::from_utf8_lossy(&bin);
                            print_message(&text, &args.format)?;
                            if let Some(ref mut f) = file_writer {
                                write_csv_line(f, &text)?;
                            }
                        }
                        Some(Ok(Message::Ping(_))) | Some(Ok(Message::Pong(_))) => {}
                        Some(Ok(Message::Frame(_))) => {}
                        Some(Ok(Message::Close(_))) => {
                            println!("Server closed connection.");
                            break true;
                        }
                        Some(Err(err)) => {
                            eprintln!("WebSocket error: {err}");
                            break true;
                        }
                        None => break true,
                    }
                }
            }
        };

        if !disconnected || attempt >= MAX_RECONNECT_ATTEMPTS {
            break;
        }

        backoff_ms = (backoff_ms * 2).min(30_000);
    }

    Ok(())
}

fn print_message(raw: &str, format: &ListenFormat) -> CliResult {
    match format {
        ListenFormat::Json => {
            println!("{raw}");
        }
        ListenFormat::Table => {
            if let Ok(value) = serde_json::from_str::<Value>(raw) {
                let event_type = value
                    .get("event_type")
                    .or_else(|| value.get("type"))
                    .and_then(Value::as_str)
                    .unwrap_or("unknown");
                let market = value
                    .get("market")
                    .or_else(|| value.get("condition_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("-");
                let price = value
                    .get("price")
                    .and_then(Value::as_f64)
                    .map(|v| format!("{v:.4}"))
                    .unwrap_or_else(|| "-".to_string());
                let size = value
                    .get("size")
                    .and_then(Value::as_f64)
                    .map(|v| format!("{v:.4}"))
                    .unwrap_or_else(|| "-".to_string());
                let ts = value
                    .get("timestamp")
                    .or_else(|| value.get("ts"))
                    .and_then(Value::as_str)
                    .unwrap_or("-");

                println!(
                    "{:<12} {:<18} {:<10} {:<10} {}",
                    event_type, market, price, size, ts
                );
            } else {
                println!("{raw}");
            }
        }
    }
    Ok(())
}

fn write_csv_line(file: &mut std::fs::File, raw: &str) -> CliResult {
    if let Ok(value) = serde_json::from_str::<Value>(raw) {
        let ts = value
            .get("timestamp")
            .or_else(|| value.get("ts"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let event_type = value
            .get("event_type")
            .or_else(|| value.get("type"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let market = value
            .get("market")
            .or_else(|| value.get("condition_id"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let price = value
            .get("price")
            .and_then(Value::as_f64)
            .map(|v| format!("{v}"))
            .unwrap_or_default();
        let size = value
            .get("size")
            .and_then(Value::as_f64)
            .map(|v| format!("{v}"))
            .unwrap_or_default();

        let escaped_raw = raw.replace('"', "\"\"");
        writeln!(
            file,
            "{ts},{event_type},{market},{price},{size},\"{escaped_raw}\""
        )?;
    }
    Ok(())
}
