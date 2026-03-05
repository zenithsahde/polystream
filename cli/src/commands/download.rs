use std::path::{Path, PathBuf};
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
};

use chrono::{DateTime, NaiveDate, Utc};
use clap::{Args, ValueEnum};
use reqwest::Client;
use serde::Deserialize;
use serde_json::Value;

use dialoguer::{theme::ColorfulTheme, MultiSelect};
use std::io::IsTerminal;

use crate::error::{CliError, CliResult};
use poly_stream_common::types::OrderFilledTrade;

// ── External service URLs ──────────────────────────────────────────────────

const GOLDSKY_SUBGRAPH_URL: &str =
    "https://api.goldsky.com/api/public/project_cl6mb8i9h0003e201j6li0diw/subgraphs/orderbook-subgraph/0.0.1/gn";
const GAMMA_API_BASE: &str = "https://gamma-api.polymarket.com";
const CLOB_API_BASE: &str = "https://clob.polymarket.com";
const POLYGON_RPC_URL: &str = "https://polygon.drpc.org";

// ── Contract addresses ─────────────────────────────────────────────────────

const CTF_EXCHANGE_ADDR: &str = "0x4bfb41d5b3570defd03c39a9a4d8de6bd8b8982e";
const NEG_RISK_CTF_EXCHANGE_ADDR: &str = "0xC5d563A36AE78145C45a50134d48A1215220f80a";
const COLLATERAL_TOKEN_ADDR: &str = "0x2791Bca1f2de4661ED88A30C99A7a9449Aa84174";
const ORDER_FILLED_TOPIC: &str =
    "0xd0a08e8c493f9c94f29311604c9de1b4e8c8d4c06bd0c789af57f2d65bfec0f6";

// ── Numeric constants ──────────────────────────────────────────────────────

const SUBGRAPH_PAGE_SIZE: usize = 1000;
const RAW_AMOUNT_DIVISOR: f64 = 1_000_000.0;
const USDC_DECIMALS: f64 = 1_000_000.0;
const RPC_PROGRESS_INTERVAL: usize = 200;
const GAMMA_CONCURRENCY: usize = 10;
const GAMMA_PROGRESS_INTERVAL: usize = 100;

// ── GraphQL queries ────────────────────────────────────────────────────────

const GQL_BY_MAKER_ASSET: &str = "\
query FetchOrderFilledEvents($first: Int!, $skip: Int!, $makerAssetId: String!, \
$startTimestamp: BigInt!, $endTimestamp: BigInt!) { \
orderFilledEvents(first: $first, skip: $skip, orderBy: timestamp, orderDirection: desc, \
where: { makerAssetId: $makerAssetId, timestamp_gte: $startTimestamp, timestamp_lte: $endTimestamp }) \
{ id timestamp maker taker makerAmountFilled takerAmountFilled transactionHash orderHash makerAssetId takerAssetId fee } }";

const GQL_BY_TAKER_ASSET: &str = "\
query FetchOrderFilledEvents($first: Int!, $skip: Int!, $takerAssetId: String!, \
$startTimestamp: BigInt!, $endTimestamp: BigInt!) { \
orderFilledEvents(first: $first, skip: $skip, orderBy: timestamp, orderDirection: desc, \
where: { takerAssetId: $takerAssetId, timestamp_gte: $startTimestamp, timestamp_lte: $endTimestamp }) \
{ id timestamp maker taker makerAmountFilled takerAmountFilled transactionHash orderHash makerAssetId takerAssetId fee } }";

const GQL_BY_MAKER_WALLET: &str = "\
query FetchByWallet($first: Int!, $skip: Int!, $wallet: String!, \
$startTimestamp: BigInt!, $endTimestamp: BigInt!) { \
orderFilledEvents(first: $first, skip: $skip, orderBy: timestamp, orderDirection: desc, \
where: { maker: $wallet, timestamp_gte: $startTimestamp, timestamp_lte: $endTimestamp }) \
{ id timestamp maker taker makerAmountFilled takerAmountFilled transactionHash orderHash makerAssetId takerAssetId fee } }";

const GQL_BY_TAKER_WALLET: &str = "\
query FetchByWallet($first: Int!, $skip: Int!, $wallet: String!, \
$startTimestamp: BigInt!, $endTimestamp: BigInt!) { \
orderFilledEvents(first: $first, skip: $skip, orderBy: timestamp, orderDirection: desc, \
where: { taker: $wallet, timestamp_gte: $startTimestamp, timestamp_lte: $endTimestamp }) \
{ id timestamp maker taker makerAmountFilled takerAmountFilled transactionHash orderHash makerAssetId takerAssetId fee } }";

// ═══════════════════════════════════════════════════════════════════════════
// Public types & entry point
// ═══════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, ValueEnum)]
pub enum DownloadFormat {
    Csv,
    Parquet,
}

#[derive(Debug, Args)]
pub struct DownloadArgs {
    #[arg(long, help = "Market to download (condition ID, slug, or Polymarket URL)")]
    pub market: Option<String>,
    #[arg(long, help = "Wallet address to download trades for (can combine with --market)")]
    pub wallet: Option<String>,
    #[arg(long, help = "Download on-chain trade records (OrderFilled events)")]
    pub trades: bool,
    #[arg(long, help = "Use GoldSky Subgraph for full trade history (requires --trades)")]
    pub subgraph: bool,
    #[arg(long, help = "Start date (YYYY-MM-DD), defaults to all history")]
    pub start: Option<String>,
    #[arg(long, help = "End date (YYYY-MM-DD), defaults to today")]
    pub end: Option<String>,
    #[arg(long, help = "Output file path")]
    pub output: PathBuf,
    #[arg(long, value_enum, default_value = "csv", help = "Output format")]
    pub format: DownloadFormat,
    #[arg(long, help = "Decode transaction input via Python for maker/taker addresses")]
    pub decode: bool,
    #[arg(long, help = "CLOB token ID to query subgraph directly (skips market lookup)")]
    pub token: Option<String>,
    #[arg(long, help = "Skip Polygon RPC calls (block_hash/block_number will be empty)")]
    pub skip_rpc: bool,
    #[arg(long, help = "Download all sub-markets without interactive selection")]
    pub all: bool,
}

