-- Backtest System Database Schema
-- PostgreSQL 17 + TimescaleDB 2.24+

-- ============================================
-- Enable TimescaleDB Extension
-- ============================================
CREATE EXTENSION IF NOT EXISTS timescaledb;

-- ============================================
-- 市场元数据表 (Markets Metadata)
-- ============================================
CREATE TABLE IF NOT EXISTS markets (
    condition_id VARCHAR(66) PRIMARY KEY,  -- Polymarket condition ID (0x...)
    question TEXT,                          -- Market question
    category VARCHAR(50),                   -- crypto, sports, politics, etc.
    outcome_yes_token_id VARCHAR(80),       -- YES token ID (uint256 numeric string)
    outcome_no_token_id VARCHAR(80),        -- NO token ID (uint256 numeric string)
    closed_time TIMESTAMPTZ,                -- Market close time
    collection_started_at TIMESTAMPTZ,      -- When we started collecting data
    collection_ends_at TIMESTAMPTZ,         -- When collection should end
    status VARCHAR(20) DEFAULT 'pending',   -- pending, collecting, completed, expired
    metadata JSONB,                         -- Additional market metadata
    created_at TIMESTAMPTZ DEFAULT NOW(),
    updated_at TIMESTAMPTZ DEFAULT NOW()
);

-- ============================================
-- 采样会话表 (Sampling Sessions)
-- ============================================
CREATE TABLE IF NOT EXISTS sampling_sessions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    started_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    ended_at TIMESTAMPTZ,
    status VARCHAR(20) NOT NULL DEFAULT 'collecting',  -- collecting, completed, failed, cancelled
    config JSONB NOT NULL DEFAULT '{}',                -- { eventTypes: [...], autoApprove: bool, ... }
    summary JSONB DEFAULT NULL,                        -- { marketsCount, snapshotsCount, tradesCount, ... }
    notes TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- ============================================
-- 会话-市场关联表 (Session Markets)
-- ============================================
CREATE TABLE IF NOT EXISTS session_markets (
    id BIGSERIAL PRIMARY KEY,
    session_id UUID NOT NULL REFERENCES sampling_sessions(id) ON DELETE CASCADE,
    condition_id VARCHAR(66) NOT NULL REFERENCES markets(condition_id),
    event_type VARCHAR(50) NOT NULL,                   -- 15m, 1h, 4h, daily, weekly, oi-monthly, oi-yearly
    event_slug VARCHAR(255),                           -- Event slug for grouping sub-markets
    original_metadata JSONB NOT NULL,                  -- Market metadata at collection time
    collection_status VARCHAR(20) NOT NULL DEFAULT 'pending',  -- pending, collecting, completed, failed
    added_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    collection_started_at TIMESTAMPTZ,
    collection_ended_at TIMESTAMPTZ,
    snapshot_count INT DEFAULT 0,
    trade_count INT DEFAULT 0,
    UNIQUE(session_id, condition_id)
);

-- ============================================
-- 订单簿深度表 (Orderbook Levels) - TimescaleDB Hypertable
-- Flattened orderbook for FLOW DATA format
-- ============================================
CREATE TABLE IF NOT EXISTS orderbook_levels (
    timestamp TIMESTAMPTZ NOT NULL,
    session_id VARCHAR(50) NOT NULL,
    condition_id TEXT NOT NULL,
    token_id TEXT NOT NULL,               -- YES/NO token (each has separate orderbook)
    event_slug VARCHAR(255),
    event_type VARCHAR(50),
    price NUMERIC NOT NULL,
    type CHAR(1),                         -- 'i' (initial/snapshot), 'u' (update)
    delta_share NUMERIC,                  -- Change in share at this price level
    share NUMERIC,                        -- Total share at this price level
    side VARCHAR(10)                      -- 'bid' or 'ask'
);

-- Convert to TimescaleDB hypertable
SELECT create_hypertable('orderbook_levels', 'timestamp', if_not_exists => TRUE);

