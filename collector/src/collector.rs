use anyhow::Result;
use tokio::{
    sync::{mpsc, watch},
    task::JoinHandle,
};
use tracing::warn;

use crate::{
    discovery::{GammaDiscovery, MarketSelector},
    scheduler::{CollectorTask, TaskQueue},
    sources::{CollectedData, PolymarketApiSource, WebSocketSource, WebSocketSourceConfig},
    CollectorConfig,
};

pub struct Collector {
    config: CollectorConfig,
    websocket: WebSocketSource,
    api: PolymarketApiSource,
    discovery: GammaDiscovery,
    selector: MarketSelector,
    scheduler: TaskQueue,
    output_tx: mpsc::Sender<CollectedData>,
    output_rx: Option<mpsc::Receiver<CollectedData>>,
    shutdown_tx: Option<watch::Sender<bool>>,
    worker: Option<JoinHandle<Result<()>>>,
}

impl Collector {
    pub fn new(config: CollectorConfig) -> Self {
        let (output_tx, output_rx) = mpsc::channel(config.buffer_size);

        Self {
            websocket: WebSocketSource::new(WebSocketSourceConfig {
                url: config.ws.url.clone(),
                reconnect_delay_ms: config.ws.reconnect_delay_ms,
                max_reconnect_attempts: config.ws.max_reconnect_attempts,
            }),
            api: PolymarketApiSource::default(),
            discovery: GammaDiscovery::default(),
            selector: MarketSelector::default(),
            scheduler: TaskQueue::new(config.buffer_size),
            config,
            output_tx,
            output_rx: Some(output_rx),
            shutdown_tx: None,
            worker: None,
        }
    }

    pub fn take_output_receiver(&mut self) -> Option<mpsc::Receiver<CollectedData>> {
        self.output_rx.take()
    }

    pub async fn start(&mut self) -> Result<()> {
        if !self.config.enabled || self.worker.is_some() {
            return Ok(());
        }

        let markets = self.bootstrap_markets().await;
        let websocket = self.websocket.clone();
        let output_tx = self.output_tx.clone();

        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        self.shutdown_tx = Some(shutdown_tx);

        self.worker = Some(tokio::spawn(async move {
            websocket.run(markets, output_tx, shutdown_rx).await
        }));

        Ok(())
    }

    pub async fn stop(&mut self) -> Result<()> {
        if let Some(shutdown_tx) = self.shutdown_tx.take() {
            let _ = shutdown_tx.send(true);
        }

        if let Some(worker) = self.worker.take() {
            worker.await??;
        }

        Ok(())
    }

    pub fn task_sender(&self) -> mpsc::Sender<CollectorTask> {
        self.scheduler.sender()
    }

    pub async fn process_tasks(&self) -> Result<()> {
        while let Some(task) = self.scheduler.next().await {
            match task {
                CollectorTask::DiscoverMarkets => {
                    let _ = self.bootstrap_markets().await;
                }
                CollectorTask::Subscribe { condition_id: _ }
                | CollectorTask::Unsubscribe { condition_id: _ }
                | CollectorTask::Flush => {
                    // Task queue scaffold for Phase 6; concrete dynamic subscription handling
                    // will be implemented in following phases.
                }
            }
        }

        Ok(())
    }

    async fn bootstrap_markets(&self) -> Vec<String> {
        match self.discovery.fetch_active_markets(200).await {
            Ok(markets) => {
                let selected = self.selector.select(markets);
                let ids = self.selector.condition_ids(&selected);
                if !ids.is_empty() {
                    return ids;
                }
                warn!("market discovery returned empty set after selection");
            }
            Err(error) => {
                warn!("gamma discovery failed: {error}");
            }
        }

        match self.api.get_markets(50).await {
            Ok(markets) => markets.into_iter().map(|m| m.condition_id).collect(),
            Err(error) => {
                warn!("api fallback market query failed: {error}");
                Vec::new()
            }
        }
    }
}
