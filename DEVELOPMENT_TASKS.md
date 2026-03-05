# PolyStream 开发任务清单

## 项目状态: Phase 8 已完成 ✅

### ✅ 已完成 (2026-03-04)

#### Phase 1.2: 完善 common 模块
- [x] 完善 `common/src/types/mod.rs` - 添加更多类型定义
- [x] 创建 `common/src/utils/mod.rs` - 工具函数
- [x] 创建各模块基本入口文件 (cli, collector, ai, skills, storage)
- [x] `cargo build --workspace` 成功

#### Phase 1.3: CLI 基础框架
- [x] `cli/src/main.rs` - CLI 入口 (使用 clap)
- [x] `cli/src/lib.rs` - CLI 库入口
- [x] `cli/src/commands/mod.rs` - 命令模块
- [x] 实现基础命令结构 (listen, download, subscribe, status, config, shell, doctor)
- [x] 添加 `cli/src/config.rs` - 配置加载
- [x] 添加 `cli/src/error.rs` - CLI 错误处理
- [x] 添加 `cli/src/output.rs` - 输出工具
- [x] `poly-stream --help` 可执行
- [x] `poly-stream version` 输出版本

#### Phase 2: 首次启动引导 (Init Wizard)
- [x] `poly-stream init` - 7步配置向导
- [x] `poly-stream init --skip` - 生成默认配置
- [x] `poly-stream init --reset` - 重置配置
- [x] `poly-stream init --preset standard` - 使用预设配置
- [x] 配置文件生成 (`~/.config/poly-stream/config.toml`)
- [x] `poly-stream doctor` - 健康检查
- [x] `poly-stream config show` - 显示配置

#### Phase 3: CLI 核心命令
- [x] `listen` - 监听实时数据流 (--market, --all, --format)
- [x] `download` - 下载历史数据 (--market, --start, --end, --output, --format)
- [x] `subscribe` - 管理订阅 (--add, --remove, --list, --wallet)
- [x] `status` - 查看运行时状态 (--verbose)
- [x] `export` - 导出数据 (--format, --output, --market)
- [x] `import` - 导入数据
- [x] `shell` - 交互式 Shell (/help, /status, /subs, /quit)

#### Phase 4: AI 集成模块
- [x] `ai` crate 创建 (ai/src/lib.rs)
- [x] AI 提供商实现 (anthropic, openai, deepseek, ollama)
- [x] 配置加载 (ai/src/config.rs)
- [x] Prompt 工程 (ai/src/prompt.rs)
- [x] 命令执行器 (ai/src/executor.rs)
- [x] `poly-stream ai` 命令 (--prompt, --provider, --model, --execute)

#### Phase 5: Skill 系统
- [x] `skills` crate 创建
- [x] Skill 注册表 (skills/src/registry.rs)
- [x] Skill 加载器 (skills/src/loader.rs)
- [x] Skill 运行时 (skills/src/runtime.rs)
- [x] 内置 Skills (market-analyzer, trade-monitor, data-export)
- [x] `poly-stream skills` 命令 (list, install, uninstall, run, info)
- [x] Shell 集成 (/analyze 等触发器)

#### Phase 6: 数据收集器
- [x] `collector` crate 创建
- [x] WebSocket 数据源 (collector/src/sources/websocket.rs)
- [x] HTTP API 数据源 (collector/src/sources/api.rs)
- [x] 市场发现 (collector/src/discovery/gamma.rs, selector.rs)
- [x] 调度器 (collector/src/scheduler/queue.rs)
- [x] 收集器核心逻辑 (collector/src/collector.rs)
- [x] 配置接入 (buffer_size, flush_interval, ws.url 等)

#### Phase 7: 存储层
- [x] `storage` crate 创建
- [x] PostgreSQL 客户端 (storage/src/postgres/client.rs, trades.rs, orderbook.rs)
- [x] DuckDB 客户端 (storage/src/duckdb/client.rs)
- [x] Parquet/CSV 导出 (storage/src/parquet/exporter.rs)
- [x] 数据库 Schema (storage/schema.sql)
- [x] 配置接入 (type, host, port, database 等)

