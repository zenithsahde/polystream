use clap::Args;
use reqwest::Client;

use crate::{
    config::{default_config_path, CliConfig},
    error::CliResult,
};

const GAMMA_API_TEST_URL: &str = "https://gamma-api.polymarket.com/markets?limit=1";
const POLYMARKET_WS_URL: &str = "wss://ws-subscriptions-clob.polymarket.com/ws/market";

#[derive(Debug, Args)]
pub struct DoctorArgs {
    #[arg(long, help = "Auto-fix: run init if config is missing")]
    pub fix: bool,
}

pub async fn run(args: DoctorArgs) -> CliResult {
    println!("Doctor report:");
    println!();
    let mut warnings = 0u32;
    let mut failures = 0u32;

    // --- Config file ---
    let path = default_config_path();
    if !path.exists() {
        failures += 1;
        println!("  \u{274C} Config file: FAIL ({})", path.display());
        if args.fix {
            println!("     Attempting auto-fix: running init --skip ...");
            let init_args = super::init::InitArgs {
                skip: true,
                reset: false,
                preset: None,
            };
            super::init::run(init_args).await?;
            println!("     \u{2705} Config created.");
        } else {
            println!("     Run `polystream init` or use `--fix`");
            return print_summary(failures, warnings);
        }
    } else {
        println!("  \u{2705} Config file: OK ({})", path.display());
    }

    let config = CliConfig::load()?;

    // --- Database type ---
    let db_type = &config.database.db_type;
    if db_type == "postgresql" || db_type == "duckdb" {
        println!("  \u{2705} Database type: OK ({db_type})");
    } else {
        warnings += 1;
        println!("  \u{26A0}\u{FE0F}  Database type: WARN (unsupported: `{db_type}`)");
    }

    // --- Polygon RPC ---
    let rpc_url = &config.polygon.rpc_url;
    if rpc_url.trim().is_empty() {
        failures += 1;
        println!("  \u{274C} Polygon RPC: FAIL (empty rpc_url)");
    } else {
        let rpc_ok = test_polygon_rpc(rpc_url).await;
        if rpc_ok {
            println!("  \u{2705} Polygon RPC: OK ({rpc_url})");
        } else {
            warnings += 1;
            println!("  \u{26A0}\u{FE0F}  Polygon RPC: WARN (configured but unreachable: {rpc_url})");
        }
    }

    // --- Collection tags ---
    if config.collection.tags.is_empty() {
        warnings += 1;
        println!("  \u{26A0}\u{FE0F}  Collection tags: WARN (no tags configured)");
    } else {
        println!(
            "  \u{2705} Collection tags: OK ({} tags)",
            config.collection.tags.len()
        );
    }

    // --- Gamma API connectivity ---
    let gamma_ok = test_gamma_api().await;
    if gamma_ok {
        println!("  \u{2705} Gamma API: OK (reachable)");
    } else {
        warnings += 1;
        println!("  \u{26A0}\u{FE0F}  Gamma API: WARN (unreachable)");
    }

    // --- WebSocket connectivity ---
    let ws_ok = test_websocket().await;
    if ws_ok {
        println!("  \u{2705} WebSocket: OK (connectable)");
    } else {
        warnings += 1;
        println!("  \u{26A0}\u{FE0F}  WebSocket: WARN (cannot connect)");
    }

    // --- Disk space ---
    check_disk_space();

    print_summary(failures, warnings)
}

async fn test_gamma_api() -> bool {
    let client = Client::new();
    match client.get(GAMMA_API_TEST_URL).send().await {
        Ok(resp) => resp.status().is_success(),
        Err(_) => false,
    }
}

async fn test_polygon_rpc(rpc_url: &str) -> bool {
    let client = Client::new();
    let body = serde_json::json!({
        "jsonrpc": "2.0",
        "method": "eth_blockNumber",
        "params": [],
        "id": 1
    });

    match client.post(rpc_url).json(&body).send().await {
        Ok(resp) => resp.status().is_success(),
        Err(_) => false,
    }
}

async fn test_websocket() -> bool {
    match tokio::time::timeout(
        std::time::Duration::from_secs(5),
        tokio_tungstenite::connect_async(POLYMARKET_WS_URL),
    )
    .await
    {
        Ok(Ok((mut ws, _))) => {
            let _ = ws.close(None).await;
            true
        }
        _ => false,
    }
}

fn check_disk_space() {
    #[cfg(unix)]
    {
        use std::process::Command;
        if let Ok(output) = Command::new("df").args(["-h", "."]).output() {
            let text = String::from_utf8_lossy(&output.stdout);
            let lines: Vec<&str> = text.lines().collect();
            if lines.len() >= 2 {
                let parts: Vec<&str> = lines[1].split_whitespace().collect();
                if parts.len() >= 4 {
                    println!("  \u{2705} Disk space: {} available", parts[3]);
                    return;
                }
            }
        }
        println!("  \u{26A0}\u{FE0F}  Disk space: unable to check");
    }

    #[cfg(not(unix))]
    {
        println!("  \u{26A0}\u{FE0F}  Disk space: check not supported on this OS");
    }
}

fn print_summary(failures: u32, warnings: u32) -> CliResult {
    println!();
    if failures > 0 {
        println!(
            "Overall: FAIL ({failures} failure(s), {warnings} warning(s))"
        );
    } else if warnings > 0 {
        println!(
            "Overall: OK with {warnings} warning(s)"
        );
    } else {
        println!("Overall: OK (all checks passed)");
    }
    Ok(())
}
