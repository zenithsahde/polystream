use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use chrono::{TimeZone, Utc};
use futures::{SinkExt, StreamExt};
use poly_stream_common::types::{MarketTrade, OrderLevel, OrderbookSnapshot, Side};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tracing::{debug, info, warn};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WebSocketSourceConfig {
    pub url: String,
    pub reconnect_delay_ms: u64,
    pub max_reconnect_attempts: usize,
}

impl Default for WebSocketSourceConfig {
    fn default() -> Self {
        Self {
            url: "wss://ws-subscriptions-clob.polymarket.com/ws/market".to_string(),
            reconnect_delay_ms: 5_000,
            max_reconnect_attempts: 10,
        }
    }
}

#[derive(Debug, Clone)]
pub struct WebSocketSource {
    config: WebSocketSourceConfig,
}

#[derive(Debug, Clone)]
pub enum CollectedData {
    Trade(MarketTrade),
    Orderbook(OrderbookSnapshot),
}

#[derive(Debug, Clone, Copy)]
pub enum WebSocketMessage {
    Trade,
    Book,
}

impl WebSocketMessage {
    fn as_channel(self) -> &'static str {
        match self {
            Self::Trade => "trades",
            Self::Book => "book",
        }
    }
}

#[derive(Debug, Serialize)]
struct SubscriptionFrame<'a> {
    #[serde(rename = "type")]
    action: &'a str,
    channel: &'a str,
    market: &'a str,
}

#[derive(Debug, Deserialize)]
struct WsEnvelope {
    #[serde(rename = "type")]
    msg_type: String,
    data: serde_json::Value,
}

#[derive(Debug, Deserialize)]
struct TradePayload {
    price: String,
    size: String,
    side: String,
    timestamp: i64,
    market: String,
    outcome: Option<String>,
}

#[derive(Debug, Deserialize)]
struct BookPayload {
    market: String,
    yes: Option<BookSide>,
    no: Option<BookSide>,
}

#[derive(Debug, Deserialize)]
struct BookSide {
    bids: Vec<(f64, f64)>,
    asks: Vec<(f64, f64)>,
}

impl WebSocketSource {
    pub fn new(config: WebSocketSourceConfig) -> Self {
        Self { config }
    }

    pub async fn run(
        &self,
        markets: Vec<String>,
        output_tx: mpsc::Sender<CollectedData>,
        mut shutdown_rx: watch::Receiver<bool>,
    ) -> Result<()> {
        let mut attempts = 0usize;

        while !*shutdown_rx.borrow() {
            match self
                .run_single_connection(&markets, &output_tx, &mut shutdown_rx)
                .await
            {
                Ok(()) => {
                    if *shutdown_rx.borrow() {
                        info!("collector websocket stopped by shutdown signal");
                        return Ok(());
                    }

                    attempts = 0;
                    warn!("collector websocket disconnected, reconnecting");
                }
                Err(error) => {
                    attempts += 1;
                    warn!(
                        attempt = attempts,
                        max_attempts = self.config.max_reconnect_attempts,
                        "collector websocket connection failed: {error}"
                    );

                    if self.config.max_reconnect_attempts > 0
                        && attempts >= self.config.max_reconnect_attempts
                    {
                        return Err(error).context("max websocket reconnect attempts reached");
                    }
                }
            }

            tokio::time::sleep(Duration::from_millis(self.config.reconnect_delay_ms)).await;
        }

        Ok(())
    }