#### Phase 7.5: OrderFilled 完整数据下载 (38字段)
- [x] `OrderFilledTrade` 数据模型 (common/src/types/mod.rs) - 38字段
- [x] GoldSky Subgraph 完整查询 (orderHash, fee, makerAssetId, takerAssetId)
- [x] Gamma API 精确 conditionId 过滤 + slug fallback
- [x] Gamma API outcomes 字段正确映射 (Up/Down/Yes/No)
- [x] Polygon RPC 区块信息 (block_number, log_index, block_timestamp)
- [x] 方向计算: makerAssetId="0" → maker=BUY (付USDC)
- [x] 价格计算: price = collateral_amount_raw / token_amount_raw
- [x] `--token` 参数: 直接指定 clobTokenId, 跳过 Gamma
- [x] `--skip-rpc` 参数: 跳过 RPC 调用, block 字段留空
- [x] RPC graceful fallback: 失败不中断下载
- [x] RPC 进度打印: 每 200 条 receipt 打印一次
- [x] 清理废弃代码: 0 个 dead_code 警告
- [x] 38列 CSV 输出验证通过 (测试: 27,942行)

#### Phase 8: 测试与集成
- [x] `cargo build --workspace` 成功 (0 warnings)
- [x] `cargo test` 可运行 (7 tests passed)
- [x] `.gitignore` 配置正确
- [x] 配置文件示例 (config.example.toml, .env.example)
- [x] 基础单元测试 (common, CLI config)

---

## 项目完成 ✅
├── error.rs
├── commands/
│   ├── mod.rs
│   ├── listen.rs
│   ├── download.rs
│   ├── subscribe.rs
│   ├── status.rs
│   ├── config_cmd.rs
│   ├── shell.rs
│   └── doctor.rs
└── output.rs
```

**验收标准**:
- [ ] `poly-stream --help` 可执行
- [ ] `poly-stream version` 输出版本
- [ ] 基础命令框架搭建完成

---

### Phase 2: 首次启动引导 (Init Wizard)

**任务**:
实现 `poly-stream init` 命令，包含 7 步配置向导：

1. 数据库配置 (TimescaleDB/PostgreSQL/DuckDB)
2. Polygon RPC 配置
3. 数据收集配置 (市场发现、钱包监听)
4. 存储配置 (压缩、备份)
5. AI 配置 (可选)
6. 监控与告警配置 (可选)
7. 守护进程配置

**命令**:
```bash
poly-stream init              # 启动配置向导
poly-stream init --skip       # 跳过，使用默认配置
poly-stream init --reset      # 重置配置
poly-stream init --preset standard  # 使用预设配置
```

**验收标准**:
- [ ] 交互式配置向导可执行
- [ ] 配置文件正确生成 (~/.config/poly-stream/config.toml)
- [ ] `poly-stream doctor` 可检查系统健康
- [ ] `poly-stream config show` 可显示配置

---

### Phase 3: CLI 核心命令

**命令列表**:

| 命令 | 简写 | 说明 | 优先级 |
|------|------|------|--------|
| `listen` | `l` | 监听实时数据流 | P0 |
| `download` | `dl` | 下载历史数据 | P0 |
| `subscribe` | `sub` | 管理订阅 | P0 |
| `export` | `exp` | 导出数据 (Parquet/CSV) | P1 |
| `import` | `imp` | 导入数据 | P1 |
| `status` | `st` | 查看状态 | P0 |
| `config` | `cfg` | 配置管理 | P0 |
| `doctor` | `doc` | 健康检查 | P1 |
| `metrics` | `met` | 指标监控 | P2 |
| `daemon` | `d` | 守护进程 | P2 |
| `shell` | `sh` | 交互式 Shell | P1 |
| `ai` | | AI 交互模式 | P2 |
| `skills` | | Skill 管理 | P2 |

**验收标准**:
- [ ] 所有 P0 命令可用
- [ ] Shell 中 `/` 快捷命令可用
- [ ] 输出格式支持 (table/json/csv)

---

### Phase 4: AI 集成模块

**任务**:
1. 创建 `ai/src/lib.rs` - AI 模块入口
2. 实现 AI 提供商:
   - `ai/src/providers/anthropic.rs` - Anthropic Claude
   - `ai/src/providers/openai.rs` - OpenAI GPT
   - `ai/src/providers/deepseek.rs` - DeepSeek
   - `ai/src/providers/ollama.rs` - Ollama (本地)
3. 实现 `ai/src/prompt.rs` - Prompt 工程
4. 实现 `ai/src/executor.rs` - 命令执行器

**配置文件** (`ai.toml`):
```toml
[providers.anthropic]
enabled = true
api_key = "${ANTHROPIC_API_KEY}"
default_model = "claude-sonnet-4-20250514"

