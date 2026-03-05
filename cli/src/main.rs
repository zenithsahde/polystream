mod commands;
mod config;
mod error;
mod output;

use clap::{CommandFactory, Parser, Subcommand};
use commands::{
    ai, config_cmd, daemon, doctor, download, export, import, init, listen, monitor, shell,
    skills_cmd, status, subscribe,
};
use error::CliResult;

#[derive(Debug, Parser)]
#[command(
    name = "polystream",
    version,
    about = "PolyStream command line interface",
    long_about = None
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
enum Commands {
    #[command(visible_alias = "l", about = "Listen to real-time streams")]
    Listen(listen::ListenArgs),
    #[command(visible_alias = "dl", about = "Download historical data")]
    Download(download::DownloadArgs),
    #[command(visible_alias = "sub", about = "Manage subscriptions")]
    Subscribe(subscribe::SubscribeArgs),
    #[command(visible_alias = "exp", about = "Export collected data")]
    Export(export::ExportArgs),
    #[command(visible_alias = "imp", about = "Import local data")]
    Import(import::ImportArgs),
    #[command(visible_alias = "st", about = "Show runtime status")]
    Status(status::StatusArgs),
    #[command(visible_alias = "cfg", about = "Manage CLI configuration")]
    Config(config_cmd::ConfigArgs),
    #[command(about = "Initialize PolyStream configuration")]
    Init(init::InitArgs),
    #[command(visible_alias = "sh", about = "Open interactive shell")]
    Shell(shell::ShellArgs),
    #[command(visible_alias = "doc", about = "Run health checks")]
    Doctor(doctor::DoctorArgs),
    #[command(about = "Daemon process management")]
    Daemon(daemon::DaemonArgs),
    #[command(visible_alias = "mon", about = "System monitoring dashboard")]
    Monitor(monitor::MonitorArgs),
    #[command(about = "AI assistant mode")]
    Ai(ai::AiArgs),
    #[command(about = "Manage skills")]
    Skills(skills_cmd::SkillsArgs),
    #[command(about = "Print version information")]
    Version,
}

#[tokio::main]
async fn main() {
    if let Err(err) = run().await {
        output::print_error(&err);
        std::process::exit(1);
    }
}

async fn run() -> CliResult {
    let cli = Cli::parse();

    match cli.command {
        Some(Commands::Listen(args)) => listen::run(args).await,
        Some(Commands::Download(args)) => download::run(args).await,
        Some(Commands::Subscribe(args)) => subscribe::run(args).await,
        Some(Commands::Export(args)) => export::run(args).await,
        Some(Commands::Import(args)) => import::run(args).await,
        Some(Commands::Status(args)) => status::run(args).await,
        Some(Commands::Config(args)) => config_cmd::run(args).await,
        Some(Commands::Init(args)) => init::run(args).await,
        Some(Commands::Shell(args)) => shell::run(args).await,
        Some(Commands::Doctor(args)) => doctor::run(args).await,
        Some(Commands::Daemon(args)) => daemon::run(args).await,
        Some(Commands::Monitor(args)) => monitor::run(args).await,
        Some(Commands::Ai(args)) => ai::run(args).await,
        Some(Commands::Skills(args)) => skills_cmd::run(args).await,
        Some(Commands::Version) => {
            output::print_line(env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        None => {
            Cli::command().print_help()?;
            println!();
            Ok(())
        }
    }
}
