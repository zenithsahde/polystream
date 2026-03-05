use anyhow::{anyhow, Result};
use tokio::sync::{mpsc, Mutex};

#[derive(Debug, Clone)]
pub enum CollectorTask {
    DiscoverMarkets,
    Subscribe { condition_id: String },
    Unsubscribe { condition_id: String },
    Flush,
}

#[derive(Debug)]
pub struct TaskQueue {
    tx: mpsc::Sender<CollectorTask>,
    rx: Mutex<mpsc::Receiver<CollectorTask>>,
}

impl TaskQueue {
    pub fn new(capacity: usize) -> Self {
        let (tx, rx) = mpsc::channel(capacity);
        Self {
            tx,
            rx: Mutex::new(rx),
        }
    }

    pub fn sender(&self) -> mpsc::Sender<CollectorTask> {
        self.tx.clone()
    }

    pub async fn enqueue(&self, task: CollectorTask) -> Result<()> {
        self.tx
            .send(task)
            .await
            .map_err(|_| anyhow!("task queue closed"))
    }

    pub async fn next(&self) -> Option<CollectorTask> {
        self.rx.lock().await.recv().await
    }
}
