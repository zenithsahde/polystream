use clap::Args;
use poly_stream_ai::{execute_command, AiMemory, AiMessage, AiRole, AiService};
use rustyline::{error::ReadlineError, DefaultEditor};

use crate::{error::CliResult, output};

#[derive(Debug, Args)]
pub struct AiArgs {
    #[arg(long, help = "One-shot prompt query")]
    pub prompt: Option<String>,

    #[arg(long, help = "AI provider (anthropic/openai/deepseek/ollama)")]
    pub provider: Option<String>,

    #[arg(long, help = "Model override")]
    pub model: Option<String>,

    #[arg(long, help = "Auto-execute generated polystream commands")]
    pub execute: bool,
}

pub async fn run(args: AiArgs) -> CliResult {
    let service = AiService::new(args.provider.as_deref(), args.model.as_deref())?;
    let mut memory = AiMemory::load();

    // One-shot mode
    if let Some(prompt) = args.prompt {
        let notes_ctx = memory.notes_context();
        let history = memory.recent_context();
        let response = service
            .chat_with_history(&history, &prompt, notes_ctx.as_deref())
            .await?;

        let cleaned = process_memory_directives(&response.content, &mut memory);
        output::print_line(&cleaned);

        memory.add_turn(&prompt, &response.content);
        memory.save();

        if args.execute {
            try_execute_command(&cleaned).await;
        }
        return Ok(());
    }

    // Interactive mode
    let hist_count = memory.history.len() / 2;
    let notes_count = memory.notes.len();
    println!(
        "PolyStream AI (provider: {}, model: {})",
        service.provider_kind().as_str(),
        service.model()
    );
    if hist_count > 0 || notes_count > 0 {
        println!(
            "Memory loaded: {} conversation turns, {} saved notes",
            hist_count, notes_count
        );
    }
    println!("Commands: /exit, /clear, /memory, /forget <key>");

    let mut rl = DefaultEditor::new().map_err(|err| {
        crate::error::CliError::InvalidArgs(format!("failed to start AI shell: {err}"))
    })?;

    // Session history = loaded history + new turns
    let mut session_history: Vec<AiMessage> = memory.recent_context();

    loop {
        match rl.readline("ai> ") {
            Ok(input) => {
                let text = input.trim();
                if text.is_empty() {
                    continue;
                }
                if text == "/exit" || text == "/quit" {
                    break;
                }
                if text == "/clear" {
                    session_history.clear();
                    memory.clear_history();
                    memory.save();
                    println!("(conversation history cleared, notes kept)");
                    continue;
                }
                if text == "/memory" {
                    let notes = memory.list_notes();
                    if notes.is_empty() {
                        println!("(no saved notes)");
                    } else {
                        println!("Saved notes ({}):", notes.len());
                        for note in notes {
                            println!("  {} = {}", note.key, note.value);
                        }
                    }
                    println!(
                        "Conversation history: {} turns",
                        memory.history.len() / 2
                    );
                    continue;
                }
                if let Some(key) = text.strip_prefix("/forget ") {
                    let key = key.trim();
                    if memory.remove_note(key) {
                        memory.save();
                        println!("(forgot: {key})");
                    } else {
                        println!("(note not found: {key})");
                    }
                    continue;
                }

                let _ = rl.add_history_entry(text);

                let notes_ctx = memory.notes_context();
                let response = service
                    .chat_with_history(&session_history, text, notes_ctx.as_deref())
                    .await?;

                let cleaned = process_memory_directives(&response.content, &mut memory);
                output::print_line(&cleaned);

                // Update session history
                session_history.push(AiMessage {
                    role: AiRole::User,
                    content: text.to_string(),
                });
                session_history.push(AiMessage {
                    role: AiRole::Assistant,
                    content: response.content.clone(),
                });

                // Keep session history bounded
                if session_history.len() > 40 {
                    session_history.drain(..session_history.len() - 40);
                }

                // Persist to memory
                memory.add_turn(text, &response.content);
                memory.save();

                // Auto-detect and offer to execute polystream commands
                if let Some(cmd) = extract_polystream_command(&cleaned) {
                    if args.execute {
                        run_and_print(&cmd).await;
                    } else {
                        match rl.readline("\nExecute? [y/N] ") {
                            Ok(answer) if answer.trim().eq_ignore_ascii_case("y") => {
                                run_and_print(&cmd).await;
                            }
                            _ => {}
                        }
                    }
                }
            }
            Err(ReadlineError::Interrupted) | Err(ReadlineError::Eof) => break,
            Err(err) => {
                println!("AI shell error: {err}");
                break;
            }
        }
    }

    Ok(())
}

/// Parse and process [MEMORY_SAVE] / [MEMORY_DELETE] directives from AI response.
/// Returns the cleaned response with directives removed.
fn process_memory_directives(content: &str, memory: &mut AiMemory) -> String {
    let mut cleaned_lines = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("[MEMORY_SAVE]") {
            let rest = rest.trim();
            if let Some((key, value)) = rest.split_once('=') {
                let key = key.trim();
                let value = value.trim();
                if !key.is_empty() && !value.is_empty() {
                    memory.set_note(key, value);
                    println!("[memory] saved: {} = {}", key, value);
                }
            }
        } else if let Some(rest) = trimmed.strip_prefix("[MEMORY_DELETE]") {
            let key = rest.trim();
            if memory.remove_note(key) {
                println!("[memory] deleted: {}", key);
            }
        } else {
            cleaned_lines.push(line);
        }
    }

    cleaned_lines.join("\n")
}

async fn try_execute_command(content: &str) {
    if let Some(cmd) = extract_polystream_command(content) {
        run_and_print(&cmd).await;
    }
}

async fn run_and_print(cmd: &str) {
    println!("[executing] {cmd}");
    match execute_command(cmd).await {
        Ok(exec) => {
            if !exec.stdout.trim().is_empty() {
                println!("{}", exec.stdout.trim_end());
            }
            if !exec.stderr.trim().is_empty() {
                eprintln!("{}", exec.stderr.trim_end());
            }
            if exec.status_code != 0 {
                println!("[exit code] {}", exec.status_code);
            }
        }
        Err(e) => eprintln!("[error] {e}"),
    }
}

/// Extract a polystream command from AI response text.
fn extract_polystream_command(content: &str) -> Option<String> {
    if let Some(cmd) = extract_from_code_block(content) {
        if cmd.starts_with("polystream ") {
            return Some(cmd);
        }
    }
    for line in content.lines() {
        let trimmed = line.trim().trim_start_matches("$ ");
        if trimmed.starts_with("polystream ") {
            return Some(trimmed.to_string());
        }
    }
    None
}

fn extract_from_code_block(content: &str) -> Option<String> {
    let start = content.find("```")?;
    let rest = &content[start + 3..];
    let end = rest.find("```")?;
    let block = rest[..end].trim();

    let lines: Vec<&str> = block.lines().collect();
    if lines.is_empty() {
        return None;
    }

    let code_lines = if ["bash", "sh", "shell", "zsh", "cmd"].contains(&lines[0].trim()) {
        &lines[1..]
    } else {
        &lines[..]
    };

    let mut result = String::new();
    for line in code_lines {
        let trimmed = line.trim();
        if let Some(prefix) = trimmed.strip_suffix('\\') {
            result.push_str(prefix.trim_end());
            result.push(' ');
        } else {
            result.push_str(trimmed);
        }
    }

    let cmd = result.trim().to_string();
    if cmd.is_empty() { None } else { Some(cmd) }
}
