use clap::Args;
use poly_stream_skills::SkillRuntime;
use rustyline::{error::ReadlineError, DefaultEditor};

use crate::{
    commands::{status, subscribe},
    error::{CliError, CliResult},
};

#[derive(Debug, Args)]
pub struct ShellArgs {}

pub async fn run(_args: ShellArgs) -> CliResult {
    println!("PolyStream Shell");
    println!("Type /help for commands, /exit to quit.");

    let mut rl = DefaultEditor::new()
        .map_err(|err| CliError::InvalidArgs(format!("failed to start shell: {err}")))?;

    loop {
        let line = rl.readline("poly-stream> ");
        match line {
            Ok(input) => {
                let cmd = input.trim();
                if cmd.is_empty() {
                    continue;
                }
                let _ = rl.add_history_entry(cmd);
                if !handle_command(cmd).await? {
                    break;
                }
            }
            Err(ReadlineError::Interrupted) | Err(ReadlineError::Eof) => break,
            Err(err) => {
                println!("shell error: {err}");
                break;
            }
        }
    }

    Ok(())
}

async fn handle_command(cmd: &str) -> CliResult<bool> {
    if cmd == "/exit" || cmd == "/quit" {
        return Ok(false);
    }

    if cmd == "/help" || cmd == "/" {
        println!("Available commands:");
        println!("/help              Show this help");
        println!("/status            Show runtime status");
        println!("/subs              List subscriptions");
        println!("/sub add <id>      Add market subscription");
        println!("/sub rm <id>       Remove market subscription");
        println!("/quit              Exit shell");
        return Ok(true);
    }

    if cmd == "/status" {
        status::run(status::StatusArgs { verbose: false }).await?;
        return Ok(true);
    }

    if cmd == "/subs" {
        subscribe::run(subscribe::SubscribeArgs {
            add: None,
            remove: None,
            list: true,
            wallet: None,
        })
        .await?;
        return Ok(true);
    }

    if let Some(id) = cmd.strip_prefix("/sub add ") {
        subscribe::run(subscribe::SubscribeArgs {
            add: Some(id.trim().to_string()),
            remove: None,
            list: false,
            wallet: None,
        })
        .await?;
        return Ok(true);
    }

    if let Some(id) = cmd.strip_prefix("/sub rm ") {
        subscribe::run(subscribe::SubscribeArgs {
            add: None,
            remove: Some(id.trim().to_string()),
            list: false,
            wallet: None,
        })
        .await?;
        return Ok(true);
    }

    if cmd.starts_with('/') {
        let runtime = SkillRuntime::initialize()?;
        if let Some(result) = runtime.run_trigger_command(cmd)? {
            println!("{}", result.execution.summary);
            println!(
                "{}",
                serde_json::to_string_pretty(&result.execution.output)?
            );
            return Ok(true);
        }
    }

    println!("Unknown command: {cmd}");
    println!("Use /help to see available commands.");
    Ok(true)
}
