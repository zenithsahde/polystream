use clap::Args;

use crate::{
    config::CliConfig,
    error::{CliError, CliResult},
};

#[derive(Debug, Args)]
#[command(group(
    clap::ArgGroup::new("action")
        .required(true)
        .args(["add", "remove", "list"])
))]
pub struct SubscribeArgs {
    #[arg(long, help = "Add a market/wallet subscription")]
    pub add: Option<String>,
    #[arg(long, help = "Remove a market/wallet subscription")]
    pub remove: Option<String>,
    #[arg(long, help = "List current subscriptions")]
    pub list: bool,
    #[arg(long, help = "Treat target as wallet address")]
    pub wallet: Option<String>,
}

pub async fn run(args: SubscribeArgs) -> CliResult {
    let mut config = CliConfig::load()?;

    if args.list {
        println!(
            "Market subscriptions ({}):",
            config.subscriptions.markets.len()
        );
        for market in &config.subscriptions.markets {
            println!("- {market}");
        }
        println!(
            "Wallet subscriptions ({}):",
            config.subscriptions.wallets.len()
        );
        for wallet in &config.subscriptions.wallets {
            println!("- {wallet}");
        }
        return Ok(());
    }

    if let Some(target) = args.add {
        if args.wallet.is_some() {
            add_unique(&mut config.subscriptions.wallets, target.clone());
            println!("Added wallet subscription: {target}");
        } else {
            add_unique(&mut config.subscriptions.markets, target.clone());
            println!("Added market subscription: {target}");
        }
        let path = config.save()?;
        println!("Saved subscriptions to {}", path.display());
        return Ok(());
    }

    if let Some(target) = args.remove {
        let removed = if args.wallet.is_some() {
            remove_item(&mut config.subscriptions.wallets, &target)
        } else {
            remove_item(&mut config.subscriptions.markets, &target)
        };

        if removed {
            let path = config.save()?;
            println!("Removed subscription: {target}");
            println!("Saved subscriptions to {}", path.display());
        } else {
            println!("Subscription not found: {target}");
        }
        return Ok(());
    }

    Err(CliError::InvalidArgs(
        "use one of --add/--remove/--list".to_string(),
    ))
}

fn add_unique(items: &mut Vec<String>, value: String) {
    if !items.iter().any(|item| item == &value) {
        items.push(value);
    }
}

fn remove_item(items: &mut Vec<String>, value: &str) -> bool {
    if let Some(idx) = items.iter().position(|item| item == value) {
        items.remove(idx);
        true
    } else {
        false
    }
}
