use std::collections::BTreeMap;

use clap::{Args, Subcommand};
use poly_stream_skills::SkillRuntime;

use crate::{
    error::{CliError, CliResult},
    output,
};

#[derive(Debug, Args)]
pub struct SkillsArgs {
    #[command(subcommand)]
    pub command: Option<SkillsSubcommand>,
}

#[derive(Debug, Subcommand)]
pub enum SkillsSubcommand {
    #[command(about = "List available skills")]
    List,
    #[command(about = "Install a skill by builtin name or from YAML/JSON file path")]
    Install {
        #[arg(help = "Builtin skill name or definition file path")]
        name: String,
    },
    #[command(about = "Uninstall an installed skill")]
    Uninstall {
        #[arg(help = "Skill name")]
        name: String,
    },
    #[command(about = "Run a skill action")]
    Run {
        #[arg(help = "Skill name")]
        name: String,
        #[arg(help = "Action name")]
        action: String,
        #[arg(help = "Action parameters in key=value format")]
        params: Vec<String>,
    },
    #[command(about = "Show skill details")]
    Info {
        #[arg(help = "Skill name")]
        name: String,
    },
}

pub async fn run(args: SkillsArgs) -> CliResult {
    let mut runtime = SkillRuntime::initialize()?;

    match args.command {
        Some(SkillsSubcommand::List) | None => {
            println!("Skill directory: {}", runtime.skill_dir().display());
            for skill in runtime.list() {
                println!(
                    "- {}@{} [{}] {}",
                    skill.name, skill.version, skill.source, skill.description
                );
            }
        }
        Some(SkillsSubcommand::Install { name }) => {
            let message = runtime.install(&name)?;
            output::print_line(&message);
        }
        Some(SkillsSubcommand::Uninstall { name }) => {
            let message = runtime.uninstall(&name)?;
            output::print_line(&message);
        }
        Some(SkillsSubcommand::Run {
            name,
            action,
            params,
        }) => {
            let params = parse_params(params)?;
            let result = runtime.run(&name, &action, params)?;
            println!("{}", result.summary);
            println!("{}", serde_json::to_string_pretty(&result.output)?);
        }
        Some(SkillsSubcommand::Info { name }) => {
            let skill = runtime
                .info(&name)
                .ok_or_else(|| CliError::InvalidArgs(format!("skill `{name}` not found")))?;

            println!("name: {}", skill.definition.name);
            println!("description: {}", skill.definition.description);
            println!("version: {}", skill.definition.version);
            if let Some(author) = &skill.definition.author {
                println!("author: {author}");
            }
            if !skill.definition.triggers.is_empty() {
                println!("triggers: {}", skill.definition.triggers.join(", "));
            }

            println!("actions:");
            for (action_name, action) in &skill.definition.actions {
                let params = if action.params.is_empty() {
                    "-".to_string()
                } else {
                    action.params.join(", ")
                };
                let description = action.description.as_deref().unwrap_or("-");
                println!("  - {} ({}) -> {}", action_name, params, description);
            }
        }
    }

    Ok(())
}

fn parse_params(params: Vec<String>) -> CliResult<BTreeMap<String, String>> {
    let mut parsed = BTreeMap::new();

    for item in params {
        let (key, value) = item.split_once('=').ok_or_else(|| {
            CliError::InvalidArgs(format!("invalid param `{item}`, expected key=value"))
        })?;
        parsed.insert(key.to_string(), value.to_string());
    }

    Ok(parsed)
}
