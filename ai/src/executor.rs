use tokio::process::Command;

use poly_stream_common::error::{PolyStreamError, Result};

#[derive(Debug, Clone)]
pub struct CommandExecution {
    pub command: String,
    pub status_code: i32,
    pub stdout: String,
    pub stderr: String,
}

pub async fn execute_command(command: &str) -> Result<CommandExecution> {
    let normalized = normalize_command(command)?;

    let output = Command::new("sh")
        .args(["-c", &normalized])
        .output()
        .await
        .map_err(|e| PolyStreamError::AI(format!("failed to run command `{normalized}`: {e}")))?;

    Ok(CommandExecution {
        command: normalized,
        status_code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
    })
}

fn normalize_command(input: &str) -> Result<String> {
    let text = input.trim();
    if text.is_empty() {
        return Err(PolyStreamError::Validation("empty command".to_string()));
    }

    // Only allow polystream commands
    if !text.starts_with("polystream ") && text != "polystream" {
        return Err(PolyStreamError::Validation(
            "only `polystream` commands are allowed".to_string(),
        ));
    }

    Ok(text.to_string())
}