pub async fn run(args: DownloadArgs) -> CliResult {
    let default_start = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap();
    let default_end = Utc::now().date_naive();
    let start = match &args.start {
        Some(s) => NaiveDate::parse_from_str(s, "%Y-%m-%d")?,
        None => default_start,
    };
    let end = match &args.end {
        Some(e) => NaiveDate::parse_from_str(e, "%Y-%m-%d")?,
        None => default_end,
    };
    if start > end {
        return Err(CliError::InvalidArgs(
            "`--start` must be before or equal to `--end`".to_string(),
        ));
    }

    if args.wallet.is_none() && args.market.is_none() {
        return Err(CliError::InvalidArgs(
            "Either `--wallet` or `--market` must be provided".to_string(),
        ));
    }

    // ── Wallet mode (optionally filtered by market) ────────────────────
    if let Some(ref wallet) = args.wallet {
        let client = Client::new();

        // If --market is also provided, resolve it to token_ids for filtering
        let market_filter = if let Some(ref market) = args.market {
            let market_input = normalize_market_input(market);
            let token_ids = resolve_market_token_ids(&client, &market_input).await?;
            if token_ids.is_empty() {
                return Err(CliError::InvalidArgs(format!(
                    "Could not resolve any token IDs for market '{market}'"
                )));
            }
            println!(
                "Filtering wallet trades to market tokens: {} token(s)",
                token_ids.len()
            );
            Some(token_ids)
        } else {
            None
        };

        let rows = fetch_wallet_trades(
            &client,
            wallet,
            start,
            end,
            args.skip_rpc,
            market_filter.as_ref(),
        )
        .await?;

        if rows.is_empty() {
            println!(
                "No trades found for wallet {} between {} and {}",
                wallet, start, end
            );
        } else {
            write_trade_rows(&rows, &args.output, &args.format)?;
            println!(
                "Downloaded {} trade records for wallet {} ({} to {}) -> {}",
                rows.len(),
                wallet,
                start,
                end,
                args.output.display()
            );
        }
        return Ok(());
    }

    // ── Market mode ────────────────────────────────────────────────────
    let market = args
        .market
        .as_ref()
        .expect("validated: wallet or market must be present");

    if args.subgraph && !args.trades {
        return Err(CliError::InvalidArgs(
            "`--subgraph` can only be used together with `--trades`".to_string(),
        ));
    }

    if args.token.is_some() && !args.subgraph {
        return Err(CliError::InvalidArgs(
            "`--token` currently only works with --trades --subgraph".to_string(),
        ));
    }

    let client = Client::new();
    let market_input = normalize_market_input(market);

    match market_input {
        MarketInput::Single(market_id) => {
            download_single_market(&client, &market_id, &args, start, end).await
        }
        MarketInput::Event(event_slug) => {
            download_event_markets(&client, &event_slug, &args, start, end).await
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Internal types
// ═══════════════════════════════════════════════════════════════════════════

type TradeDownloadRow = OrderFilledTrade;

#[derive(Debug)]
struct DownloadRow {
    condition_id: String,
    question: String,
    slug: String,
    active: bool,
    closed: bool,
    end_date: String,
}

#[derive(Debug, Clone)]
struct MarketToken {
    token_id: String,
    outcome: String,
}

#[derive(Debug, Deserialize)]
struct SubgraphResponse {
    data: Option<SubgraphData>,
    errors: Option<Vec<SubgraphError>>,
}

#[derive(Debug, Deserialize)]
struct SubgraphData {
    #[serde(rename = "orderFilledEvents")]
    order_filled_events: Vec<SubgraphOrderFilledEvent>,
}

#[derive(Debug, Deserialize)]
struct SubgraphError {
    message: String,
}

#[derive(Debug, Deserialize)]
struct SubgraphOrderFilledEvent {
    timestamp: String,
    maker: String,
    taker: String,
    #[serde(rename = "makerAmountFilled")]
    maker_amount_filled: String,
    #[serde(rename = "takerAmountFilled")]
    taker_amount_filled: String,
    #[serde(rename = "transactionHash")]
    transaction_hash: String,
    #[serde(rename = "orderHash")]
    order_hash: String,
    #[serde(rename = "makerAssetId")]
    maker_asset_id: String,
    #[serde(rename = "takerAssetId")]
    taker_asset_id: String,
    fee: String,
}

#[derive(Debug, Clone)]
struct MarketMeta {
    event_name: String,
    slug: String,
    condition_id: String,
}

impl MarketMeta {
    fn url(&self) -> String {
        if self.slug.is_empty() {
            String::new()
        } else {
            format!("https://polymarket.com/event/{}", self.slug)
        }
    }
}

#[derive(Debug, Clone)]
struct ReceiptInfo {
    block_number: u64,
    block_hash: String,
    transaction_index: u64,
    log_index: u64,
    block_timestamp: u64,
}

/// Parsed market input type: either a single market or an event with sub-markets.
#[derive(Debug, Clone)]
enum MarketInput {
    Single(String),
    Event(String),
}

#[derive(Debug, Clone)]
struct EventMarketInfo {
    question: String,
    condition_id: String,
    slug: String,
    outcomes: Vec<String>,
    active: bool,
}

impl std::fmt::Display for EventMarketInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let outcomes_str = if self.outcomes.is_empty() {
            String::new()
        } else {
            format!(" [{}]", self.outcomes.join("/"))
        };
        let status = if self.active { "" } else { " (closed)" };
        write!(f, "{}{}{}", self.question, outcomes_str, status)
    }
}

/// Market metadata resolved from an asset_id (CLOB token) via Gamma API.
#[derive(Debug, Clone)]
struct AssetMeta {
    condition_id: String,
    question: String,
    slug: String,
    outcome: String,
    neg_risk: bool,
}

/// Shared mutable state passed through subgraph event processing.
struct RpcContext {
    skip_rpc: bool,
    receipt_counter: usize,
    receipt_cache: HashMap<String, ReceiptInfo>,
    block_ts_cache: HashMap<u64, u64>,
}

impl RpcContext {
    fn new(skip_rpc: bool) -> Self {
        Self {
            skip_rpc,
            receipt_counter: 0,
            receipt_cache: HashMap::new(),
            block_ts_cache: HashMap::new(),
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Download orchestration
// ═══════════════════════════════════════════════════════════════════════════

/// Download data for a single market identified by condition_id or slug.
async fn download_single_market(
    client: &Client,
    market_id: &str,
    args: &DownloadArgs,
    start: NaiveDate,
    end: NaiveDate,
) -> CliResult {
    if args.trades {
        let rows = fetch_trade_rows_subgraph(
            client,
            market_id,
            args.token.as_deref(),
            start,
            end,
            args.skip_rpc,
        )
        .await?;
        if rows.is_empty() {
            println!(
                "No trade data returned for condition_id={} between {} and {}",
                market_id, start, end
            );
        }

        write_trade_rows(&rows, &args.output, &args.format)?;
        println!(
            "Downloaded {} trade records for market={} ({} to {}) -> {}",
            rows.len(),
            market_id,
            start,
            end,
            args.output.display()
        );
    } else {
        let rows = fetch_market_rows(client, market_id).await?;
        if rows.is_empty() {
            println!("No market data returned for condition_id={}", market_id);
        }

        write_market_rows(&rows, &args.output, &args.format)?;
        println!(
            "Downloaded {} records for market={} ({} to {}) -> {}",
            rows.len(),
            market_id,
            start,
            end,
            args.output.display()
        );
    }

    if matches!(args.format, DownloadFormat::Parquet) {
        println!("Note: parquet export currently writes JSON content with .parquet extension.");
    }

    Ok(())
}

/// Download data for one or more markets from an event, after interactive selection.
async fn download_event_markets(
    client: &Client,
    event_slug: &str,
    args: &DownloadArgs,
    start: NaiveDate,
    end: NaiveDate,
) -> CliResult {
    let payload = fetch_gamma_market_payload(client, event_slug).await?;
    let Some(payload) = payload else {
        return Err(CliError::InvalidArgs(format!(
            "Could not find event or market for '{event_slug}'"
        )));
    };

    let markets_array = match payload.as_array() {
        Some(arr) if arr.len() > 1 => arr.clone(),
        Some(arr) if arr.len() == 1 => {
            let cid = arr[0]
                .get("conditionId")
                .or_else(|| arr[0].get("condition_id"))
                .and_then(Value::as_str)
                .unwrap_or(event_slug);
            return download_single_market(client, cid, args, start, end).await;
        }
        _ => {
            let cid = payload
                .get("conditionId")
                .or_else(|| payload.get("condition_id"))
                .and_then(Value::as_str)
                .unwrap_or(event_slug);
            return download_single_market(client, cid, args, start, end).await;
        }
    };

    let event_markets = parse_event_markets(&markets_array);
    if event_markets.is_empty() {
        return Err(CliError::InvalidArgs(format!(
            "Event '{event_slug}' returned {} items but none had valid condition IDs",
            markets_array.len()
        )));
    }

    let selected = select_event_markets(event_slug, event_markets, args.all)?;

    let base_output = &args.output;
    let extension = base_output
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("csv");
    let stem = base_output
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("download");
    let parent = base_output.parent().unwrap_or(Path::new("."));
    let use_single_file = selected.len() == 1;

    for (i, market) in selected.iter().enumerate() {
        let output_path = if use_single_file {
            base_output.clone()
        } else {
            let suffix = if market.slug.is_empty() {
                format!("{}", i + 1)
            } else {
                sanitize_filename_segment(&market.slug)
            };
            parent.join(format!("{}_{}.{}", stem, suffix, extension))
        };

        println!(
            "\n[{}/{}] Downloading: {}",
            i + 1,
            selected.len(),
            market.question
        );
        println!("  condition_id: {}", market.condition_id);
        println!("  output: {}", output_path.display());

        if args.trades {
            let rows = fetch_trade_rows_subgraph(
                client,
                &market.condition_id,
                args.token.as_deref(),
                start,
                end,
                args.skip_rpc,
            )
            .await?;

            if rows.is_empty() {
                println!(
                    "  No trade data for {} between {} and {}",
                    market.condition_id, start, end
                );
            } else {
                write_trade_rows(&rows, &output_path, &args.format)?;
                println!(
                    "  Downloaded {} trade records -> {}",
                    rows.len(),
                    output_path.display()
                );
            }
        } else {
            let rows = fetch_market_rows(client, &market.condition_id).await?;
            if rows.is_empty() {
                println!("  No market data for {}", market.condition_id);
            } else {
                write_market_rows(&rows, &output_path, &args.format)?;
                println!(
                    "  Downloaded {} records -> {}",
                    rows.len(),
                    output_path.display()
                );
            }
        }
    }

    println!(
        "\nCompleted download for {} market(s) from event '{}'.",
        selected.len(),
        event_slug
    );

    if matches!(args.format, DownloadFormat::Parquet) {
        println!("Note: parquet export currently writes JSON content with .parquet extension.");
    }

    Ok(())
}

// ═══════════════════════════════════════════════════════════════════════════
// Event markets selection
// ═══════════════════════════════════════════════════════════════════════════

fn parse_event_markets(markets: &[Value]) -> Vec<EventMarketInfo> {
    markets
        .iter()
        .filter_map(|item| {
            let condition_id = item
                .get("conditionId")
                .or_else(|| item.get("condition_id"))
                .and_then(Value::as_str)?
                .to_string();
            let question = item
                .get("question")
                .and_then(Value::as_str)
                .unwrap_or("(untitled)")
                .to_string();
            let slug = item
                .get("slug")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let outcomes: Vec<String> = first_string(item, &["outcomes"])
                .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
                .unwrap_or_default();
            let active = item
                .get("active")
                .and_then(Value::as_bool)
                .unwrap_or(true);

            Some(EventMarketInfo {
                question,
                condition_id,
                slug,
                outcomes,
                active,
            })
        })
        .collect()
}

fn select_event_markets(
    event_slug: &str,
    markets: Vec<EventMarketInfo>,
    select_all: bool,
) -> CliResult<Vec<EventMarketInfo>> {
    if markets.is_empty() {
        return Err(CliError::InvalidArgs(format!(
            "Event '{event_slug}' has no sub-markets"
        )));
    }

    if select_all {
        println!(
            "Event '{}' contains {} sub-markets. Downloading all (--all).",
            event_slug,
            markets.len()
        );
        return Ok(markets);
    }

    if !std::io::stdin().is_terminal() {
        return Err(CliError::InvalidArgs(format!(
            "Event '{}' contains {} sub-markets but stdin is not a terminal. \
             Use --all to download all sub-markets in non-interactive mode.",
            event_slug,
            markets.len()
        )));
    }

    println!(
        "\nEvent '{}' contains {} sub-markets. Select which to download:\n",
        event_slug,
        markets.len()
    );

    let display_items: Vec<String> = markets
        .iter()
        .enumerate()
        .map(|(i, m)| format!("{:>3}. {}", i + 1, m))
        .collect();

    let selections = MultiSelect::with_theme(&ColorfulTheme::default())
        .with_prompt("Use SPACE to select, ENTER to confirm")
        .items(&display_items)
        .report(true)
        .interact()
        .map_err(|e| CliError::InvalidArgs(format!("Selection cancelled: {e}")))?;

    if selections.is_empty() {
        return Err(CliError::InvalidArgs(
            "No markets selected. Use --all to download all sub-markets.".to_string(),
        ));
    }

    let selected: Vec<EventMarketInfo> = selections
        .into_iter()
        .map(|idx| markets[idx].clone())
        .collect();

    println!("\nSelected {} market(s) for download.\n", selected.len());
    Ok(selected)
}

fn sanitize_filename_segment(slug: &str) -> String {
    slug.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(60)
        .collect()
}

// ═══════════════════════════════════════════════════════════════════════════
// Subgraph trade fetching — shared logic
// ═══════════════════════════════════════════════════════════════════════════

/// Convert date range to UTC timestamps.
fn date_range_timestamps(start: NaiveDate, end: NaiveDate) -> CliResult<(i64, i64)> {
    let start_ts = start
        .and_hms_opt(0, 0, 0)
        .ok_or_else(|| CliError::InvalidArgs("Invalid --start date".to_string()))?
        .and_utc()
        .timestamp();
    let end_ts = end
        .and_hms_opt(23, 59, 59)
        .ok_or_else(|| CliError::InvalidArgs("Invalid --end date".to_string()))?
        .and_utc()
        .timestamp();
    Ok((start_ts, end_ts))
}

/// Execute a paginated subgraph query and return all events.
async fn fetch_subgraph_pages(
    client: &Client,
    query: &str,
    variables_builder: &dyn Fn(usize) -> Value,
) -> CliResult<Vec<SubgraphOrderFilledEvent>> {
    let mut all_events = Vec::new();
    let mut skip = 0usize;

    loop {
        let variables = variables_builder(skip);
        let payload = serde_json::json!({
            "query": query,
            "variables": variables,
        });

        let response = client
            .post(GOLDSKY_SUBGRAPH_URL)
            .json(&payload)
            .send()
            .await?;
        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(CliError::InvalidArgs(format!(
                "GoldSky Subgraph returned status {status}: {body}"
            )));
        }

        let body: SubgraphResponse = response.json().await?;
        if let Some(errors) = body.errors {
            let messages = errors
                .into_iter()
                .map(|e| e.message)
                .collect::<Vec<_>>()
                .join("; ");
            return Err(CliError::InvalidArgs(format!(
                "GoldSky Subgraph query failed: {messages}"
            )));
        }

        let events = body
            .data
            .map(|data| data.order_filled_events)
            .unwrap_or_default();
        let page_len = events.len();
        all_events.extend(events);

        if page_len < SUBGRAPH_PAGE_SIZE {
            break;
        }
        skip += SUBGRAPH_PAGE_SIZE;
    }

    Ok(all_events)
}

/// Process a single subgraph event into a `TradeDownloadRow`.
///
/// Returns `None` if the event falls outside the date range.
async fn process_subgraph_event(
    client: &Client,
    event: &SubgraphOrderFilledEvent,
    start: NaiveDate,
    end: NaiveDate,
    meta: &MarketMeta,
    token_to_outcome: &HashMap<String, String>,
    rpc: &mut RpcContext,
) -> CliResult<Option<TradeDownloadRow>> {
    let ts_date = parse_date_from_timestamp(&event.timestamp);
    if let Some(d) = ts_date {
        if d < start || d > end {
            return Ok(None);
        }
    }

    // Determine collateral/token sides
    let maker_uses_usdc = event.maker_asset_id == "0";
    let (collateral_amount_raw, token_amount_raw) = if maker_uses_usdc {
        (
            event.maker_amount_filled.clone(),
            event.taker_amount_filled.clone(),
        )
    } else {
        (
            event.taker_amount_filled.clone(),
            event.maker_amount_filled.clone(),
        )
    };

    let collateral_amount = parse_f64(&collateral_amount_raw) / USDC_DECIMALS;
    let token_amount = parse_f64(&token_amount_raw) / RAW_AMOUNT_DIVISOR;
    let price = if token_amount > 0.0 {
        collateral_amount / token_amount
    } else {
        0.0
    };
    let price_str = format_decimal(price);

    let maker_direction = if maker_uses_usdc { "BUY" } else { "SELL" }.to_string();
    let taker_direction = if maker_uses_usdc { "SELL" } else { "BUY" }.to_string();

    let asset_id = if maker_uses_usdc {
        event.taker_asset_id.clone()
    } else {
        event.maker_asset_id.clone()
    };

    let outcome_raw = token_to_outcome.get(&asset_id).cloned().unwrap_or_default();
    let outcome = capitalize_first(&outcome_raw);

    // Fetch receipt + block metadata (cached)
    let receipt_info = fetch_receipt_cached(client, event, rpc).await;

    let (block_number, block_hash, transaction_index, log_index, block_timestamp) =
        if let Some(info) = receipt_info {
            (
                info.block_number,
                info.block_hash,
                info.transaction_index,
                info.log_index,
                info.block_timestamp,
            )
        } else {
            (0, String::new(), 0, 0, 0)
        };

    let block_ts_str = if block_timestamp > 0 {
        format_ts(block_timestamp)
    } else {
        // Fallback: use subgraph event timestamp
        event
            .timestamp
            .parse::<u64>()
            .ok()
            .map(format_ts)
            .unwrap_or_default()
    };

    let unique_id = if log_index > 0 {
        format!("polygon_{}_{}", event.transaction_hash, log_index)
    } else {
        format!(
            "polygon_{}_{}",
            event.transaction_hash, event.order_hash
        )
    };

    Ok(Some(TradeDownloadRow {
        event_name: meta.event_name.clone(),
        project: "Polymarket".to_string(),
        protocol: "ctf_exchange".to_string(),
        exchange_type: "Orderbook".to_string(),
        condition_id: meta.condition_id.clone(),
        market_address: CTF_EXCHANGE_ADDR.to_string(),
        order_hash: event.order_hash.clone(),
        maker: event.maker.clone(),
        taker: event.taker.clone(),
        asset_id,
        collateral_amount_raw,
        token_amount_raw,
        price_str,
        price,
        maker_amount_raw: event.maker_amount_filled.clone(),
        taker_amount_raw: event.taker_amount_filled.clone(),
        maker_direction,
        taker_direction,
        fee_raw: event.fee.clone(),
        collateral_token_address: COLLATERAL_TOKEN_ADDR.to_string(),
        collateral_token_name: "USD Coin".to_string(),
        collateral_token_symbol: "USDC".to_string(),
        collateral_token_decimals: 6,
        collateral_amount,
        fee_amount: parse_f64(&event.fee) / USDC_DECIMALS,
        usd_exchange_rate: 1.0,
        usd_collateral_amount: collateral_amount,
        usd_fee_amount: parse_f64(&event.fee) / USDC_DECIMALS,
        transaction_index,
        transaction_hash: event.transaction_hash.clone(),
        log_index,
        block_timestamp: block_ts_str.clone(),
        block_number,
        block_hash,
        unique_id,
        created_at: block_ts_str,
        url: meta.url(),
        outcome,
    }))
}

/// Fetch receipt info with caching and progress reporting.
async fn fetch_receipt_cached(
    client: &Client,
    event: &SubgraphOrderFilledEvent,
    rpc: &mut RpcContext,
) -> Option<ReceiptInfo> {
    if rpc.skip_rpc {
        return None;
    }
    if let Some(cached) = rpc.receipt_cache.get(&event.transaction_hash) {
        return Some(cached.clone());
    }
    rpc.receipt_counter += 1;
    if rpc.receipt_counter.is_multiple_of(RPC_PROGRESS_INTERVAL) {
        println!("Fetched {} receipts from RPC...", rpc.receipt_counter);
    }
    fetch_receipt_info(
        client,
        &event.transaction_hash,
        &event.order_hash,
        &mut rpc.receipt_cache,
        &mut rpc.block_ts_cache,
    )
    .await
    .unwrap_or_else(|err| {
        eprintln!(
            "Warning: failed to fetch receipt for {}: {}. Skipping block metadata.",
            event.transaction_hash, err
        );
        None
    })
}

// ═══════════════════════════════════════════════════════════════════════════
// Wallet trades
// ═══════════════════════════════════════════════════════════════════════════

/// Fetch all trades for a wallet address (as maker and taker), enriched with
/// market metadata from Gamma API.
async fn fetch_wallet_trades(
    client: &Client,
    wallet: &str,
    start: NaiveDate,
    end: NaiveDate,
    skip_rpc: bool,
    market_filter: Option<&HashSet<String>>,
) -> CliResult<Vec<TradeDownloadRow>> {
    let wallet_lower = wallet.to_lowercase();
    let (start_ts, end_ts) = date_range_timestamps(start, end)?;

    let empty_meta = MarketMeta {
        event_name: String::new(),
        slug: String::new(),
        condition_id: String::new(),
    };
    let empty_outcomes: HashMap<String, String> = HashMap::new();

    let mut rows = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut rpc = RpcContext::new(skip_rpc);

    for (query, role) in [
        (GQL_BY_MAKER_WALLET, "maker"),
        (GQL_BY_TAKER_WALLET, "taker"),
    ] {
        let wallet_val = wallet_lower.clone();
        let events = fetch_subgraph_pages(client, query, &|skip| {
            serde_json::json!({
                "first": SUBGRAPH_PAGE_SIZE as i64,
                "skip": skip as i64,
                "wallet": wallet_val,
                "startTimestamp": start_ts,
                "endTimestamp": end_ts,
            })
        })
        .await?;

        for event in &events {
            // Early filter: skip events whose asset_id doesn't match the market
            if let Some(filter) = market_filter {
                let maker_asset = event.maker_asset_id.as_str();
                let taker_asset = event.taker_asset_id.as_str();
                if !filter.contains(maker_asset) && !filter.contains(taker_asset) {
                    continue;
                }
            }

            if let Some(mut row) =
                process_subgraph_event(client, event, start, end, &empty_meta, &empty_outcomes, &mut rpc)
                    .await?
            {
                row.market_address = String::new();
                if !seen_ids.insert(row.unique_id.clone()) {
                    continue;
                }
                rows.push(row);
            }
        }

        println!(
            "Fetched {} total unique trades (after {} query) for wallet {}",
            rows.len(),
            role,
            wallet
        );
    }

    // ── RPC gap-fill: fetch events from blocks not yet indexed by subgraph ──
    let rpc_filter = RpcLogFilter::Wallet(wallet_lower.clone());
    let (gap_events, _gap_ts) = fetch_rpc_gap_events(client, &rpc_filter).await?;
    if !gap_events.is_empty() {
        for event in &gap_events {
            // Filter by market tokens
            if let Some(filter) = market_filter {
                if !filter.contains(&event.maker_asset_id)
                    && !filter.contains(&event.taker_asset_id)
                {
                    continue;
                }
            }
            if let Some(mut row) =
                process_subgraph_event(client, event, start, end, &empty_meta, &empty_outcomes, &mut rpc)
                    .await?
            {
                row.market_address = String::new();
                if !seen_ids.insert(row.unique_id.clone()) {
                    continue;
                }
                rows.push(row);
            }
        }
        println!(
            "After RPC gap-fill: {} total unique trades for wallet {}",
            rows.len(),
            wallet
        );
    }

    // Enrich with market metadata from Gamma API
    // When market_filter is set, only look up filtered token_ids (much faster)
    let unique_asset_ids: Vec<String> = rows
        .iter()
        .map(|r| r.asset_id.clone())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();

    println!(
        "Looking up market info for {} unique tokens via Gamma API...",
        unique_asset_ids.len()
    );

    let asset_meta = fetch_asset_meta_batch(client, &unique_asset_ids).await;

    let mut enriched = 0usize;
    for row in &mut rows {
        if let Some(meta) = asset_meta.get(&row.asset_id) {
            row.condition_id = meta.condition_id.clone();
            row.event_name = meta.question.clone();
            row.outcome = meta.outcome.clone();
            row.market_address = if meta.neg_risk {
                NEG_RISK_CTF_EXCHANGE_ADDR.to_string()
            } else {
                CTF_EXCHANGE_ADDR.to_string()
            };
            if !meta.slug.is_empty() {
                row.url = format!("https://polymarket.com/event/{}", meta.slug);
            }
            enriched += 1;
        }
    }

    println!(
        "Enriched {}/{} trades with market info ({} tokens resolved)",
        enriched,
        rows.len(),
        asset_meta.len()
    );
    if !rows.is_empty() && enriched == 0 {
        eprintln!(
            "Warning: enrichment failed for all trades — Gamma API may be unreachable. \
             Fields like event_name, condition_id, outcome, url will be empty."
        );
    }

    rows.sort_by_key(|row| Reverse(row.block_timestamp.clone()));
    Ok(rows)
}

/// Batch-fetch market metadata for a list of asset_ids via Gamma API.
async fn fetch_asset_meta_batch(
    client: &Client,
    asset_ids: &[String],
) -> HashMap<String, AssetMeta> {
    use futures::stream::{self, StreamExt};

    let counter = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let total = asset_ids.len();

    let results: Vec<(String, Option<AssetMeta>)> = stream::iter(asset_ids.iter().cloned())
        .map(|asset_id| {
            let client = client.clone();
            let counter = counter.clone();
            async move {
                let meta = fetch_single_asset_meta(&client, &asset_id).await;
                let done = counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                if done.is_multiple_of(GAMMA_PROGRESS_INTERVAL) || done == total {
                    println!("  Gamma API: {}/{} tokens queried...", done, total);
                }
                (asset_id, meta)
            }
        })
        .buffer_unordered(GAMMA_CONCURRENCY)
        .collect()
        .await;

    let mut map = HashMap::new();
    for (asset_id, meta) in results {
        if let Some(m) = meta {
            map.insert(asset_id, m);
        }
    }
    map
}

/// Fetch market metadata for a single asset_id from Gamma API (with retry).
async fn fetch_single_asset_meta(client: &Client, asset_id: &str) -> Option<AssetMeta> {
    let url = format!("{}/markets?clob_token_ids={}", GAMMA_API_BASE, asset_id);
    let mut last_err = String::new();
    for attempt in 0..3 {
        if attempt > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(500 * attempt as u64)).await;
        }
        match client.get(&url).send().await {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(payload) = resp.json::<Value>().await {
                    return parse_asset_meta_payload(&payload, asset_id);
                }
            }
            Ok(resp) => {
                last_err = format!("HTTP {}", resp.status());
            }
            Err(e) => {
                last_err = e.to_string();
            }
        }
    }
    eprintln!(
        "Warning: Gamma API failed for asset_id {}...{}: {}",
        &asset_id[..8.min(asset_id.len())],
        &asset_id[asset_id.len().saturating_sub(6)..],
        last_err
    );
    None
}

