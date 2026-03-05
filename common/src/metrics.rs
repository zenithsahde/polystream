//! PolyStream Metrics

use metrics_exporter_prometheus::PrometheusBuilder;
use std::net::SocketAddr;

pub struct MetricsConfig {
    pub enabled: bool,
    pub prometheus_enabled: bool,
    pub prometheus_port: u16,
}

impl Default for MetricsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            prometheus_enabled: false,
            prometheus_port: 9090,
        }
    }
}

pub fn init_metrics(config: &MetricsConfig) -> Result<(), String> {
    if !config.enabled {
        return Ok(());
    }

    if config.prometheus_enabled {
        let addr: SocketAddr = ([0, 0, 0, 0], config.prometheus_port).into();
        PrometheusBuilder::new()
            .with_http_listener(addr)
            .install()
            .map_err(|e| format!("Failed to install Prometheus metrics: {}", e))?;
    }
    Ok(())
}

/// Start a standalone metrics HTTP server on the given port.
/// Exposes `/metrics` endpoint for Prometheus scraping.
/// This spawns a background tokio task and returns immediately.
pub fn start_metrics_server(port: u16) -> Result<(), String> {
    let config = MetricsConfig {
        enabled: true,
        prometheus_enabled: true,
        prometheus_port: port,
    };
    init_metrics(&config)
}

// Helper macros for recording metrics
#[macro_export]
macro_rules! increment_counter {
    ($name:expr) => {
        metrics::counter!($name).increment(1);
    };
    ($name:expr, $($key:expr => $value:expr),+) => {
        metrics::counter!($name, $($key => $value),+).increment(1);
    };
}

#[macro_export]
macro_rules! record_gauge {
    ($name:expr, $value:expr) => {
        metrics::gauge!($name).set($value as f64);
    };
}

#[macro_export]
macro_rules! record_histogram {
    ($name:expr, $value:expr) => {
        metrics::histogram!($name).record($value);
    };
}
