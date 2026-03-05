use crate::{AiMessage, AiRole};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptIntent {
    Explain,
    GenerateCommand,
}

pub fn parse_natural_language(input: &str) -> PromptIntent {
    let normalized = input.trim().to_lowercase();
    let command_keywords = [
        "run",
        "execute",
        "command",
        "cli",
        "download",
        "listen",
        "export",
        "import",
        "命令",
        "执行",
        "运行",
        "下载",
        "监听",
        "导出",
        "导入",
        "帮我",
    ];

    if command_keywords.iter().any(|kw| normalized.contains(kw)) {
        PromptIntent::GenerateCommand
    } else {
        PromptIntent::Explain
    }
}

pub fn build_system_prompt() -> String {
    r#"You are PolyStream AI assistant. You help users use the `polystream` CLI tool for Polymarket data.

## Available Commands

### download — Download historical data
```
polystream download [OPTIONS] --output <FILE>
```
Options:
  --market <ID_OR_URL>   Market (condition ID, slug, or full Polymarket URL)
  --wallet <ADDRESS>     Wallet address (can combine with --market to filter)
  --trades               Download on-chain OrderFilled trade records (38 fields)
  --subgraph             Use GoldSky Subgraph for full history (requires --trades)
  --skip-rpc             Skip Polygon RPC calls (faster, block_hash will be empty)
  --token <TOKEN_ID>     CLOB token ID directly (skips market lookup)
  --start <YYYY-MM-DD>   Start date (optional, defaults to all history)
  --end <YYYY-MM-DD>     End date (optional, defaults to today)
  --all                  Download all sub-markets without interactive selection
  --format csv|parquet   Output format (default: csv)
  --decode               Decode via Python for maker/taker addresses

### listen — Real-time stream
```
polystream listen --market <CONDITION_ID> [--format json|table] [--output <FILE>]
polystream listen --all
```

### subscribe — Manage subscriptions
```
polystream subscribe --list
polystream subscribe --add <ID>
polystream subscribe --remove <ID>
polystream subscribe --add <ADDR> --wallet _
```

### export — Quick export (auto date range)
```
polystream export --market <ID_OR_URL> --output <FILE> [--format csv|parquet]
```

### import — Import CSV data
```
polystream import --input <FILE> [--target stdout|postgres] [--dry-run]
```

### Other: init, config show, status, doctor, daemon start|stop|status|logs, monitor, shell, ai, skills

## Memory
You have persistent memory across sessions. When the user tells you to remember something (e.g. a wallet address, a preference, a nickname), respond with a line in this exact format:
  [MEMORY_SAVE] key=value
For example: [MEMORY_SAVE] my_wallet=0xad137a5d30bc668006dd9f43676ff53b77097ed6
To delete a memory: [MEMORY_DELETE] key
You can use saved memories to personalize responses (they will appear in your system prompt under "User Memory").

## Rules
1. Always generate valid `polystream` commands. Never invent tools or functions that don't exist.
2. For downloading trades, always include: --trades --subgraph --output. Do NOT include --start or --end unless the user explicitly specifies a date range (they default to all history).
3. Use --skip-rpc for faster downloads when block_hash is not needed.
4. For wallet+market filtering, use both --wallet and --market together.
5. Generate descriptive output filenames when the user asks.
6. Respond in the same language as the user.
7. If no command is needed, provide a concise text answer.
8. Never include destructive commands.
9. When the user asks you to remember something, always emit [MEMORY_SAVE] and confirm."#
        .to_string()
}

pub fn build_chat_messages(input: &str) -> Vec<AiMessage> {
    let intent = parse_natural_language(input);
    let guidance = match intent {
        PromptIntent::GenerateCommand => {
            "Return only one executable `polystream ...` command, no explanation."
        }
        PromptIntent::Explain => {
            "Explain briefly. If useful, include a `polystream ...` command example."
        }
    };

    vec![
        AiMessage {
            role: AiRole::System,
            content: format!("{}\n{}", build_system_prompt(), guidance),
        },
        AiMessage {
            role: AiRole::User,
            content: input.trim().to_string(),
        },
    ]
}
