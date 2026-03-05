# PolyStream

Polymarket 预测市场数据采集 CLI 工具。支持实时监听、历史下载、链上交易解析、AI 交互和技能系统。

## 安装

**前置条件**: Rust stable + Cargo

```bash
# 编译
cargo build --release

# 安装到系统
cargo install --path cli --force
```

安装后命令名为 `polystream`（带别名 `poly-stream`）。

## 快速开始

```bash
polystream init          # 首次初始化配置
polystream doctor        # 环境诊断
polystream status        # 查看运行状态
```

---

## 命令参考

### download — 下载历史数据

核心功能。支持三种模式：市场数据、链上交易、钱包交易。`--start` 和 `--end` 可选，默认下载全部历史至今。

数据来源：GoldSky Subgraph + **RPC gap-fill**（自动补查 subgraph 未索引的最新区块）。

```bash
# 下载市场基本信息
polystream download \
  --market <CONDITION_ID_OR_URL> \
  --output market.csv

# 下载链上交易记录（OrderFilled 事件，38字段）
polystream download \
  --market <CONDITION_ID_OR_URL> \
  --trades --subgraph \
  --output trades.csv

# 下载某个钱包的所有交易
polystream download \
  --wallet 0xYourAddress \
  --trades --subgraph \
  --output wallet_trades.csv

# 下载某个钱包在指定市场上的交易
polystream download \
  --wallet 0xYourAddress \
  --market "https://polymarket.com/event/some-event/some-market" \
  --trades --subgraph \
  --output filtered.csv

# 指定日期范围（可选）
polystream download \
  --market <CONDITION_ID_OR_URL> \
  --trades --subgraph \
  --start 2026-01-01 --end 2026-03-01 \
  --output trades.csv
```

**`--market` 支持的格式**:
- Condition ID: `0xa6d87b0d69b4d...`
- 市场 slug: `highest-temperature-in-ankara-on-march-5-2026-11c`
- 完整 URL: `https://polymarket.com/event/event-slug/market-slug`

**参数说明**:

| 参数 | 说明 |
|------|------|
| `--market` | 市场标识（condition ID / slug / URL） |
| `--wallet` | 钱包地址（可与 `--market` 组合使用） |
| `--trades` | 下载链上 OrderFilled 交易记录 |
| `--subgraph` | 使用 GoldSky Subgraph 获取完整历史（需配合 `--trades`） |
| `--start` | 起始日期 YYYY-MM-DD（可选，默认 2020-01-01） |
| `--end` | 结束日期 YYYY-MM-DD（可选，默认今天） |
| `--output` | 输出文件路径 |
| `--format` | 输出格式：`csv`（默认）/ `parquet` |
| `--skip-rpc` | 跳过 Polygon RPC 调用（block_hash/block_number 将为空，速度更快） |
| `--token` | 直接指定 CLOB token ID（跳过市场查找） |
| `--all` | 下载事件下所有子市场（跳过交互选择） |
| `--decode` | 通过 Python 解码交易输入（需要 `eth_abi`） |

**输出字段**（`--trades --subgraph` 模式，38列）:

```
event_name, project, protocol, exchange_type, condition_id, market_address,
order_hash, maker, taker, asset_id, collateral_amount_raw, token_amount_raw,
price_str, price, maker_amount_raw, taker_amount_raw, maker_direction,
taker_direction, fee_raw, collateral_token_address, collateral_token_name,
collateral_token_symbol, collateral_token_decimals, collateral_amount,
fee_amount, usd_exchange_rate, usd_collateral_amount, usd_fee_amount,
transaction_index, transaction_hash, log_index, block_timestamp, block_number,
block_hash, unique_id, created_at, url, outcome
```

### listen — 实时监听

通过 WebSocket 实时接收市场交易和订单簿变动。

```bash
polystream listen --market 0x123abc              # 监听单个市场
polystream listen --market 0x123abc --format json # JSON 格式输出
polystream listen --all                          # 监听所有市场
polystream listen --all --output stream.csv      # 同时写入 CSV 文件
```

### subscribe — 订阅管理

管理本地市场/钱包订阅列表（用于 daemon 持续采集）。

```bash
polystream subscribe --list                      # 列出所有订阅
polystream subscribe --add 0x123abc              # 添加市场订阅
polystream subscribe --remove 0x123abc           # 移除市场订阅
polystream subscribe --add 0xWallet --wallet _   # 添加钱包订阅
```

### export — 快速导出

`download` 的简化版，自动使用全时间范围。

```bash
polystream export --market 0x123abc --output data.csv
polystream export --market 0x123abc --format parquet --output data.parquet
```