fn parse_asset_meta_payload(payload: &Value, asset_id: &str) -> Option<AssetMeta> {
    let item = payload.as_array()?.first()?;

    let condition_id = item
        .get("conditionId")
        .or_else(|| item.get("condition_id"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let question = item
        .get("question")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let slug = item
        .get("slug")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();

    let clob_ids: Vec<String> = item
        .get("clobTokenIds")
        .and_then(Value::as_str)
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();
    let outcomes: Vec<String> = item
        .get("outcomes")
        .and_then(Value::as_str)
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();

    let outcome = clob_ids
        .iter()
        .position(|id| id == asset_id)
        .and_then(|idx| outcomes.get(idx))
        .map(|s| capitalize_first(s))
        .unwrap_or_default();

    let neg_risk = item
        .get("negRisk")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    Some(AssetMeta {
        condition_id,
        question,
        slug,
        outcome,
        neg_risk,
    })
}

// ═══════════════════════════════════════════════════════════════════════════
// Market-based subgraph trades
// ═══════════════════════════════════════════════════════════════════════════

async fn fetch_trade_rows_subgraph(
    client: &Client,
    condition_id: &str,
    token_override: Option<&str>,
    start: NaiveDate,
    end: NaiveDate,
    skip_rpc: bool,
) -> CliResult<Vec<TradeDownloadRow>> {
    let (start_ts, end_ts) = date_range_timestamps(start, end)?;

    let (meta, tokens) = fetch_market_meta_and_tokens(client, condition_id, token_override).await?;
    let mut token_to_outcome: HashMap<String, String> = HashMap::new();
    let mut asset_ids = Vec::new();
    for token in &tokens {
        token_to_outcome.insert(token.token_id.clone(), token.outcome.clone());
        asset_ids.push(token.token_id.clone());
    }

    if asset_ids.is_empty() {
        return Ok(Vec::new());
    }

    let mut rows = Vec::new();
    let mut rpc = RpcContext::new(skip_rpc);

    for asset_id in &asset_ids {
        for (query, var_name) in [
            (GQL_BY_MAKER_ASSET, "makerAssetId"),
            (GQL_BY_TAKER_ASSET, "takerAssetId"),
        ] {
            let aid = asset_id.clone();
            let events = fetch_subgraph_pages(client, query, &|skip| {
                serde_json::json!({
                    "first": SUBGRAPH_PAGE_SIZE as i64,
                    "skip": skip as i64,
                    var_name: aid,
                    "startTimestamp": start_ts,
                    "endTimestamp": end_ts,
                })
            })
            .await?;

            for event in &events {
                if let Some(row) = process_subgraph_event(
                    client,
                    event,
                    start,
                    end,
                    &meta,
                    &token_to_outcome,
                    &mut rpc,
                )
                .await?
                {
                    rows.push(row);
                }
            }
        }
    }

    // ── RPC gap-fill ──
    let asset_id_set: HashSet<String> = asset_ids.iter().cloned().collect();
    let (gap_events, _gap_ts) = fetch_rpc_gap_events(client, &RpcLogFilter::None).await?;
    if !gap_events.is_empty() {
        for event in &gap_events {
            // Filter by asset_id (token_id)
            if !asset_id_set.contains(&event.maker_asset_id)
                && !asset_id_set.contains(&event.taker_asset_id)
            {
                continue;
            }
            if let Some(row) = process_subgraph_event(
                client,
                event,
                start,
                end,
                &meta,
                &token_to_outcome,
                &mut rpc,
            )
            .await?
            {
                rows.push(row);
            }
        }
        println!(
            "After RPC gap-fill: {} total trades for market",
            rows.len()
        );
    }

    rows.sort_by_key(|row| Reverse(row.block_timestamp.clone()));
    Ok(rows)
}

// ═══════════════════════════════════════════════════════════════════════════
// Gamma / CLOB API lookups
// ═══════════════════════════════════════════════════════════════════════════

async fn fetch_gamma_market_payload(
    client: &Client,
    condition_or_slug: &str,
) -> CliResult<Option<Value>> {
    let condition_lower = condition_or_slug.to_lowercase();
    let is_condition_id = condition_or_slug.starts_with("0x");

    if is_condition_id {
        let endpoints = [
            format!("{GAMMA_API_BASE}/markets?condition_id={condition_or_slug}"),
            format!("{GAMMA_API_BASE}/markets?condition_ids={condition_or_slug}"),
        ];
        for url in endpoints {
            if let Some(found) = fetch_and_match_gamma(client, &url, &condition_lower).await? {
                return Ok(Some(found));
            }
        }
    } else {
        let slug_url = format!("{GAMMA_API_BASE}/markets?slug={condition_or_slug}");
        if let Some(payload) = fetch_gamma_raw(client, &slug_url).await? {
            if let Some(arr) = payload.as_array() {
                if !arr.is_empty() {
                    return Ok(Some(payload));
                }
            } else if payload.is_object() {
                return Ok(Some(payload));
            }
        }
    }

    // Fallback: events endpoint
    let slug_url = format!("{GAMMA_API_BASE}/events?slug={condition_or_slug}");
    if let Some(payload) = fetch_gamma_raw(client, &slug_url).await? {
        let markets = payload
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|evt| evt.get("markets"))
            .and_then(Value::as_array);
        if let Some(mkts) = markets {
            if !mkts.is_empty() {
                return Ok(Some(Value::Array(mkts.clone())));
            }
        }
    }

    // Fallback: CLOB API
    let clob_url = format!("{CLOB_API_BASE}/markets/{condition_or_slug}");
    if let Some(payload) = fetch_gamma_raw(client, &clob_url).await? {
        if payload.is_object()
            && payload
                .get("condition_id")
                .and_then(Value::as_str)
                .map(|c| c.to_lowercase() == condition_lower)
                .unwrap_or(false)
        {
            let clob_market = convert_clob_to_gamma(&payload);
            return Ok(Some(clob_market));
        }
    }

    println!(
        "Warning: Neither Gamma nor CLOB API found market for {condition_or_slug}. You may pass --token to bypass."
    );
    Ok(None)
}

async fn fetch_and_match_gamma(
    client: &Client,
    url: &str,
    condition_lower: &str,
) -> CliResult<Option<Value>> {
    let Some(payload) = fetch_gamma_raw(client, url).await? else {
        return Ok(None);
    };

    let matched = extract_matching_markets(&payload, condition_lower);
    if matched.is_empty() {
        Ok(None)
    } else if matched.len() == 1 {
        Ok(matched.into_iter().next())
    } else {
        Ok(Some(Value::Array(matched)))
    }
}

fn extract_matching_markets(payload: &Value, condition_lower: &str) -> Vec<Value> {
    let mut out = Vec::new();
    for item in flatten_markets(payload) {
        let cond = item
            .get("conditionId")
            .or_else(|| item.get("condition_id"))
            .and_then(Value::as_str)
            .map(|cid| cid.to_lowercase())
            .unwrap_or_default();
        if cond == condition_lower {
            out.push(item.clone());
        }
    }
    out
}

fn flatten_markets(payload: &Value) -> Vec<&Value> {
    if let Some(arr) = payload.as_array() {
        return arr.iter().collect();
    }
    if let Some(obj) = payload.as_object() {
        if let Some(markets) = obj.get("markets").and_then(Value::as_array) {
            return markets.iter().collect();
        }
    }
    vec![payload]
}

/// Convert CLOB API response to Gamma-like format.
fn convert_clob_to_gamma(clob: &Value) -> Value {
    let condition_id = clob
        .get("condition_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let question = clob
        .get("question")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    let mut clob_token_ids = Vec::new();
    let mut outcomes = Vec::new();
    if let Some(tokens) = clob.get("tokens").and_then(Value::as_array) {
        for t in tokens {
            if let Some(tid) = t.get("token_id").and_then(Value::as_str) {
                clob_token_ids.push(tid.to_string());
            }
            if let Some(outcome) = t.get("outcome").and_then(Value::as_str) {
                outcomes.push(outcome.to_string());
            }
        }
    }

    let mut slug = String::new();
    if let Some(events) = clob.get("events").and_then(Value::as_array) {
        if let Some(first) = events.first() {
            if let Some(s) = first.get("slug").and_then(Value::as_str) {
                slug = s.to_string();
            }
        }
    }
    if slug.is_empty() {
        if let Some(s) = clob.get("market_slug").and_then(Value::as_str) {
            slug = s.to_string();
        }
    }

    serde_json::json!({
        "conditionId": condition_id,
        "question": question,
        "slug": slug,
        "clobTokenIds": serde_json::to_string(&clob_token_ids).unwrap_or_default(),
        "outcomes": serde_json::to_string(&outcomes).unwrap_or_default(),
    })
}

async fn fetch_gamma_raw(client: &Client, url: &str) -> CliResult<Option<Value>> {
    let response = match client.get(url).send().await {
        Ok(resp) => resp,
        Err(err) => {
            eprintln!("Gamma request failed: {url} err={err}");
            return Ok(None);
        }
    };
    if !response.status().is_success() {
        return Ok(None);
    }

    let payload: Value = match response.json().await {
        Ok(v) => v,
        Err(err) => {
            eprintln!("Gamma response parse failed: {url} err={err}");
            return Ok(None);
        }
    };
    Ok(Some(payload))
}

// ═══════════════════════════════════════════════════════════════════════════
// Market metadata & token resolution
// ═══════════════════════════════════════════════════════════════════════════

async fn fetch_market_rows(client: &Client, condition_id: &str) -> CliResult<Vec<DownloadRow>> {
    if let Some(payload) = fetch_gamma_market_payload(client, condition_id).await? {
        let rows = rows_from_value(&payload, condition_id);
        if !rows.is_empty() {
            return Ok(rows);
        }
    }
    Ok(Vec::new())
}

async fn fetch_market_meta_and_tokens(
    client: &Client,
    condition_id: &str,
    token_override: Option<&str>,
) -> CliResult<(MarketMeta, Vec<MarketToken>)> {
    if let Some(token) = token_override {
        let meta = MarketMeta {
            event_name: "Unknown".to_string(),
            slug: String::new(),
            condition_id: condition_id.to_string(),
        };
        let tokens = vec![MarketToken {
            token_id: token.to_string(),
            outcome: "unknown".to_string(),
        }];
        return Ok((meta, tokens));
    }

    let payload = fetch_gamma_market_payload(client, condition_id).await?;
    let (event_name, slug, resolved_cid) = if let Some(val) = &payload {
        let items: Vec<&Value> = if let Some(array) = val.as_array() {
            array.iter().collect()
        } else {
            vec![val]
        };
        let first = items.first().copied().unwrap_or(&Value::Null);
        let name = first
            .get("question")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let slug = first
            .get("slug")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let cid = first
            .get("conditionId")
            .or_else(|| first.get("condition_id"))
            .and_then(Value::as_str)
            .unwrap_or(condition_id)
            .to_string();
        (name, slug, cid)
    } else {
        (String::new(), String::new(), condition_id.to_string())
    };

    let meta = MarketMeta {
        event_name,
        slug,
        condition_id: resolved_cid,
    };
    let tokens = fetch_market_tokens(client, condition_id, token_override).await?;
    Ok((meta, tokens))
}

async fn fetch_market_tokens(
    client: &Client,
    condition_id: &str,
    token_override: Option<&str>,
) -> CliResult<Vec<MarketToken>> {
    if let Some(token) = token_override {
        return Ok(vec![MarketToken {
            token_id: token.to_string(),
            outcome: "unknown".to_string(),
        }]);
    }

    let payload = fetch_gamma_market_payload(client, condition_id).await?;
    let Some(payload) = payload else {
        return Ok(Vec::new());
    };

    let items: Vec<&Value> = if let Some(array) = payload.as_array() {
        array.iter().collect()
    } else if payload.is_object() {
        vec![&payload]
    } else {
        Vec::new()
    };

    let mut seen = HashSet::new();
    let mut tokens = Vec::new();
    for item in items {
        let outcomes_list: Vec<String> = first_string(item, &["outcomes"])
            .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
            .unwrap_or_default();

        if let Some(clob_token_ids_str) = first_string(item, &["clobTokenIds"]) {
            if let Ok(clob_token_ids) = serde_json::from_str::<Vec<String>>(&clob_token_ids_str) {
                for (idx, token_id) in clob_token_ids.into_iter().enumerate() {
                    let outcome = outcomes_list
                        .get(idx)
                        .map(|s| s.as_str())
                        .unwrap_or(if idx == 0 { "Yes" } else { "No" });
                    collect_token(&mut tokens, &mut seen, Some(token_id), outcome);
                }
            }
        }

        collect_token(
            &mut tokens,
            &mut seen,
            first_string(item, &["outcomeYesTokenId", "outcome_yes_token_id"]),
            "yes",
        );
        collect_token(
            &mut tokens,
            &mut seen,
            first_string(item, &["outcomeNoTokenId", "outcome_no_token_id"]),
            "no",
        );

        if let Some(token_items) = item.get("tokens").and_then(Value::as_array) {
            for token_item in token_items {
                let token_id = first_string(token_item, &["token_id", "tokenId", "assetId"]);
                let outcome = first_string(token_item, &["outcome", "name"])
                    .unwrap_or_else(|| "unknown".to_string())
                    .to_lowercase();
                collect_token(&mut tokens, &mut seen, token_id, &outcome);
            }
        }
    }

    Ok(tokens)
}

/// Resolve a MarketInput (slug or condition_id) into a set of CLOB token_ids.
async fn resolve_market_token_ids(
    client: &Client,
    market_input: &MarketInput,
) -> CliResult<HashSet<String>> {
    let mut all_token_ids = HashSet::new();

    match market_input {
        MarketInput::Single(id) => {
            let tokens = fetch_market_tokens(client, id, None).await?;
            for t in tokens {
                all_token_ids.insert(t.token_id);
            }
        }
        MarketInput::Event(slug) => {
            let payload = fetch_gamma_market_payload(client, slug).await?;
            if let Some(payload) = payload {
                let items: Vec<&Value> = if let Some(arr) = payload.as_array() {
                    arr.iter().collect()
                } else {
                    vec![&payload]
                };
                for item in items {
                    let cid = item
                        .get("conditionId")
                        .or_else(|| item.get("condition_id"))
                        .and_then(Value::as_str)
                        .unwrap_or(slug);
                    let tokens = fetch_market_tokens(client, cid, None).await?;
                    for t in tokens {
                        all_token_ids.insert(t.token_id);
                    }
                }
            }
        }
    }

    Ok(all_token_ids)
}

fn collect_token(
    out: &mut Vec<MarketToken>,
    seen: &mut HashSet<String>,
    token_id: Option<String>,
    outcome: &str,
) {
    let Some(token_id) = token_id else { return };
    if token_id.is_empty() {
        return;
    }
    if seen.insert(token_id.clone()) {
        out.push(MarketToken {
            token_id,
            outcome: outcome.to_string(),
        });
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// RPC helpers (receipt & block)
// ═══════════════════════════════════════════════════════════════════════════

async fn fetch_receipt_info(
    client: &Client,
    tx_hash: &str,
    order_hash: &str,
    receipt_cache: &mut HashMap<String, ReceiptInfo>,
    block_cache: &mut HashMap<u64, u64>,
) -> CliResult<Option<ReceiptInfo>> {
    if let Some(info) = receipt_cache.get(tx_hash) {
        return Ok(Some(info.clone()));
    }

    let payload = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "eth_getTransactionReceipt",
        "params": [tx_hash],
    });
    let resp = client
        .post(POLYGON_RPC_URL)
        .json(&payload)
        .send()
        .await?;
    if !resp.status().is_success() {
        return Ok(None);
    }
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    let result = body.get("result").cloned().unwrap_or(Value::Null);
    if result.is_null() {
        return Ok(None);
    }

    let block_number = result
        .get("blockNumber")
        .and_then(Value::as_str)
        .and_then(hex_to_u64)
        .unwrap_or(0);
    let block_hash = result
        .get("blockHash")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let transaction_index = result
        .get("transactionIndex")
        .and_then(Value::as_str)
        .and_then(hex_to_u64)
        .unwrap_or(0);

    let order_hash_lc = order_hash.to_lowercase();
    let mut log_index = 0u64;
    if let Some(logs) = result.get("logs").and_then(Value::as_array) {
        for log in logs {
            let topics_opt = log.get("topics").and_then(Value::as_array);
            if let Some(topics) = topics_opt {
                let topic0 = topics.first().and_then(Value::as_str).unwrap_or("");
                let topic1 = topics.get(1).and_then(Value::as_str).unwrap_or("");
                if topic0.eq_ignore_ascii_case(ORDER_FILLED_TOPIC)
                    && topic1.to_lowercase() == order_hash_lc
                {
                    log_index = log
                        .get("logIndex")
                        .and_then(Value::as_str)
                        .and_then(hex_to_u64)
                        .unwrap_or(0);
                    break;
                }
            }
        }
    }

    let block_timestamp =
        if let Some(ts_hex) = result.get("blockTimestamp").and_then(Value::as_str) {
            hex_to_u64(ts_hex).unwrap_or(0)
        } else if block_number > 0 {
            fetch_block_timestamp(client, block_number, block_cache).await?
        } else {
            0
        };

    let info = ReceiptInfo {
        block_number,
        block_hash,
        transaction_index,
        log_index,
        block_timestamp,
    };
    receipt_cache.insert(tx_hash.to_string(), info.clone());
    Ok(Some(info))
}

async fn fetch_block_timestamp(
    client: &Client,
    block_number: u64,
    cache: &mut HashMap<u64, u64>,
) -> CliResult<u64> {
    if let Some(ts) = cache.get(&block_number) {
        return Ok(*ts);
    }

    let hex_block = format!("0x{:x}", block_number);
    let payload = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "eth_getBlockByNumber",
        "params": [hex_block, false],
    });

    let resp = client
        .post(POLYGON_RPC_URL)
        .json(&payload)
        .send()
        .await?;
    if !resp.status().is_success() {
        return Ok(0);
    }
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    let ts_hex = body
        .get("result")
        .and_then(|r| r.get("timestamp"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let ts = hex_to_u64(ts_hex).unwrap_or(0);
    if ts > 0 {
        cache.insert(block_number, ts);
    }
    Ok(ts)
}

// ═══════════════════════════════════════════════════════════════════════════
// RPC gap-fill: fetch OrderFilled events from blocks not yet indexed by subgraph
// ═══════════════════════════════════════════════════════════════════════════

/// Query the subgraph `_meta` to get the latest indexed block number.
async fn fetch_subgraph_indexed_block(client: &Client) -> CliResult<u64> {
    let payload = serde_json::json!({
        "query": "{ _meta { block { number } } }",
    });
    let resp = client
        .post(GOLDSKY_SUBGRAPH_URL)
        .json(&payload)
        .send()
        .await?;
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    let block_num = body
        .pointer("/data/_meta/block/number")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Ok(block_num)
}

/// Get the latest Polygon block number via RPC.
async fn fetch_latest_polygon_block(client: &Client) -> CliResult<u64> {
    let payload = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "eth_blockNumber",
        "params": [],
    });
    let resp = client
        .post(POLYGON_RPC_URL)
        .json(&payload)
        .send()
        .await?;
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    let hex = body
        .get("result")
        .and_then(Value::as_str)
        .unwrap_or("0x0");
    Ok(hex_to_u64(hex).unwrap_or(0))
}