    async fn run_single_connection(
        &self,
        markets: &[String],
        output_tx: &mpsc::Sender<CollectedData>,
        shutdown_rx: &mut watch::Receiver<bool>,
    ) -> Result<()> {
        let (stream, _) = connect_async(self.config.url.as_str())
            .await
            .context("failed to connect websocket")?;

        info!(markets = markets.len(), "collector websocket connected");

        let (mut write, mut read) = stream.split();

        for market in markets {
            self.send_subscription(&mut write, "subscribe", WebSocketMessage::Trade, market)
                .await?;
            self.send_subscription(&mut write, "subscribe", WebSocketMessage::Book, market)
                .await?;
        }

        loop {
            tokio::select! {
                changed = shutdown_rx.changed() => {
                    if changed.is_ok() && *shutdown_rx.borrow() {
                        for market in markets {
                            let _ = self.send_subscription(&mut write, "unsubscribe", WebSocketMessage::Trade, market).await;
                            let _ = self.send_subscription(&mut write, "unsubscribe", WebSocketMessage::Book, market).await;
                        }

                        return Ok(());
                    }
                }
                message = read.next() => {
                    let message = match message {
                        Some(Ok(message)) => message,
                        Some(Err(error)) => return Err(anyhow!(error)).context("websocket receive error"),
                        None => return Ok(()),
                    };

                    match message {
                        Message::Text(raw) => {
                            let events = self.parse_text_message(&raw)?;
                            for event in events {
                                if output_tx.send(event).await.is_err() {
                                    return Err(anyhow!("collector output channel closed"));
                                }
                            }
                        }
                        Message::Ping(data) => {
                            write.send(Message::Pong(data)).await.context("failed to reply websocket pong")?;
                        }
                        Message::Close(frame) => {
                            debug!(?frame, "collector websocket closed by server");
                            return Ok(());
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    async fn send_subscription<S>(
        &self,
        write: &mut S,
        action: &'static str,
        channel: WebSocketMessage,
        market: &str,
    ) -> Result<()>
    where
        S: SinkExt<Message> + Unpin,
        <S as futures::Sink<Message>>::Error: std::error::Error + Send + Sync + 'static,
    {
        let frame = SubscriptionFrame {
            action,
            channel: channel.as_channel(),
            market,
        };

        let text = serde_json::to_string(&frame).context("failed to serialize subscription")?;
        write
            .send(Message::Text(text.into()))
            .await
            .with_context(|| format!("failed to send websocket {action} for market {market}"))
    }

    fn parse_text_message(&self, text: &str) -> Result<Vec<CollectedData>> {
        let envelope: WsEnvelope =
            serde_json::from_str(text).context("failed to decode ws message")?;

        match envelope.msg_type.as_str() {
            "trade" => {
                let payload: TradePayload = serde_json::from_value(envelope.data)
                    .context("failed to decode trade payload")?;
                let trade = self.trade_payload_to_trade(payload)?;
                Ok(vec![CollectedData::Trade(trade)])
            }
            "book" => {
                let payload: BookPayload = serde_json::from_value(envelope.data)
                    .context("failed to decode book payload")?;
                Ok(self.book_payload_to_snapshots(payload))
            }
            _ => Ok(Vec::new()),
        }
    }

    fn trade_payload_to_trade(&self, payload: TradePayload) -> Result<MarketTrade> {
        let side = parse_side(&payload.side)?;
        let timestamp = parse_timestamp(payload.timestamp);

        let mut trade = MarketTrade::new(
            payload.market,
            payload.outcome.unwrap_or_else(|| "unknown".to_string()),
            payload
                .price
                .parse::<f64>()
                .context("invalid trade price")?,
            payload.size.parse::<f64>().context("invalid trade size")?,
            side,
        );

        trade.timestamp = timestamp;
        Ok(trade)
    }

    fn book_payload_to_snapshots(&self, payload: BookPayload) -> Vec<CollectedData> {
        let mut out = Vec::with_capacity(2);

        if let Some(yes) = payload.yes {
            out.push(CollectedData::Orderbook(OrderbookSnapshot {
                condition_id: payload.market.clone(),
                token_id: "yes".to_string(),
                timestamp: Utc::now(),
                bids: to_levels(yes.bids),
                asks: to_levels(yes.asks),
            }));
        }

        if let Some(no) = payload.no {
            out.push(CollectedData::Orderbook(OrderbookSnapshot {
                condition_id: payload.market,
                token_id: "no".to_string(),
                timestamp: Utc::now(),
                bids: to_levels(no.bids),
                asks: to_levels(no.asks),
            }));
        }

        out
    }
}

impl Default for WebSocketSource {
    fn default() -> Self {
        Self::new(WebSocketSourceConfig::default())
    }
}

fn parse_side(value: &str) -> Result<Side> {
    match value.to_ascii_lowercase().as_str() {
        "buy" => Ok(Side::Buy),
        "sell" => Ok(Side::Sell),
        _ => Err(anyhow!("unsupported trade side: {value}")),
    }
}

fn parse_timestamp(raw: i64) -> chrono::DateTime<Utc> {
    let maybe_ms = if raw >= 1_000_000_000_000 {
        raw
    } else {
        raw * 1_000
    };
    Utc.timestamp_millis_opt(maybe_ms)
        .single()
        .unwrap_or_else(Utc::now)
}

fn to_levels(entries: Vec<(f64, f64)>) -> Vec<OrderLevel> {
    entries
        .into_iter()
        .map(|(price, size)| OrderLevel { price, size })
        .collect()
}