### import — 导入数据

将 CSV 文件导入到数据库或标准输出。

```bash
polystream import --input trades.csv                     # 输出到 stdout
polystream import --input trades.csv --target postgres    # 导入 PostgreSQL
polystream import --input trades.csv --dry-run            # 仅验证不导入
```

### ai — AI 助手

内置 AI 交互模式，支持多种模型提供商。

```bash
polystream ai                                    # 进入交互模式
polystream ai --prompt "分析 BTC 预测市场趋势"      # 一次性提问
polystream ai --provider anthropic --model claude-sonnet-4-20250514  # 指定模型
polystream ai --prompt "生成下载命令" --execute     # 执行 AI 生成的命令
```

### shell — 交互式命令行

内置交互 Shell，支持快捷命令和技能触发。

```bash
polystream shell
# Shell 内可用命令:
#   /status          查看状态
#   /subs            列出订阅
#   /sub add <id>    添加订阅
#   /sub rm <id>     移除订阅
#   /help            帮助
#   /exit            退出
```

### daemon — 后台守护进程

```bash
polystream daemon start     # 启动后台采集进程
polystream daemon stop      # 停止守护进程
polystream daemon status    # 查看进程状态
polystream daemon logs      # 查看日志（默认最后 50 行）
polystream daemon logs --tail 100
```

### doctor — 环境诊断

```bash
polystream doctor           # 检查配置、网络、数据库连接
polystream doctor --fix     # 自动修复（如缺少配置则自动初始化）
```

### monitor — 监控面板

```bash
polystream monitor          # 单次快照
polystream monitor --watch  # 每 5 秒刷新
```

### config — 配置管理

```bash
polystream config show      # 显示当前配置
```

### init — 初始化

```bash
polystream init             # 交互式向导
polystream init --skip      # 使用默认配置
polystream init --reset     # 重置配置
```

### skills — 技能系统

```bash
polystream skills list                    # 列出已安装技能
polystream skills install market_analyzer # 安装内置技能
polystream skills run market_analyzer analyze --param market=0x123
polystream skills info market_analyzer    # 查看技能详情
polystream skills uninstall market_analyzer
```

---

## 配置

### CLI 配置

路径: `~/Library/Application Support/poly-stream/config.toml` (macOS)

通过 `polystream init` 生成，包含数据库、Polygon RPC、订阅等配置。

### AI 配置

路径: `~/Library/Application Support/poly-stream/ai.toml`

```toml
[ai]
enabled = true
default_provider = "anthropic"

[ai.providers.anthropic]
api_key = "your-api-key"
default_model = "claude-sonnet-4-20250514"
url = "https://api.anthropic.com"       # 可选，自定义 API 端点

[ai.providers.openai]
api_key = "your-api-key"
default_model = "gpt-4o"
url = "https://api.openai.com/v1"       # 可选，兼容 OpenAI 协议的第三方服务

[ai.default]
temperature = 0.7
max_tokens = 4096
```

支持环境变量: `api_key = "${ANTHROPIC_API_KEY}"`

---

## 命令别名

| 命令 | 别名 |
|------|------|
| `listen` | `l` |
| `download` | `dl` |
| `subscribe` | `sub` |
| `export` | `exp` |
| `import` | `imp` |
| `status` | `st` |
| `config` | `cfg` |
| `doctor` | `doc` |
| `shell` | `sh` |
| `monitor` | `mon` |

---

## 数据来源

| 来源 | 用途 |
|------|------|
| [Gamma API](https://gamma-api.polymarket.com) | 市场元数据、condition ID 查找 |
| [GoldSky Subgraph](https://api.goldsky.com) | OrderFilled 链上事件（历史数据） |
| [Polygon RPC](https://polygon.drpc.org) | 区块信息 + RPC gap-fill（补查 subgraph 未索引的最新区块） |
| [CLOB API](https://clob.polymarket.com) | 市场信息回退查找 |
| [WebSocket](wss://ws-subscriptions-clob.polymarket.com) | 实时交易/订单簿推送 |

## 项目结构

```
poly-stream/
├── cli/         # CLI 入口和所有命令实现
├── ai/          # AI 服务（Anthropic/OpenAI/DeepSeek/Ollama）
├── collector/   # 数据采集引擎（WebSocket/API）
├── skills/      # 技能系统（加载/注册/运行）
├── storage/     # 存储后端（PostgreSQL/DuckDB/Parquet）
├── common/      # 共享类型和错误定义
└── Cargo.toml   # Workspace 配置
```