/// Maximum block range per `eth_getLogs` request (drpc free tier limit).
const RPC_LOG_BLOCK_STEP: u64 = 1000;

/// Filter mode for RPC log queries.
enum RpcLogFilter {
    /// Filter by wallet address (topic[2]=maker OR topic[3]=taker).
    Wallet(String),
    /// No additional topic filter (fetch all OrderFilled events).
    None,
}

/// Fetch OrderFilled event logs from a block range via `eth_getLogs`, targeting
/// both CTF Exchange and NegRisk CTF Exchange contracts.
async fn fetch_rpc_order_filled_logs(
    client: &Client,
    from_block: u64,
    to_block: u64,
    filter: &RpcLogFilter,
) -> CliResult<Vec<Value>> {
    let mut all_logs = Vec::new();
    let mut start = from_block;

    // Build topic filters based on mode
    let topic_sets: Vec<Value> = match filter {
        RpcLogFilter::Wallet(wallet) => {
            let padded = format!("0x{:0>64}", wallet.trim_start_matches("0x"));
            // Query as maker (topic[2]) and as taker (topic[3]) separately
            vec![
                serde_json::json!([ORDER_FILLED_TOPIC, Value::Null, padded]),
                serde_json::json!([ORDER_FILLED_TOPIC, Value::Null, Value::Null, padded]),
            ]
        }
        RpcLogFilter::None => {
            vec![serde_json::json!([ORDER_FILLED_TOPIC])]
        }
    };

    while start <= to_block {
        let end = std::cmp::min(start + RPC_LOG_BLOCK_STEP - 1, to_block);
        let from_hex = format!("0x{:x}", start);
        let to_hex = format!("0x{:x}", end);

        // Query both exchange contracts × each topic set
        for address in [CTF_EXCHANGE_ADDR, NEG_RISK_CTF_EXCHANGE_ADDR] {
            for topics in &topic_sets {
                let payload = serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "eth_getLogs",
                    "params": [{
                        "fromBlock": from_hex,
                        "toBlock": to_hex,
                        "address": address,
                        "topics": topics,
                    }],
                });
                let resp = client
                    .post(POLYGON_RPC_URL)
                    .json(&payload)
                    .send()
                    .await?;
                let body: Value = resp.json().await.unwrap_or(Value::Null);
                if let Some(err) = body.get("error") {
                    eprintln!(
                        "Warning: eth_getLogs RPC error (blocks {}..{}): {}",
                        start, end, err
                    );
                    continue;
                }
                if let Some(logs) = body.get("result").and_then(Value::as_array) {
                    all_logs.extend(logs.clone());
                }
            }
        }

        start = end + 1;
    }

    Ok(all_logs)
}