[providers.openai]
enabled = false
api_key = "${OPENAI_API_KEY}"
default_model = "gpt-4o"

[default]
provider = "anthropic"
temperature = 0.7
max_tokens = 4096
```

**验收标准**:
- [ ] `poly-stream ai` 命令可执行
- [ ] 支持多模型切换
- [ ] 自然语言转换为 CLI 命令

---

### Phase 5: Skill 系统

**任务**:
1. 创建 `skills/src/lib.rs` - Skill 模块入口
2. 实现 `skills/src/registry.rs` - Skill 注册表
3. 实现 `skills/src/loader.rs` - Skill 加载器
4. 实现 `skills/src/runtime.rs` - Skill 运行时
5. 实现内置 Skills:
   - `skills/src/builtins/market_analyzer.rs`
   - `skills/src/builtins/trade_monitor.rs`
   - `skills/src/builtins/data_export.rs`

**Skill 定义** (YAML):
```yaml
# skills/market-analyzer.yaml
name: market-analyzer
description: 市场数据分析工具
version: 1.0.0

triggers:
  - /analyze
  - /ma

actions:
  volume:
    description: 分析成交量
    params:
      - market: 市场ID
      - period: 时间周期
```

**验收标准**:
- [ ] `poly-stream skills list` 可用
- [ ] Skill 安装/卸载功能
- [ ] 内置 Skills 可用

---

### Phase 6: 数据收集器

**任务**:
1. 创建 `collector/src/lib.rs` - 收集器模块入口
2. 实现数据源:
   - `collector/src/sources/websocket.rs` - WebSocket 数据源
   - `collector/src/sources/api.rs` - HTTP API 数据源
   - `collector/src/sources/blockchain.rs` - 区块链数据
3. 实现市场发现:
   - `collector/src/discovery/gamma.rs` - Gamma API 封装
   - `collector/src/discovery/selector.rs` - 市场选择器
4. 实现调度器:
   - `collector/src/scheduler/mod.rs` - 调度器
   - `collector/src/scheduler/queue.rs` - 任务队列

**验收标准**:
- [ ] WebSocket 连接成功
- [ ] 市场发现 (Tag 级别) 工作正常
- [ ] 数据收集可写入存储

---

### Phase 7: 存储层

**任务**:
1. 创建 `storage/src/lib.rs` - 存储模块入口
2. 实现 TimescaleDB 客户端:
   - `storage/src/timescale/client.rs`
   - `storage/src/timescale/trades.rs`
   - `storage/src/timescale/orderbook.rs`
3. 实现 DuckDB 客户端:
   - `storage/src/duckdb/client.rs`
4. 实现 Parquet 导出:
   - `storage/src/parquet/exporter.rs`
5. 创建 `storage/schema.sql` - 数据库 schema

**Schema 参考** (复用 backtest):
```sql
-- trades (Hypertable)
CREATE TABLE trades (
    timestamp TIMESTAMPTZ NOT NULL,
    condition_id TEXT NOT NULL,
    token_id TEXT NOT NULL,
    price NUMERIC NOT NULL,
    size NUMERIC NOT NULL,
    side VARCHAR(10),
    taker_side VARCHAR(10),
    tx_hash TEXT,
    maker_address TEXT,
    taker_address TEXT
);
SELECT create_hypertable('trades', 'timestamp');
```

**验收标准**:
- [ ] TimescaleDB 连接成功
- [ ] 数据写入正常
- [ ] Parquet 导出正常

---

### Phase 8: 测试与集成

**任务**:
1. 单元测试 (>80% 覆盖率)
2. 集成测试
3. 端到端测试
4. 性能测试
5. 文档完善
6. 版本发布 (v0.1.0)

---

## 项目信息

- **项目路径**: `/Users/bubblefile/polydata/poly-stream/`
- **设计文档**: `/Users/bubblefile/polydata/POLYSTREAM_DESIGN.md`
- **技术栈**: Rust + Python
- **参考项目**:
  - polymarket-cli (Rust CLI 架构)
  - poly-trade-scan (Python 区块链解码)
  - backtest (TimescaleDB schema)

---

## 下一步行动

1. 确保 Codex MCP 连接成功
2. 执行 `cargo build --workspace` 验证基础结构
3. 继续 Phase 1.2: 完善 common 模块