-- ============================================
-- 市场快照价格表 (Market Snapshots) - TimescaleDB Hypertable
-- One row per snapshot, stores price data not in orderbook_levels
-- ============================================
CREATE TABLE IF NOT EXISTS market_snapshots (
    timestamp TIMESTAMPTZ NOT NULL,
    session_id VARCHAR(50) NOT NULL,
    condition_id TEXT NOT NULL,
    event_slug VARCHAR(255),
    event_type VARCHAR(50),
    btc_price NUMERIC,              -- BTC price at snapshot time (Chainlink oracle)
    price_up NUMERIC,               -- UP token mid-market price
    price_down NUMERIC              -- DOWN token mid-market price
);

-- Convert to TimescaleDB hypertable
SELECT create_hypertable('market_snapshots', 'timestamp', if_not_exists => TRUE);

-- ============================================
-- 成交记录表 (Trades) - TimescaleDB Hypertable
-- ============================================
CREATE TABLE IF NOT EXISTS trades_v2 (
    timestamp TIMESTAMPTZ NOT NULL,
    session_id VARCHAR(50),
    condition_id TEXT NOT NULL,
    token_id TEXT NOT NULL,
    event_slug VARCHAR(255),
    event_type VARCHAR(50),
    price NUMERIC NOT NULL,
    size NUMERIC NOT NULL,
    side VARCHAR(10),                     -- 'buy' or 'sell' (maker's action)
    taker_side VARCHAR(10),               -- 'buy' or 'sell' (taker's action)
    tx_hash TEXT,
    maker_address TEXT,
    taker_address TEXT
);

-- Convert to TimescaleDB hypertable
SELECT create_hypertable('trades_v2', 'timestamp', if_not_exists => TRUE);

-- ============================================
-- 回测结果表 (Backtest Results)
-- ============================================
CREATE TABLE IF NOT EXISTS backtest_results (
    id BIGSERIAL PRIMARY KEY,
    backtest_id UUID NOT NULL UNIQUE DEFAULT gen_random_uuid(),
    condition_id VARCHAR(66) NOT NULL REFERENCES markets(condition_id),
    strategy_name VARCHAR(100) NOT NULL,
    strategy_config JSONB NOT NULL,

    start_time TIMESTAMPTZ NOT NULL,
    end_time TIMESTAMPTZ NOT NULL,

    sharpe_ratio DECIMAL(10, 4),
    max_drawdown DECIMAL(10, 4),
    apr DECIMAL(10, 4),
    win_rate DECIMAL(10, 4),
    profit_factor DECIMAL(10, 4),
    total_trades INTEGER,
    total_pnl DECIMAL(18, 8),

    pnl_curve JSONB,
    trade_log JSONB,

    status VARCHAR(20) DEFAULT 'running',
    error_message TEXT,

    created_at TIMESTAMPTZ DEFAULT NOW(),
    completed_at TIMESTAMPTZ
);

-- ============================================
-- 索引 (Indexes)
-- ============================================

-- Markets indexes
CREATE INDEX IF NOT EXISTS idx_markets_status ON markets(status);
CREATE INDEX IF NOT EXISTS idx_markets_category ON markets(category);

-- Sampling sessions indexes
CREATE INDEX IF NOT EXISTS idx_sampling_sessions_status ON sampling_sessions(status);
CREATE INDEX IF NOT EXISTS idx_sampling_sessions_started_at ON sampling_sessions(started_at DESC);

-- Session markets indexes
CREATE INDEX IF NOT EXISTS idx_session_markets_session ON session_markets(session_id);
CREATE INDEX IF NOT EXISTS idx_session_markets_condition ON session_markets(condition_id);
CREATE INDEX IF NOT EXISTS idx_session_markets_event_type ON session_markets(event_type);
CREATE INDEX IF NOT EXISTS idx_session_markets_event_slug ON session_markets(event_slug);

-- Orderbook levels indexes (for DuckDB predicate pushdown)
CREATE INDEX IF NOT EXISTS idx_orderbook_levels_condition ON orderbook_levels (condition_id, timestamp DESC);
CREATE INDEX IF NOT EXISTS idx_orderbook_levels_session ON orderbook_levels (session_id, timestamp DESC);
CREATE INDEX IF NOT EXISTS idx_orderbook_levels_event ON orderbook_levels (event_slug, timestamp DESC);
CREATE INDEX IF NOT EXISTS idx_orderbook_levels_backtest ON orderbook_levels (session_id, event_type, timestamp DESC);

-- Market snapshots indexes
CREATE INDEX IF NOT EXISTS idx_market_snapshots_condition ON market_snapshots (condition_id, timestamp DESC);
CREATE INDEX IF NOT EXISTS idx_market_snapshots_session ON market_snapshots (session_id, timestamp DESC);
CREATE INDEX IF NOT EXISTS idx_market_snapshots_event ON market_snapshots (event_slug, timestamp DESC);

-- Trades indexes
CREATE INDEX IF NOT EXISTS idx_trades_v2_condition ON trades_v2 (condition_id, timestamp DESC);
CREATE INDEX IF NOT EXISTS idx_trades_v2_session ON trades_v2 (session_id, timestamp DESC);
CREATE INDEX IF NOT EXISTS idx_trades_v2_maker ON trades_v2 (maker_address, timestamp DESC);
CREATE INDEX IF NOT EXISTS idx_trades_v2_taker ON trades_v2 (taker_address, timestamp DESC);

-- Backtest results indexes
CREATE INDEX IF NOT EXISTS idx_backtest_condition ON backtest_results(condition_id);
CREATE INDEX IF NOT EXISTS idx_backtest_strategy ON backtest_results(strategy_name);
CREATE INDEX IF NOT EXISTS idx_backtest_created ON backtest_results(created_at DESC);

-- ============================================
-- 触发器: 自动更新 updated_at
-- ============================================
CREATE OR REPLACE FUNCTION update_updated_at_column()
RETURNS TRIGGER AS $$
BEGIN
    NEW.updated_at = NOW();
    RETURN NEW;
END;
$$ language 'plpgsql';

DROP TRIGGER IF EXISTS update_markets_updated_at ON markets;
CREATE TRIGGER update_markets_updated_at
    BEFORE UPDATE ON markets
    FOR EACH ROW
    EXECUTE FUNCTION update_updated_at_column();

DROP TRIGGER IF EXISTS update_sampling_sessions_updated_at ON sampling_sessions;
CREATE TRIGGER update_sampling_sessions_updated_at
    BEFORE UPDATE ON sampling_sessions
    FOR EACH ROW
    EXECUTE FUNCTION update_updated_at_column();

-- ============================================
-- DuckDB Export Views (Flat, No Joins Needed)
-- ============================================
CREATE OR REPLACE VIEW view_orderbook_export AS
SELECT
    (EXTRACT(EPOCH FROM timestamp) * 1000)::BIGINT as timestamp_ms,
    timestamp as timestamp_tz,
    session_id,
    condition_id,
    token_id,
    event_slug,
    event_type,
    price,
    type,
    delta_share,
    share,
    side
FROM orderbook_levels;

CREATE OR REPLACE VIEW view_trades_export AS
SELECT
    (EXTRACT(EPOCH FROM timestamp) * 1000)::BIGINT as timestamp_ms,
    timestamp as timestamp_tz,
    session_id,
    condition_id,
    token_id,
    event_slug,
    event_type,
    price,
    size,
    side,
    taker_side,
    tx_hash,
    maker_address,
    taker_address
FROM trades_v2;

-- ============================================
-- TimescaleDB Continuous Aggregates (15-min slices)
-- ============================================
CREATE MATERIALIZED VIEW IF NOT EXISTS orderbook_15min_summary
WITH (timescaledb.continuous) AS
SELECT
    time_bucket('15 minutes', timestamp) AS bucket,
    session_id,
    event_slug,
    event_type,
    condition_id,
    token_id,
    MAX(price) FILTER (WHERE side = 'bid') as best_bid,
    MIN(price) FILTER (WHERE side = 'ask') as best_ask,
    SUM(share) FILTER (WHERE side = 'bid') as total_bid_depth,
    SUM(share) FILTER (WHERE side = 'ask') as total_ask_depth,
    COUNT(*) as level_count
FROM orderbook_levels
WHERE type = 'i'
GROUP BY bucket, session_id, event_slug, event_type, condition_id, token_id
WITH NO DATA;

CREATE MATERIALIZED VIEW IF NOT EXISTS trades_15min_summary
WITH (timescaledb.continuous) AS
SELECT
    time_bucket('15 minutes', timestamp) AS bucket,
    session_id,
    event_slug,
    event_type,
    condition_id,
    token_id,
    COUNT(*) as trade_count,
    SUM(size) as total_volume,
    SUM(price * size) / NULLIF(SUM(size), 0) as vwap,
    MIN(price) as low,
    MAX(price) as high
FROM trades_v2
GROUP BY bucket, session_id, event_slug, event_type, condition_id, token_id
WITH NO DATA;

-- ============================================
-- TimescaleDB Compression Policies
-- ============================================
ALTER TABLE orderbook_levels SET (
    timescaledb.compress,
    timescaledb.compress_segmentby = 'session_id, condition_id, token_id',
    timescaledb.compress_orderby = 'timestamp DESC'
);

ALTER TABLE trades_v2 SET (
    timescaledb.compress,
    timescaledb.compress_segmentby = 'session_id, condition_id',
    timescaledb.compress_orderby = 'timestamp DESC'
);

ALTER TABLE market_snapshots SET (
    timescaledb.compress,
    timescaledb.compress_segmentby = 'session_id, condition_id',
    timescaledb.compress_orderby = 'timestamp DESC'
);

-- Compress chunks older than 1 hour (markets are 5m/15m, data becomes read-only quickly)
-- schedule_interval: check every 30 minutes
SELECT add_compression_policy('orderbook_levels', INTERVAL '1 hour', schedule_interval => INTERVAL '30 minutes', if_not_exists => TRUE);
SELECT add_compression_policy('trades_v2', INTERVAL '1 hour', schedule_interval => INTERVAL '30 minutes', if_not_exists => TRUE);
SELECT add_compression_policy('market_snapshots', INTERVAL '1 hour', schedule_interval => INTERVAL '30 minutes', if_not_exists => TRUE);

-- ============================================
-- TimescaleDB Continuous Aggregate Refresh Policies
-- ============================================
SELECT add_continuous_aggregate_policy('orderbook_15min_summary',
    start_offset => INTERVAL '1 day',
    end_offset => INTERVAL '15 minutes',
    schedule_interval => INTERVAL '1 hour',
    if_not_exists => TRUE);

SELECT add_continuous_aggregate_policy('trades_15min_summary',
    start_offset => INTERVAL '1 day',
    end_offset => INTERVAL '15 minutes',
    schedule_interval => INTERVAL '1 hour',
    if_not_exists => TRUE);

-- ============================================
-- Binance 1s OHLCV (aggregated from aggTrades)
-- Used for Safe Zone Breakout detection
-- ============================================
CREATE TABLE IF NOT EXISTS binance_ohlcv_1s (
  symbol VARCHAR NOT NULL,
  timestamp TIMESTAMPTZ NOT NULL,
  open DECIMAL NOT NULL,
  high DECIMAL NOT NULL,
  low DECIMAL NOT NULL,
  close DECIMAL NOT NULL,
  volume DECIMAL NOT NULL,
  trade_count INTEGER NOT NULL,
  PRIMARY KEY (symbol, timestamp)
);

CREATE INDEX IF NOT EXISTS idx_binance_ohlcv_1s_time ON binance_ohlcv_1s(timestamp);