/// Parse a single `eth_getLogs` entry into a `SubgraphOrderFilledEvent`.
fn parse_log_to_subgraph_event(log: &Value, block_timestamp: u64) -> Option<SubgraphOrderFilledEvent> {
    let topics = log.get("topics").and_then(Value::as_array)?;
    if topics.len() < 4 {
        return None;
    }

    let order_hash = topics[1].as_str()?.to_string();
    let maker = format!("0x{}", &topics[2].as_str()?[26..]); // strip zero-padding
    let taker = format!("0x{}", &topics[3].as_str()?[26..]);

    let data = log.get("data").and_then(Value::as_str)?;
    let data_hex = data.strip_prefix("0x").unwrap_or(data);
    if data_hex.len() < 64 * 5 {
        return None;
    }

    let word = |i: usize| &data_hex[i * 64..(i + 1) * 64];
    let maker_asset_id = u256_to_decimal(word(0));
    let taker_asset_id = u256_to_decimal(word(1));
    let maker_amount_filled = u256_to_decimal(word(2));
    let taker_amount_filled = u256_to_decimal(word(3));
    let fee = u256_to_decimal(word(4));

    let tx_hash = log.get("transactionHash").and_then(Value::as_str)?.to_string();

    Some(SubgraphOrderFilledEvent {
        timestamp: block_timestamp.to_string(),
        maker,
        taker,
        maker_amount_filled,
        taker_amount_filled,
        transaction_hash: tx_hash,
        order_hash,
        maker_asset_id,
        taker_asset_id,
        fee,
    })
}

