use std::io::{BufRead, BufReader};
use std::path::PathBuf;

use clap::{Args, ValueEnum};

use crate::error::{CliError, CliResult};

const EXPECTED_FIELD_COUNT: usize = 38;

const EXPECTED_HEADERS: &[&str] = &[
    "event_name",
    "project",
    "protocol",
    "exchange_type",
    "condition_id",
    "market_address",
    "order_hash",
    "maker",
    "taker",
    "asset_id",
    "collateral_amount_raw",
    "token_amount_raw",
    "price_str",
    "price",
    "maker_amount_raw",
    "taker_amount_raw",
    "maker_direction",
    "taker_direction",
    "fee_raw",
    "collateral_token_address",
    "collateral_token_name",
    "collateral_token_symbol",
    "collateral_token_decimals",
    "collateral_amount",
    "fee_amount",
    "usd_exchange_rate",
    "usd_collateral_amount",
    "usd_fee_amount",
    "transaction_index",
    "transaction_hash",
    "log_index",
    "block_timestamp",
    "block_number",
    "block_hash",
    "unique_id",
    "created_at",
    "url",
    "outcome",
];

const PROGRESS_INTERVAL: usize = 1000;

#[derive(Debug, Clone, ValueEnum)]
pub enum ImportTarget {
    Stdout,
    Postgres,
}

#[derive(Debug, Args)]
pub struct ImportArgs {
    #[arg(long, help = "Input CSV file path")]
    pub input: PathBuf,
    #[arg(long, value_enum, default_value = "stdout", help = "Import target")]
    pub target: ImportTarget,
    #[arg(long, help = "Validate only, do not import")]
    pub dry_run: bool,
}

pub async fn run(args: ImportArgs) -> CliResult {
    if !args.input.exists() {
        return Err(CliError::InvalidArgs(format!(
            "file not found: {}",
            args.input.display()
        )));
    }

    let ext = args
        .input
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    if ext != "csv" {
        return Err(CliError::InvalidArgs(format!(
            "unsupported format `{ext}`, only CSV is supported"
        )));
    }

    println!("Importing: {}", args.input.display());

    let file = std::fs::File::open(&args.input)?;
    let reader = BufReader::new(file);
    let mut lines = reader.lines();

    // --- Validate header ---
    let header_line = lines
        .next()
        .ok_or_else(|| CliError::InvalidArgs("file is empty".to_string()))??;

    let headers: Vec<&str> = header_line.split(',').collect();
    if headers.len() != EXPECTED_FIELD_COUNT {
        return Err(CliError::InvalidArgs(format!(
            "header has {} fields, expected {}",
            headers.len(),
            EXPECTED_FIELD_COUNT
        )));
    }

    let mut header_errors = Vec::new();
    for (i, (got, expected)) in headers.iter().zip(EXPECTED_HEADERS.iter()).enumerate() {
        let got_trimmed = got.trim().trim_matches('"');
        if got_trimmed != *expected {
            header_errors.push(format!("  column {i}: expected `{expected}`, got `{got_trimmed}`"));
        }
    }
    if !header_errors.is_empty() {
        println!("Header validation FAILED:");
        for e in &header_errors {
            println!("{e}");
        }
        return Err(CliError::InvalidArgs(format!(
            "{} header field(s) do not match expected schema",
            header_errors.len()
        )));
    }
    println!("Header: OK ({EXPECTED_FIELD_COUNT} fields)");

    // --- Parse data rows ---
    let mut valid_rows: usize = 0;
    let mut invalid_rows: usize = 0;
    let mut total_rows: usize = 0;
    let mut first_errors: Vec<String> = Vec::new();

    for line_result in lines {
        let line = line_result?;
        if line.trim().is_empty() {
            continue;
        }
        total_rows += 1;

        let field_count = count_csv_fields(&line);
        if field_count == EXPECTED_FIELD_COUNT {
            valid_rows += 1;
        } else {
            invalid_rows += 1;
            if first_errors.len() < 5 {
                first_errors.push(format!(
                    "  row {total_rows}: {field_count} fields (expected {EXPECTED_FIELD_COUNT})"
                ));
            }
        }

        if total_rows.is_multiple_of(PROGRESS_INTERVAL) {
            println!("  ... processed {total_rows} rows");
        }
    }

    println!();
    println!("Validation summary:");
    println!("  Total data rows: {total_rows}");
    println!("  Valid:           {valid_rows}");
    println!("  Invalid:         {invalid_rows}");

    if !first_errors.is_empty() {
        println!("  First errors:");
        for e in &first_errors {
            println!("{e}");
        }
    }

    if args.dry_run {
        println!();
        println!("Dry run complete. No data was imported.");
        return Ok(());
    }

    match args.target {
        ImportTarget::Stdout => {
            println!();
            println!("Target: stdout (validation only). Use --target postgres to import.");
        }
        ImportTarget::Postgres => {
            if invalid_rows > 0 {
                return Err(CliError::InvalidArgs(format!(
                    "cannot import: {invalid_rows} invalid row(s) found. Fix data and retry."
                )));
            }
            import_to_postgres(&args.input, valid_rows).await?;
        }
    }

    Ok(())
}

