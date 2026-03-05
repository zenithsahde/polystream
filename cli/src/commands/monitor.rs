use std::path::{Path, PathBuf};

use clap::Args;

use crate::{
    config::{default_config_path, CliConfig},
    error::CliResult,
};

#[derive(Debug, Args)]
pub struct MonitorArgs {
    #[arg(long, help = "Continuous watch mode (refresh every 5s)")]
    pub watch: bool,
}

pub async fn run(args: MonitorArgs) -> CliResult {
    if args.watch {
        loop {
            // Clear screen
            print!("\x1B[2J\x1B[H");
            print_dashboard().await?;
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        }
    } else {
        print_dashboard().await?;
    }

    Ok(())
}

async fn print_dashboard() -> CliResult {
    println!("=== PolyStream Monitor ===");
    println!();

    // --- Daemon status ---
    let pid_path = dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("poly-stream")
        .join("daemon.pid");

    let daemon_status = if pid_path.exists() {
        match std::fs::read_to_string(&pid_path) {
            Ok(pid_str) => {
                if let Ok(pid) = pid_str.trim().parse::<u32>() {
                    if is_process_alive(pid) {
                        format!("running (PID: {pid})")
                    } else {
                        "not running (stale PID)".to_string()
                    }
                } else {
                    "not running (invalid PID)".to_string()
                }
            }
            Err(_) => "not running".to_string(),
        }
    } else {
        "not running".to_string()
    };
    println!("Daemon:        {daemon_status}");

    // --- Config status ---
    let config_path = default_config_path();
    if config_path.exists() {
        println!("Config:        OK ({})", config_path.display());
        if let Ok(config) = CliConfig::load() {
            println!("Database:      {} @ {}:{}", config.database.db_type, config.database.host, config.database.port);

            let sub_count = config.subscriptions.markets.len() + config.subscriptions.wallets.len();
            println!("Subscriptions: {sub_count} active");
        }
    } else {
        println!("Config:        not found");
    }

    // --- Disk usage ---
    let data_dir = PathBuf::from("./data");
    if data_dir.exists() {
        let size = dir_size(&data_dir);
        println!("Data dir:      {} ({})", data_dir.display(), format_bytes(size));
    } else {
        println!("Data dir:      ./data (not created)");
    }

    // --- Log file ---
    let log_path = dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("poly-stream")
        .join("daemon.log");
    if log_path.exists() {
        let meta = std::fs::metadata(&log_path)?;
        println!("Log file:      {} ({})", log_path.display(), format_bytes(meta.len()));
    }

    println!();
    println!("Tip: Use --watch for continuous monitoring");
    Ok(())
}

fn is_process_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        false
    }
}

fn dir_size(path: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let meta = entry.metadata();
            if let Ok(m) = meta {
                if m.is_file() {
                    total += m.len();
                } else if m.is_dir() {
                    total += dir_size(&entry.path());
                }
            }
        }
    }
    total
}

fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}
