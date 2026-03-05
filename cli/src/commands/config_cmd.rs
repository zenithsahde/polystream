use clap::{Args, Subcommand};

use crate::{
    config::{default_config_path, CliConfig},
    error::CliResult,
};

#[derive(Debug, Args)]
pub struct ConfigArgs {
    #[command(subcommand)]
    pub command: Option<ConfigSubcommand>,
}

#[derive(Debug, Subcommand)]
pub enum ConfigSubcommand {
    #[command(about = "Show current configuration")]
    Show,
}

pub async fn run(args: ConfigArgs) -> CliResult {
    let config = CliConfig::load()?;
    match args.command {
        Some(ConfigSubcommand::Show) | None => {
            let content = toml::to_string_pretty(&config)?;
            let path = default_config_path();
            println!("Config path: {}", path.display());
            println!("{content}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[derive(Debug, Parser)]
    struct TestCli {
        #[command(subcommand)]
        command: ConfigSubcommand,
    }

    #[test]
    fn test_parse_show_subcommand() {
        let cli = TestCli::try_parse_from(["poly-stream", "show"]).expect("parse show");
        assert!(matches!(cli.command, ConfigSubcommand::Show));
    }

    #[tokio::test]
    async fn test_run_with_default_subcommand() {
        let args = ConfigArgs { command: None };
        let result = run(args).await;
        assert!(result.is_ok());
    }
}