async fn import_to_postgres(input: &PathBuf, expected_rows: usize) -> CliResult {
    use poly_stream_storage::{StorageConfig, PostgresClient};

    let config = crate::config::CliConfig::load()?;
    let storage_config = StorageConfig {
        host: config.database.host.clone(),
        port: config.database.port,
        database: config.database.name.clone(),
        username: "postgres".to_string(),
        password: String::new(),
        ..StorageConfig::default()
    };

    println!();
    println!("Connecting to PostgreSQL at {}:{} ...", storage_config.host, storage_config.port);

    let client = PostgresClient::connect(&storage_config)
        .await
        .map_err(|e| CliError::InvalidArgs(format!("database connection failed: {e}")))?;

    client.ping().await.map_err(|e| {
        CliError::InvalidArgs(format!("database ping failed: {e}"))
    })?;

    println!("Connected. Importing {expected_rows} rows ...");

    let file = std::fs::File::open(input)?;
    let reader = BufReader::new(file);
    let mut lines = reader.lines();

    // Skip header
    let _ = lines.next();

    let mut inserted: usize = 0;
    let mut batch = Vec::new();
    let batch_size = 100;

    for line_result in lines {
        let line = line_result?;
        if line.trim().is_empty() {
            continue;
        }

        batch.push(line);

        if batch.len() >= batch_size {
            let sql = build_insert_sql(&batch);
            client
                .execute_sql(&sql)
                .await
                .map_err(|e| CliError::InvalidArgs(format!("insert failed at row {}: {e}", inserted + 1)))?;
            inserted += batch.len();
            batch.clear();

            if inserted.is_multiple_of(PROGRESS_INTERVAL) {
                println!("  ... inserted {inserted} rows");
            }
        }
    }

    // Flush remaining
    if !batch.is_empty() {
        let sql = build_insert_sql(&batch);
        client
            .execute_sql(&sql)
            .await
            .map_err(|e| CliError::InvalidArgs(format!("insert failed at row {}: {e}", inserted + 1)))?;
        inserted += batch.len();
    }

    println!("Import complete: {inserted} rows inserted.");
    Ok(())
}

fn build_insert_sql(rows: &[String]) -> String {
    let mut sql = String::from(
        "INSERT INTO trades_v2 (timestamp, condition_id, token_id, price, size, side, tx_hash, maker_address, taker_address) VALUES ",
    );

    for (i, row) in rows.iter().enumerate() {
        let fields = parse_csv_fields(row);
        if fields.len() < EXPECTED_FIELD_COUNT {
            continue;
        }

        let block_timestamp = sql_escape(&fields[31]); // block_timestamp
        let condition_id = sql_escape(&fields[4]);
        let asset_id = sql_escape(&fields[9]); // asset_id as token_id
        let price = &fields[13]; // price (numeric)
        let collateral_amount = &fields[23]; // collateral_amount as size
        let maker_direction = sql_escape(&fields[16]);
        let tx_hash = sql_escape(&fields[29]); // transaction_hash
        let maker = sql_escape(&fields[7]);
        let taker = sql_escape(&fields[8]);

        if i > 0 {
            sql.push_str(", ");
        }
        sql.push_str(&format!(
            "({block_timestamp}, {condition_id}, {asset_id}, {price}, {collateral_amount}, {maker_direction}, {tx_hash}, {maker}, {taker})"
        ));
    }

    sql
}

fn sql_escape(value: &str) -> String {
    let v = value.trim().trim_matches('"');
    if v.is_empty() {
        "NULL".to_string()
    } else {
        format!("'{}'", v.replace('\'', "''"))
    }
}

/// Count fields in a CSV line, respecting quoted fields.
fn count_csv_fields(line: &str) -> usize {
    parse_csv_fields(line).len()
}

/// Simple CSV field parser that handles quoted fields.
fn parse_csv_fields(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();

    while let Some(ch) = chars.next() {
        match ch {
            '"' if !in_quotes => {
                in_quotes = true;
            }
            '"' if in_quotes => {
                if chars.peek() == Some(&'"') {
                    current.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            }
            ',' if !in_quotes => {
                fields.push(std::mem::take(&mut current));
            }
            _ => {
                current.push(ch);
            }
        }
    }
    fields.push(current);
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_csv_fields_simple() {
        let fields = parse_csv_fields("a,b,c");
        assert_eq!(fields, vec!["a", "b", "c"]);
    }

    #[test]
    fn test_parse_csv_fields_quoted() {
        let fields = parse_csv_fields(r#""hello, world",b,"c""d""#);
        assert_eq!(fields, vec!["hello, world", "b", r#"c"d"#]);
    }

    #[test]
    fn test_count_csv_fields() {
        assert_eq!(count_csv_fields("a,b,c,d"), 4);
    }

    #[test]
    fn test_expected_headers_count() {
        assert_eq!(EXPECTED_HEADERS.len(), EXPECTED_FIELD_COUNT);
    }
}