/// Convert a 64-char hex word (u256) to a decimal string.
fn u256_to_decimal(hex: &str) -> String {
    // For asset IDs that can be very large, use u128 pairs
    if hex.len() != 64 {
        return "0".to_string();
    }
    let hi = u128::from_str_radix(&hex[..32], 16).unwrap_or(0);
    let lo = u128::from_str_radix(&hex[32..], 16).unwrap_or(0);
    if hi == 0 {
        lo.to_string()
    } else {
        // Full u256: hi * 2^128 + lo
        // Use string-based multiplication for exact result
        u256_to_string(hi, lo)
    }
}

/// Exact u256 decimal string from hi/lo u128 halves.
fn u256_to_string(hi: u128, lo: u128) -> String {
    if hi == 0 {
        return lo.to_string();
    }
    // hi * 2^128 + lo — use num-style big multiplication via strings
    // 2^128 = 340282366920938463463374607431768211456
    const POW2_128: &str = "340282366920938463463374607431768211456";
    let hi_str = hi.to_string();
    let product = bigdec_mul(&hi_str, POW2_128);
    bigdec_add(&product, &lo.to_string())
}

fn bigdec_mul(a: &str, b: &str) -> String {
    let a_digits: Vec<u64> = a.chars().rev().map(|c| c.to_digit(10).unwrap() as u64).collect();
    let b_digits: Vec<u64> = b.chars().rev().map(|c| c.to_digit(10).unwrap() as u64).collect();
    let mut result = vec![0u64; a_digits.len() + b_digits.len()];
    for (i, &ad) in a_digits.iter().enumerate() {
        for (j, &bd) in b_digits.iter().enumerate() {
            result[i + j] += ad * bd;
        }
    }
    for i in 0..result.len() - 1 {
        result[i + 1] += result[i] / 10;
        result[i] %= 10;
    }
    let s: String = result.iter().rev().map(|d| char::from_digit(*d as u32, 10).unwrap()).collect();
    let trimmed = s.trim_start_matches('0');
    if trimmed.is_empty() { "0".to_string() } else { trimmed.to_string() }
}

