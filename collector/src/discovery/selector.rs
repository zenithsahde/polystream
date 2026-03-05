use poly_stream_common::types::Market;

#[derive(Debug, Clone)]
pub struct MarketSelector {
    config: MarketSelectorConfig,
}

#[derive(Debug, Clone, Default)]
pub struct MarketSelectorConfig {
    pub min_liquidity: Option<f64>,
    pub min_volume_24hr: Option<f64>,
    pub categories: Vec<String>,
    pub limit: Option<usize>,
}

impl MarketSelector {
    pub fn new(config: MarketSelectorConfig) -> Self {
        Self { config }
    }

    pub fn select(&self, markets: Vec<Market>) -> Vec<Market> {
        let mut selected: Vec<Market> = markets
            .into_iter()
            .filter(|m| m.active && !m.closed)
            .filter(|m| {
                self.config
                    .min_liquidity
                    .is_none_or(|min| m.liquidity.unwrap_or(0.0) >= min)
            })
            .filter(|m| {
                self.config
                    .min_volume_24hr
                    .is_none_or(|min| m.volume_24hr.unwrap_or(0.0) >= min)
            })
            .filter(|m| {
                self.config.categories.is_empty()
                    || m.category
                        .as_ref()
                        .is_some_and(|c| self.config.categories.iter().any(|v| v == c))
            })
            .collect();

        selected.sort_by(|a, b| {
            b.liquidity
                .unwrap_or_default()
                .total_cmp(&a.liquidity.unwrap_or_default())
        });

        if let Some(limit) = self.config.limit {
            selected.truncate(limit);
        }

        selected
    }

    pub fn condition_ids(&self, markets: &[Market]) -> Vec<String> {
        markets.iter().map(|m| m.condition_id.clone()).collect()
    }
}

impl Default for MarketSelector {
    fn default() -> Self {
        Self::new(MarketSelectorConfig::default())
    }
}
