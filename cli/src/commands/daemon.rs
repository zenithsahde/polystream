use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Command;

use clap::{Args, Subcommand};

use crate::error::{CliError, CliResult};

fn pid_file_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("poly-stream")
        .join("daemon.pid")
}

fn log_file_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("poly-stream")
        .join("daemon.log")
}

#[derive(Debug, Args)]
pub struct DaemonArgs {
    #[command(subcommand)]
    pub action: DaemonSubcommand,
}

#[derive(Debug, Subcommand)]
pub enum DaemonSubcommand {
    #[command(about = "Start the daemon process")]
    Start,
    #[command(about = "Stop the daemon process")]
    Stop,
    #[command(about = "Show daemon status")]
    Status,
    #[command(about = "Show daemon logs")]
    Logs(DaemonLogsArgs),
}

#[derive(Debug, Args)]
pub struct DaemonLogsArgs {
    #[arg(long, default_value = "50", help = "Number of lines to show")]
    pub tail: usize,
}

pub async fn run(args: DaemonArgs) -> CliResult {
    match args.action {
        DaemonSubcommand::Start => start_daemon().await,
        DaemonSubcommand::Stop => stop_daemon().await,
        DaemonSubcommand::Status => show_status().await,
        DaemonSubcommand::Logs(logs_args) => show_logs(logs_args).await,
    }
}

async fn start_daemon() -> CliResult {
    let pid_path = pid_file_path();

    // Check if already running
    if let Some(pid) = read_pid(&pid_path) {
        if is_process_alive(pid) {
            println!("Daemon is already running (PID: {pid})");
            return Ok(());
        }
        // Stale PID file
        let _ = fs::remove_file(&pid_path);
    }

    let log_path = log_file_path();

    // Ensure parent dir exists
    if let Some(parent) = pid_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let exe = std::env::current_exe().map_err(|e| {
        CliError::InvalidArgs(format!("cannot determine executable path: {e}"))
    })?;

    let log_file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)?;

    let stderr_file = log_file.try_clone()?;

    let child = Command::new(exe)
        .args(["listen", "--all"])
        .stdout(log_file)
        .stderr(stderr_file)
        .spawn()
        .map_err(|e| CliError::InvalidArgs(format!("failed to spawn daemon: {e}")))?;

    let pid = child.id();
    fs::write(&pid_path, pid.to_string())?;

    println!("Daemon started (PID: {pid})");
    println!("  PID file: {}", pid_path.display());
    println!("  Log file: {}", log_path.display());

    Ok(())
}

async fn stop_daemon() -> CliResult {
    let pid_path = pid_file_path();

    let pid = read_pid(&pid_path).ok_or_else(|| {
        CliError::InvalidArgs("no daemon PID file found; daemon may not be running".to_string())
    })?;

    if !is_process_alive(pid) {
        let _ = fs::remove_file(&pid_path);
        println!("Daemon (PID: {pid}) is not running. Cleaned up stale PID file.");
        return Ok(());
    }

    // Send SIGTERM
    #[cfg(unix)]
    {
        let status = Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status();
        match status {
            Ok(s) if s.success() => {
                println!("Sent SIGTERM to daemon (PID: {pid})");
            }
            _ => {
                println!("Failed to send SIGTERM to PID {pid}");
            }
        }
    }

    #[cfg(not(unix))]
    {
        println!("Stopping daemon on non-Unix systems is not supported yet.");
    }

    let _ = fs::remove_file(&pid_path);
    println!("Daemon stopped.");

    Ok(())
}

async fn show_status() -> CliResult {
    let pid_path = pid_file_path();

    match read_pid(&pid_path) {
        Some(pid) => {
            if is_process_alive(pid) {
                println!("Daemon: running (PID: {pid})");
                println!("  PID file: {}", pid_path.display());
                println!("  Log file: {}", log_file_path().display());
            } else {
                println!("Daemon: not running (stale PID: {pid})");
                let _ = fs::remove_file(&pid_path);
            }
        }
        None => {
            println!("Daemon: not running");
        }
    }

    Ok(())
}

async fn show_logs(args: DaemonLogsArgs) -> CliResult {
    let log_path = log_file_path();

    if !log_path.exists() {
        println!("No log file found at {}", log_path.display());
        return Ok(());
    }

    let file = fs::File::open(&log_path)?;
    let reader = BufReader::new(file);
    let all_lines: Vec<String> = reader.lines().collect::<Result<_, _>>()?;

    let start = all_lines.len().saturating_sub(args.tail);
    for line in &all_lines[start..] {
        println!("{line}");
    }

    if all_lines.is_empty() {
        println!("(log file is empty)");
    }

    Ok(())
}

fn read_pid(path: &Path) -> Option<u32> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
}

fn is_process_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        // kill -0 checks process existence without sending a signal
        Command::new("kill")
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