fn bigdec_add(a: &str, b: &str) -> String {
    let a_digits: Vec<u64> = a.chars().rev().map(|c| c.to_digit(10).unwrap() as u64).collect();
    let b_digits: Vec<u64> = b.chars().rev().map(|c| c.to_digit(10).unwrap() as u64).collect();
    let len = std::cmp::max(a_digits.len(), b_digits.len()) + 1;
    let mut result = vec![0u64; len];
    for (i, &d) in a_digits.iter().enumerate() {
        result[i] += d;
    }
    for (i, &d) in b_digits.iter().enumerate() {
        result[i] += d;
    }
    for i in 0..result.len() - 1 {
        result[i + 1] += result[i] / 10;
        result[i] %= 10;
    }
    let s: String = result.iter().rev().map(|d| char::from_digit(*d as u32, 10).unwrap()).collect();
    let trimmed = s.trim_start_matches('0');
    if trimmed.is_empty() { "0".to_string() } else { trimmed.to_string() }
}

/// Fetch gap-fill events from RPC for blocks the subgraph hasn't indexed yet.
/// Returns parsed events and a map of tx_hash -> block_timestamp for later use.
async fn fetch_rpc_gap_events(
    client: &Client,
    filter: &RpcLogFilter,
) -> CliResult<(Vec<SubgraphOrderFilledEvent>, HashMap<String, u64>)> {
    let subgraph_block = fetch_subgraph_indexed_block(client).await?;
    let latest_block = fetch_latest_polygon_block(client).await?;

    if subgraph_block == 0 || latest_block <= subgraph_block {
        return Ok((Vec::new(), HashMap::new()));
    }

    let gap = latest_block - subgraph_block;
    println!(
        "Subgraph indexed to block {}, chain at {}. Fetching {} gap blocks via RPC...",
        subgraph_block, latest_block, gap
    );

    let logs = fetch_rpc_order_filled_logs(client, subgraph_block + 1, latest_block, filter).await?;
    println!("Found {} OrderFilled logs in gap blocks", logs.len());

    // We need block timestamps for each unique block
    let mut block_numbers: HashSet<u64> = HashSet::new();
    for log in &logs {
        if let Some(bn) = log.get("blockNumber").and_then(Value::as_str).and_then(hex_to_u64) {
            block_numbers.insert(bn);
        }
    }

    let mut block_ts_cache: HashMap<u64, u64> = HashMap::new();
    for &bn in &block_numbers {
        let ts = fetch_block_timestamp(client, bn, &mut block_ts_cache).await?;
        block_ts_cache.insert(bn, ts);
    }

    let mut events = Vec::new();
    let mut tx_block_ts: HashMap<String, u64> = HashMap::new();
    for log in &logs {
        let bn = log.get("blockNumber").and_then(Value::as_str).and_then(hex_to_u64).unwrap_or(0);
        let ts = block_ts_cache.get(&bn).copied().unwrap_or(0);
        if let Some(ev) = parse_log_to_subgraph_event(log, ts) {
            tx_block_ts.insert(ev.transaction_hash.clone(), ts);
            events.push(ev);
        }
    }

    println!("Parsed {} OrderFilled events from RPC gap", events.len());
    Ok((events, tx_block_ts))
}

