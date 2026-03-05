use clap::{Args, ValueEnum};
use dialoguer::{theme::ColorfulTheme, Confirm, Input, Select};

use crate::{
    config::{
        CliConfig, CollectionConfig, DaemonConfig, DatabaseConfig, PolygonConfig, StorageConfig,
    },
    error::CliResult,
};

#[derive(Debug, Clone, ValueEnum)]
pub enum Preset {
    Standard,
}

#[derive(Debug, Args)]
pub struct InitArgs {
    #[arg(
        long,
        help = "Skip the wizard and write default configuration",
        conflicts_with_all = ["reset", "preset"]
    )]
    pub skip: bool,
    #[arg(
        long,
        help = "Reset configuration to defaults",
        conflicts_with_all = ["skip", "preset"]
    )]
    pub reset: bool,
    #[arg(long, value_enum, help = "Use a preset configuration", conflicts_with_all = ["skip", "reset"])]
    pub preset: Option<Preset>,
}

pub async fn run(args: InitArgs) -> CliResult {
    if args.reset {
        let path = CliConfig::reset()?;
        println!("Configuration reset at {}", path.display());
        return Ok(());
    }

    if args.skip {
        let path = CliConfig::default().save()?;
        println!("Default configuration generated at {}", path.display());
        return Ok(());
    }

    if let Some(preset) = args.preset {
        let config = match preset {
            Preset::Standard => CliConfig::default(),
        };
        let path = config.save()?;
        println!(
            "Preset `{}` configuration generated at {}",
            preset_name(&preset),
            path.display()
        );
        return Ok(());
    }

    let mut config = CliConfig::default();

    run_wizard(&mut config)?;
    let path = config.save()?;
    println!("\nConfiguration generated at {}", path.display());
    Ok(())
}

fn preset_name(preset: &Preset) -> &'static str {
    match preset {
        Preset::Standard => "standard",
    }
}

fn run_wizard(config: &mut CliConfig) -> CliResult {
    let theme = ColorfulTheme::default();

    println!("\n  PolyStream Init Wizard");
    println!("  ----------------------\n");

    // Step 1/7: Database
    println!("  1/7 Database configuration\n");
    config.database = database_step(&theme, &config.database)?;

    // Step 2/7: Polygon RPC
    println!("\n  2/7 Polygon RPC configuration\n");
    config.polygon = polygon_step(&theme, &config.polygon)?;

    // Step 3/7: Collection
    println!("\n  3/7 Collection configuration\n");
    config.collection = collection_step(&theme, &config.collection)?;

    // Step 4/7: Storage
    println!("\n  4/7 Storage configuration\n");
    config.storage = storage_step(&theme, &config.storage)?;

    // Step 5/7: AI
    println!("\n  5/7 AI configuration\n");
    config.ai.enabled = Confirm::with_theme(&theme)
        .with_prompt("Enable AI module?")
        .default(config.ai.enabled)
        .interact()?;

    // Step 6/7: Monitoring
    println!("\n  6/7 Monitoring configuration\n");
    config.monitoring.alert_enabled = Confirm::with_theme(&theme)
        .with_prompt("Enable monitoring alerts?")
        .default(config.monitoring.alert_enabled)
        .interact()?;

    // Step 7/7: Daemon
    println!("\n  7/7 Daemon configuration\n");
    config.daemon = daemon_step(&theme, &config.daemon)?;

    Ok(())
}

fn database_step(theme: &ColorfulTheme, defaults: &DatabaseConfig) -> CliResult<DatabaseConfig> {
    let db_options = &["PostgreSQL", "DuckDB"];
    let default_idx = match defaults.db_type.as_str() {
        "duckdb" => 1,
        _ => 0,
    };

    let selection = Select::with_theme(theme)
        .with_prompt("Database type")
        .items(db_options)
        .default(default_idx)
        .interact()?;

    let db_type = match selection {
        1 => "duckdb".to_string(),
        _ => "postgresql".to_string(),
    };

    let host: String = Input::with_theme(theme)
        .with_prompt("Database host")
        .default(defaults.host.clone())
        .interact_text()?;

    let port: u16 = Input::with_theme(theme)
        .with_prompt("Database port")
        .default(defaults.port)
        .interact_text()?;

    let name: String = Input::with_theme(theme)
        .with_prompt("Database name")
        .default(defaults.name.clone())
        .interact_text()?;

    Ok(DatabaseConfig {
        db_type,
        host,
        port,
        name,
    })
}

fn polygon_step(theme: &ColorfulTheme, defaults: &PolygonConfig) -> CliResult<PolygonConfig> {
    let rpc_options = &[
        "https://polygon.drpc.org (free, public)",
        "https://polygon-rpc.com (free, public)",
        "Custom RPC URL",
    ];

    let default_idx = match defaults.rpc_url.as_str() {
        "https://polygon-rpc.com" => 1,
        url if url != "https://polygon.drpc.org" && !url.is_empty() => 2,
        _ => 0,
    };

    let selection = Select::with_theme(theme)
        .with_prompt("Polygon RPC endpoint")
        .items(rpc_options)
        .default(default_idx)
        .interact()?;

    let rpc_url = match selection {
        0 => "https://polygon.drpc.org".to_string(),
        1 => "https://polygon-rpc.com".to_string(),
        _ => {
            let url: String = Input::with_theme(theme)
                .with_prompt("Enter custom RPC URL")
                .default(defaults.rpc_url.clone())
                .interact_text()?;
            url
        }
    };

    Ok(PolygonConfig { rpc_url })
}

fn collection_step(
    theme: &ColorfulTheme,
    defaults: &CollectionConfig,
) -> CliResult<CollectionConfig> {
    let auto_discover = Confirm::with_theme(theme)
        .with_prompt("Enable automatic market discovery?")
        .default(defaults.auto_discover)
        .interact()?;

    let tags_input: String = Input::with_theme(theme)
        .with_prompt("Discovery tags (comma separated)")
        .default(defaults.tags.join(", "))
        .interact_text()?;

    let wallet_input: String = Input::with_theme(theme)
        .with_prompt("Wallet watch list (comma separated, optional)")
        .default(defaults.wallet_watch.join(", "))
        .allow_empty(true)
        .interact_text()?;

    Ok(CollectionConfig {
        auto_discover,
        tags: parse_csv(&tags_input),
        wallet_watch: parse_csv(&wallet_input),
    })
}

fn storage_step(theme: &ColorfulTheme, defaults: &StorageConfig) -> CliResult<StorageConfig> {
    let compress = Confirm::with_theme(theme)
        .with_prompt("Enable storage compression?")
        .default(defaults.compress)
        .interact()?;

    let backup_enabled = Confirm::with_theme(theme)
        .with_prompt("Enable backup?")
        .default(defaults.backup_enabled)
        .interact()?;

    Ok(StorageConfig {
        compress,
        backup_enabled,
    })
}

fn daemon_step(theme: &ColorfulTheme, defaults: &DaemonConfig) -> CliResult<DaemonConfig> {
    let enabled = Confirm::with_theme(theme)
        .with_prompt("Enable daemon mode?")
        .default(defaults.enabled)
        .interact()?;

    Ok(DaemonConfig { enabled })
}

fn parse_csv(input: &str) -> Vec<String> {
    input
        .split(',')
        .map(|item| item.trim())
        .filter(|item| !item.is_empty())
        .map(|item| item.to_string())
        .collect()
}