// ═══════════════════════════════════════════════════════════════════════════
// CSV / Parquet export
// ═══════════════════════════════════════════════════════════════════════════

fn write_market_rows(
    rows: &[DownloadRow],
    output: &Path,
    format: &DownloadFormat,
) -> CliResult {
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match format {
        DownloadFormat::Csv => write_market_csv(rows, output),
        DownloadFormat::Parquet => write_market_parquet_placeholder(rows, output),
    }
}

fn write_trade_rows(
    rows: &[TradeDownloadRow],
    output: &Path,
    format: &DownloadFormat,
) -> CliResult {
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match format {
        DownloadFormat::Csv => write_trade_csv(rows, output),
        DownloadFormat::Parquet => write_trade_parquet_placeholder(rows, output),
    }
}

fn write_market_csv(rows: &[DownloadRow], output: &Path) -> CliResult {
    let mut data = String::from("condition_id,question,slug,active,closed,end_date\n");
    for row in rows {
        data.push_str(&format!(
            "{},{},{},{},{},{}\n",
            csv_escape(&row.condition_id),
            csv_escape(&row.question),
            csv_escape(&row.slug),
            row.active,
            row.closed,
            csv_escape(&row.end_date)
        ));
    }
    std::fs::write(output, data)?;
    Ok(())
}

fn write_trade_csv(rows: &[TradeDownloadRow], output: &Path) -> CliResult {
    use std::fmt::Write;
    let mut data = String::from("event_name,project,protocol,exchange_type,condition_id,market_address,order_hash,maker,taker,asset_id,collateral_amount_raw,token_amount_raw,price_str,price,maker_amount_raw,taker_amount_raw,maker_direction,taker_direction,fee_raw,collateral_token_address,collateral_token_name,collateral_token_symbol,collateral_token_decimals,collateral_amount,fee_amount,usd_exchange_rate,usd_collateral_amount,usd_fee_amount,transaction_index,transaction_hash,log_index,block_timestamp,block_number,block_hash,unique_id,created_at,url,outcome\n");
    for row in rows {
        let _ = writeln!(
            data,
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{:.6},{:.6},{},{:.6},{:.6},{},{},{},{},{},{},{},{},{},{}",
            csv_escape(&row.event_name),
            csv_escape(&row.project),
            csv_escape(&row.protocol),
            csv_escape(&row.exchange_type),
            csv_escape(&row.condition_id),
            csv_escape(&row.market_address),
            csv_escape(&row.order_hash),
            csv_escape(&row.maker),
            csv_escape(&row.taker),
            csv_escape(&row.asset_id),
            csv_escape(&row.collateral_amount_raw),
            csv_escape(&row.token_amount_raw),
            csv_escape(&row.price_str),
            format_decimal(row.price),
            csv_escape(&row.maker_amount_raw),
            csv_escape(&row.taker_amount_raw),
            csv_escape(&row.maker_direction),
            csv_escape(&row.taker_direction),
            csv_escape(&row.fee_raw),
            csv_escape(&row.collateral_token_address),
            csv_escape(&row.collateral_token_name),
            csv_escape(&row.collateral_token_symbol),
            row.collateral_token_decimals,
            row.collateral_amount,
            row.fee_amount,
            row.usd_exchange_rate,
            row.usd_collateral_amount,
            row.usd_fee_amount,
            row.transaction_index,
            csv_escape(&row.transaction_hash),
            row.log_index,
            csv_escape(&row.block_timestamp),
            row.block_number,
            csv_escape(&row.block_hash),
            csv_escape(&row.unique_id),
            csv_escape(&row.created_at),
            csv_escape(&row.url),
            csv_escape(&row.outcome)
        );
    }
    std::fs::write(output, data)?;
    Ok(())
}

fn write_market_parquet_placeholder(rows: &[DownloadRow], output: &Path) -> CliResult {
    let json_rows: Vec<Value> = rows
        .iter()
        .map(|row| {
            serde_json::json!({
                "condition_id": row.condition_id,
                "question": row.question,
                "slug": row.slug,
                "active": row.active,
                "closed": row.closed,
                "end_date": row.end_date,
            })
        })
        .collect();
    std::fs::write(output, serde_json::to_vec_pretty(&json_rows)?)?;
    Ok(())
}

fn write_trade_parquet_placeholder(rows: &[TradeDownloadRow], output: &Path) -> CliResult {
    let json_rows: Vec<Value> = rows
        .iter()
        .filter_map(|row| serde_json::to_value(row).ok())
        .collect();
    std::fs::write(output, serde_json::to_vec_pretty(&json_rows)?)?;
    Ok(())
}

// ═══════════════════════════════════════════════════════════════════════════
// Utility functions
// ═══════════════════════════════════════════════════════════════════════════

fn rows_from_value(payload: &Value, condition_id: &str) -> Vec<DownloadRow> {
    let items: Vec<&Value> = if let Some(array) = payload.as_array() {
        array.iter().collect()
    } else if payload.is_object() {
        vec![payload]
    } else {
        Vec::new()
    };

    items
        .into_iter()
        .map(|item| {
            let cid = item
                .get("condition_id")
                .or_else(|| item.get("conditionId"))
                .and_then(Value::as_str)
                .unwrap_or(condition_id)
                .to_string();
            let question = item
                .get("question")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let slug = item
                .get("slug")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let active = item.get("active").and_then(Value::as_bool).unwrap_or(false);
            let closed = item.get("closed").and_then(Value::as_bool).unwrap_or(false);
            let end_date = item
                .get("end_date_iso")
                .or_else(|| item.get("endDate"))
                .or_else(|| item.get("end_date"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();

            DownloadRow {
                condition_id: cid,
                question,
                slug,
                active,
                closed,
                end_date,
            }
        })
        .collect()
}

fn first_string(item: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        item.get(*key).and_then(|value| {
            if let Some(s) = value.as_str() {
                Some(s.to_string())
            } else if let Some(n) = value.as_i64() {
                Some(n.to_string())
            } else if let Some(n) = value.as_u64() {
                Some(n.to_string())
            } else {
                value.as_f64().map(|n| n.to_string())
            }
        })
    })
}

/// Normalize market input: accept URL, event/slug path, slug, or condition_id.
fn normalize_market_input(input: &str) -> MarketInput {
    let trimmed = input.trim().trim_end_matches('/');

    // Full URL: https://polymarket.com/event/...
    if let Some(rest) = trimmed
        .strip_prefix("https://polymarket.com/event/")
        .or_else(|| trimmed.strip_prefix("http://polymarket.com/event/"))
    {
        let segments: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
        return match segments.len() {
            0 => MarketInput::Single(rest.to_string()),
            1 => MarketInput::Event(segments[0].to_string()),
            _ => MarketInput::Single(
                segments
                    .last()
                    .expect("segments len >= 2")
                    .to_string(),
            ),
        };
    }

    // Relative path: event/...
    if let Some(rest) = trimmed.strip_prefix("event/") {
        let segments: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
        return match segments.len() {
            0 => MarketInput::Single(rest.to_string()),
            1 => MarketInput::Event(segments[0].to_string()),
            _ => MarketInput::Single(
                segments
                    .last()
                    .expect("segments len >= 2")
                    .to_string(),
            ),
        };
    }

    MarketInput::Single(trimmed.to_string())
}

fn parse_f64(raw: &str) -> f64 {
    raw.parse::<f64>().unwrap_or(0.0)
}

fn format_decimal(value: f64) -> String {
    let mut s = format!("{value:.12}");
    while s.contains('.') && s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    if s.is_empty() {
        "0".to_string()
    } else {
        s
    }
}

fn parse_date_from_timestamp(raw: &str) -> Option<NaiveDate> {
    if let Ok(ts) = raw.parse::<i64>() {
        let dt = if raw.len() >= 13 {
            DateTime::<Utc>::from_timestamp_millis(ts)?
        } else {
            DateTime::<Utc>::from_timestamp(ts, 0)?
        };
        return Some(dt.date_naive());
    }
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|dt| dt.date_naive())
}

fn capitalize_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        None => String::new(),
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
    }
}

fn format_ts(ts: u64) -> String {
    DateTime::<Utc>::from_timestamp(ts as i64, 0)
        .map(|dt| dt.format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_default()
}

fn hex_to_u64(value: &str) -> Option<u64> {
    let value = value.strip_prefix("0x").unwrap_or(value);
    u64::from_str_radix(value, 16).ok()
}

fn csv_escape(s: &str) -> String {
    let escaped = s.replace('"', "\"\"");
    format!("\"{escaped}\"")
}
