# Ironclaw 项目入门学习指南

> 本文档帮助新开发者快速理解 Ironclaw 项目的代码结构、核心架构和模块职责。
> 建议先阅读 [Rust 入门学习指南](./rust-getting-started.md)。

---

## 目录

1. [项目概览](#1-项目概览)
2. [目录结构全览](#2-目录结构全览)
3. [架构总览](#3-架构总览)
4. [启动流程详解](#4-启动流程详解)
5. [核心模块详解](#5-核心模块详解)
6. [数据流与交互流程](#6-数据流与交互流程)
7. [扩展机制](#7-扩展机制)
8. [数据库层](#8-数据库层)
9. [安全体系](#9-安全体系)
10. [构建与运行](#10-构建与运行)
11. [开发实战指引](#11-开发实战指引)
12. [关键设计模式](#12-关键设计模式)

---

## 1. 项目概览

**Ironclaw** 是一个安全的个人 AI 助手框架，核心特点：

- **多渠道交互**：CLI、HTTP Webhook、Web Gateway、Telegram、Slack、Discord、WhatsApp 等
- **多 LLM 后端**：NEAR AI、OpenAI、Anthropic、Ollama、AWS Bedrock 等
- **可扩展工具系统**：内置工具 + WASM 沙箱工具 + MCP 协议工具
- **安全优先**：输入消毒、注入防御、秘钥加密存储
- **自修复能力**：卡住任务检测、工具自动修复
- **Docker 沙箱**：容器隔离执行不受信任的代码

### 技术栈

| 层面 | 技术 |
|------|------|
| 语言 | Rust (Edition 2024, Rust 1.92+) |
| 异步运行时 | Tokio |
| Web 框架 | Axum |
| 数据库 | PostgreSQL / libSQL (Turso) |
| WASM 运行时 | Wasmtime (Component Model) |
| 容器化 | Docker (via Bollard) |
| CLI | Clap |

---

## 2. 目录结构全览

```
IronclawCode/
├── Cargo.toml                    # 工作区根配置
├── src/                          # 主 crate 源代码
│   ├── main.rs                   # 入口：CLI 解析、启动编排
│   ├── lib.rs                    # 库根：模块声明、prelude
│   ├── app.rs                    # AppBuilder：5 阶段初始化
│   ├── bootstrap.rs              # ~/.ironclaw 目录、.env 加载
│   ├── config/                   # 配置系统（环境变量、TOML、数据库）
│   ├── error.rs                  # 错误类型层次
│   │
│   ├── agent/                    # 核心 Agent 循环
│   │   ├── agent_loop.rs         #   主事件循环、AgentDeps
│   │   ├── dispatcher.rs         #   工具调度、agentic 循环
│   │   ├── scheduler.rs          #   并行任务调度
│   │   ├── router.rs             #   消息意图路由
│   │   ├── session_manager.rs    #   会话管理
│   │   ├── routine_engine.rs     #   定时/事件/Webhook 例程
│   │   ├── heartbeat.rs          #   后台心跳检查
│   │   └── self_repair.rs        #   卡住检测、自动修复
│   │
│   ├── channels/                 # 输入渠道
│   │   ├── channel.rs            #   Channel trait 定义
│   │   ├── manager.rs            #   多渠道流合并
│   │   ├── repl.rs               #   交互式 REPL
│   │   ├── http.rs               #   HTTP Webhook
│   │   ├── web/                  #   Web Gateway (SSE + WebSocket)
│   │   └── wasm/                 #   WASM 渠道运行时
│   │
│   ├── tools/                    # 工具系统
│   │   ├── tool.rs               #   Tool trait 定义
│   │   ├── registry.rs           #   工具注册中心
│   │   ├── builtin/              #   内置工具（echo、shell、file、http 等）
│   │   ├── wasm/                 #   WASM 沙箱工具运行时
│   │   └── mcp/                  #   MCP 协议客户端
│   │
│   ├── llm/                      # LLM 集成
│   │   ├── provider.rs           #   LlmProvider trait
│   │   ├── nearai_chat.rs        #   NEAR AI 提供商
│   │   ├── retry.rs              #   重试层
│   │   ├── failover.rs           #   故障转移
│   │   ├── circuit_breaker.rs    #   熔断器
│   │   ├── response_cache.rs     #   响应缓存
│   │   ├── smart_routing.rs      #   智能路由
│   │   └── recording.rs          #   LLM 调用录制
│   │
│   ├── db/                       # 数据库抽象
│   │   ├── mod.rs                #   Database trait（supertrait）
│   │   ├── postgres/             #   PostgreSQL 后端
│   │   └── libsql/               #   libSQL 后端
│   │
│   ├── workspace/                # 持久化记忆
│   │   ├── mod.rs                #   Workspace、混合搜索
│   │   └── ...                   #   MEMORY.md、向量检索 等
│   │
│   ├── safety/                   # 安全层（转发 ironclaw_safety）
│   ├── secrets/                  # 密钥管理（AES-256-GCM + OS Keychain）
│   ├── sandbox/                  # Docker 沙箱执行
│   ├── orchestrator/             # 容器任务编排
│   ├── worker/                   # Docker 容器 Worker
│   ├── hooks/                    # 生命周期钩子（6 个挂载点）
│   ├── context/                  # JobState、JobContext
│   ├── estimation/               # 成本/时间/价值估算
│   ├── evaluation/               # 执行成功评估
│   ├── tunnel/                   # 隧道（Cloudflare、ngrok、tailscale）
│   ├── setup/                    # 7 步引导向导
│   ├── skills/                   # SKILL.md 提示词扩展
│   ├── extensions/               # 扩展管理（WASM 工具 + 渠道）
│   ├── registry/                 # 扩展目录
│   ├── observability/            # 事件/指标记录
│   ├── history/                  # 持久化仓库
│   ├── cli/                      # CLI 子命令（clap）
│   └── ...                       # 其他辅助模块
│
├── crates/
│   └── ironclaw_safety/          # 独立安全 crate
│       ├── src/
│       │   ├── sanitizer.rs      #   注入防御
│       │   ├── leak_detector.rs  #   秘密泄露检测
│       │   ├── policy.rs         #   安全策略
│       │   └── validator.rs      #   输入验证
│       └── Cargo.toml
│
├── channels-src/                 # WASM 渠道实现（独立编译）
│   ├── discord/
│   ├── telegram/
│   ├── slack/
│   ├── whatsapp/
│   └── feishu/
│
├── tools-src/                    # WASM 工具实现（独立编译）
│   ├── web-search/
│   ├── gmail/
│   ├── google-calendar/
│   ├── github/
│   └── ...
│
├── wit/                          # WIT 接口定义
│   ├── tool.wit                  #   工具的 Host ↔ Guest 契约
│   └── channel.wit               #   渠道的 Host ↔ Guest 契约
│
├── registry/                     # 扩展目录（JSON 格式）
│   ├── tools/
│   ├── channels/
│   ├── mcp-servers/
│   └── _bundles.json
│
├── tests/                        # 集成测试
├── tests/e2e/                    # E2E 测试（Python + Playwright）
├── benches/                      # 性能基准测试
├── fuzz/                         # Fuzz 测试
└── skills/                       # 内置 SKILL.md 技能
```

---

## 3. 架构总览

```
                    ┌─────────────────────────────────────────────┐
                    │              用户交互层                       │
                    │  REPL │ HTTP │ Web Gateway │ WASM Channels  │
                    └────────────────────┬────────────────────────┘
                                         │ IncomingMessage
                                         ▼
                    ┌────────────────────────────────────────────┐
                    │            ChannelManager                   │
                    │     (合并多渠道的 MessageStream)             │
                    └────────────────────┬───────────────────────┘
                                         │
                                         ▼
┌───────────────────────────────────────────────────────────────────────────┐
│                              Agent                                        │
│  ┌─────────┐  ┌───────────┐  ┌────────────┐  ┌────────────────────┐      │
│  │ Router  │→ │ Scheduler │→ │ Dispatcher │→ │ LLM (Reasoning)   │      │
│  │(意图分类)│  │(并行调度)  │  │(工具调度)   │  │ (多层包装链)       │      │
│  └─────────┘  └───────────┘  └─────┬──────┘  └────────────────────┘      │
│                                     │                                     │
│                                     ▼                                     │
│  ┌──────────────────────────────────────────────────────────────────┐     │
│  │                      ToolRegistry                                │     │
│  │  ┌──────────┐  ┌───────────┐  ┌─────────┐  ┌────────────────┐  │     │
│  │  │ Builtin  │  │ WASM Tools│  │MCP Tools│  │ Dynamic Tools  │  │     │
│  │  │(echo,    │  │(Gmail,    │  │(外部MCP │  │(运行时构建)     │  │     │
│  │  │ shell,   │  │ Calendar, │  │ 服务器)  │  │               │  │     │
│  │  │ file...) │  │ GitHub..) │  │         │  │               │  │     │
│  │  └──────────┘  └───────────┘  └─────────┘  └────────────────┘  │     │
│  └──────────────────────────────────────────────────────────────────┘     │
│                                                                           │
│  ┌──────────┐  ┌──────────┐  ┌───────────┐  ┌──────────────────┐        │
│  │SafetyLayer│ │Workspace │  │ Scheduler │  │ RoutineEngine   │        │
│  │(注入防御) │  │(持久记忆) │  │(并行任务)  │  │(定时/事件/钩子) │        │
│  └──────────┘  └──────────┘  └───────────┘  └──────────────────┘        │
└───────────────────────────────────────────────────────────────────────────┘
                    │                                    │
                    ▼                                    ▼
        ┌───────────────────┐                ┌────────────────────┐
        │   Database        │                │  Docker Sandbox    │
        │ (PostgreSQL/libSQL)│                │  (隔离执行环境)     │
        └───────────────────┘                └────────────────────┘
```

### 核心设计理念

1. **Trait 驱动**：核心组件通过 trait 抽象（`Channel`、`Tool`、`Database`、`LlmProvider`），支持运行时替换
2. **组合优于继承**：LLM 层通过装饰器链组合（Retry → SmartRouting → Failover → CircuitBreaker → Cache → Recording）
3. **Arc 共享**：跨模块组件统一通过 `Arc<dyn Trait>` 传递
4. **Feature Flag 隔离**：可选后端通过 Cargo feature 控制编译

---

## 4. 启动流程详解

Ironclaw 的启动分为以下阶段：

### 阶段 0：环境准备 (`main.rs`)

```
main()
  ├── dotenvy::dotenv()              加载 .env 文件
  ├── bootstrap::load_ironclaw_env() 加载 ~/.ironclaw/.env
  └── tokio::runtime::Builder        创建 Tokio 多线程运行时
        └── block_on(async_main())
```

### 阶段 1：CLI 解析与命令分发

```
async_main()
  ├── Cli::parse()                    Clap 解析命令行参数
  ├── match cli.command               匹配子命令
  │   ├── Tool(cmd)      →  run_tool_command()
  │   ├── Config(cmd)    →  run_config_command()
  │   ├── Registry(cmd)  →  run_registry_command()
  │   ├── Mcp(cmd)       →  run_mcp_command()
  │   ├── Onboard        →  SetupWizard
  │   ├── Worker{..}     →  run_worker()
  │   └── None | Run     →  继续 Agent 启动
  └── PidLock::acquire()              防止多实例运行
```

### 阶段 2：AppBuilder 五阶段初始化 (`app.rs`)

```
AppBuilder::build_all()
  ├── Phase 1: init_database()    数据库连接 + 迁移 + 配置重载
  ├── Phase 2: init_secrets()     秘钥存储 + LLM 密钥注入
  ├── Phase 3: init_llm()         LLM 提供商链构建
  ├── Phase 4: init_tools()       SafetyLayer + 内置工具 + Embeddings + Workspace
  └── Phase 5: init_extensions()  WASM 工具 + MCP 客户端 + ExtensionManager
```

### 阶段 3：渠道与 Agent 启动

```
  ├── Channel 设置
  │   ├── ReplChannel (CLI)
  │   ├── HttpChannel (Webhook)
  │   ├── WASM Channels (Telegram, Slack, Discord...)
  │   ├── SignalChannel
  │   └── GatewayChannel (Web UI)
  │
  ├── WebhookServer 启动（合并所有 HTTP 路由）
  ├── Lifecycle Hooks 注册
  ├── Agent::new(deps, channels, ...)
  └── agent.run()                     进入主事件循环
```

---

## 5. 核心模块详解

### 5.1 Agent (`src/agent/`)

Agent 是系统的核心，负责接收消息、推理和执行动作。

| 文件 | 职责 |
|------|------|
| `agent_loop.rs` | `Agent` 结构体、`AgentDeps` 依赖、主事件循环 `run()` |
| `dispatcher.rs` | **Agentic Loop**：LLM 推理 → 工具调用 → 结果反馈 → 再推理 |
| `scheduler.rs` | 并行任务调度，管理多个 Job 的并发执行 |
| `router.rs` | 消息意图分类（命令、查询、任务） |
| `session_manager.rs` | 基于 Turn 的会话状态管理 |
| `routine_engine.rs` | 定时 (cron)、事件 (event)、Webhook 触发的自动例程 |
| `heartbeat.rs` | 后台主动检查任务 |
| `self_repair.rs` | 卡住任务检测、工具故障自动修复 |

**Agentic Loop 核心流程：**

```
用户消息 → Safety 检查 → LLM 推理
  ↓
LLM 决定调用工具？
  ├── 是 → 执行工具 → 将结果喂给 LLM → 再次推理（循环）
  └── 否 → 生成最终回复 → 发送给用户
```

### 5.2 Channels (`src/channels/`)

渠道是消息的入口和出口。所有渠道实现 `Channel` trait：

```rust
#[async_trait]
pub trait Channel: Send + Sync {
    fn name(&self) -> &str;
    async fn start(&self) -> Result<MessageStream, ChannelError>;
    async fn respond(&self, response: OutgoingResponse) -> Result<(), ChannelError>;
    async fn send_status(&self, update: StatusUpdate) -> Result<(), ChannelError>;
    async fn health_check(&self) -> Result<(), ChannelError>;
}
```

**消息类型：**

- `IncomingMessage`：用户发来的消息（包含 id、channel、user_id、content、attachments 等）
- `OutgoingResponse`：Agent 的回复
- `StatusUpdate`：过程状态（Thinking、ToolStarted、ToolCompleted 等）

**ChannelManager** 负责合并所有渠道的消息流为一个统一的 `Stream`。

### 5.3 Tools (`src/tools/`)

工具是 Agent 执行动作的能力。所有工具实现 `Tool` trait：

```rust
#[async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn parameters_schema(&self) -> serde_json::Value;  // JSON Schema
    async fn execute(&self, params: Value, ctx: &JobContext) -> ToolResult;
    fn domain(&self) -> ToolDomain { ToolDomain::General }
}
```

**工具来源：**

| 类型 | 说明 | 示例 |
|------|------|------|
| 内置工具 | Rust 直接实现 | echo、time、shell、file、http、memory |
| WASM 工具 | WASM 沙箱执行 | Gmail、Google Calendar、GitHub |
| MCP 工具 | 通过 MCP 协议远程调用 | 外部 MCP 服务器提供的工具 |
| 动态工具 | 运行时构建 | 用户自定义工具 |

**ToolRegistry** 是工具的注册中心，支持动态注册/注销。

### 5.4 LLM (`src/llm/`)

LLM 层采用**装饰器链**模式，每层叠加一种能力：

```
用户请求
  │
  ▼
RetryProvider           ← 自动重试（指数退避）
  │
  ▼
SmartRoutingProvider    ← 根据任务复杂度选模型
  │
  ▼
FailoverProvider        ← 主提供商失败时切换备用
  │
  ▼
CircuitBreakerProvider  ← 连续失败时快速熔断
  │
  ▼
CachedProvider          ← 响应缓存
  │
  ▼
RecordingLlm            ← 记录调用轨迹
  │
  ▼
具体 Provider           ← NearAI / OpenAI / Anthropic / Ollama / Bedrock
```

核心 trait：

```rust
#[async_trait]
pub trait LlmProvider: Send + Sync {
    async fn complete(&self, request: CompletionRequest) -> Result<CompletionResponse, LlmError>;
    fn model_name(&self) -> &str;
}
```

### 5.5 Database (`src/db/`)

使用 **Supertrait** 模式统一所有存储操作：

```rust
pub trait Database:
    ConversationStore +
    JobStore +
    SandboxStore +
    RoutineStore +
    ToolFailureStore +
    SettingsStore +
    WorkspaceStore +
    Send + Sync
{ }
```

两个后端实现：
- **PostgreSQL**：`src/db/postgres/`，使用 `deadpool-postgres` 连接池
- **libSQL**：`src/db/libsql/`，嵌入式 SQLite 兼容方案

### 5.6 Workspace (`src/workspace/`)

Agent 的持久化记忆系统：

- 文件系统式布局：`MEMORY.md`、`HEARTBEAT.md`、`daily/`、`context/`
- **混合搜索**：全文搜索 (FTS) + 向量搜索 (Embedding)，通过 RRF 融合排序
- 身份文件：`AGENTS.md`、`SOUL.md`、`USER.md`、`IDENTITY.md`

### 5.7 Safety (`src/safety/` + `crates/ironclaw_safety/`)

多层安全防护：

| 组件 | 职责 |
|------|------|
| `Sanitizer` | 输入消毒，防御 prompt injection |
| `Validator` | 输入格式和内容验证 |
| `LeakDetector` | 检测敏感信息泄露 |
| `Policy` | 安全策略（Block / Warn / Review / Sanitize） |
| `SafetyLayer` | 以上组件的统一门面 |

---

## 6. 数据流与交互流程

### 一次完整的用户交互

```
1. 用户在 Telegram 发送 "帮我查看明天的日程"

2. WASM Telegram Channel 收到消息
   → 解析为 IncomingMessage { channel: "telegram", content: "...", ... }

3. ChannelManager 将消息推入合并流

4. Agent::run() 循环接收到消息
   → Router 分类为 "task"

5. Scheduler 创建新 Job
   → JobContext { job_id, user_id, conversation_id, ... }

6. Dispatcher 进入 Agentic Loop：
   a) SafetyLayer 检查输入（注入防御）
   b) 构建 CompletionRequest（系统提示 + 历史 + 用户消息 + 工具定义）
   c) 调用 LLM.complete()
   d) LLM 返回 ToolCall { name: "google-calendar", params: {...} }
   e) ToolRegistry 查找 "google-calendar" 工具
   f) WASM 沙箱中执行工具
   g) 将工具结果附加到对话历史
   h) 再次调用 LLM.complete()
   i) LLM 返回文本回复

7. Agent 通过 Channel.respond() 将回复发回 Telegram

8. 对话记录持久化到 Database
```

---

## 7. 扩展机制

### 7.1 WASM 沙箱

Ironclaw 使用 **Wasmtime Component Model** 运行第三方扩展：

- **WIT 接口**定义 Host（宿主）和 Guest（插件）之间的契约
- 工具的 WIT 定义在 `wit/tool.wit`
- 渠道的 WIT 定义在 `wit/channel.wit`

Host 提供给 Guest 的能力：

```
host:
  log(level, message)           → 日志
  now-millis() -> u64           → 当前时间
  workspace-read(path) -> str   → 读取记忆
  http-request(...) -> response → HTTP 请求
  tool-invoke(name, params)     → 调用其他工具
  secret-exists(name) -> bool   → 检查密钥是否存在
```

Guest 需要实现：

```
tool:
  execute(params) -> result     → 执行工具逻辑
  schema() -> str               → 返回参数 JSON Schema
  description() -> str          → 工具描述
```

### 7.2 MCP 协议

支持通过 [Model Context Protocol](https://modelcontextprotocol.io/) 连接外部工具服务器：

- **传输层**：HTTP (SSE)、stdio、Unix socket
- `McpSessionManager` 管理多个 MCP 连接
- MCP 工具自动注册到 `ToolRegistry`

### 7.3 Lifecycle Hooks

6 个生命周期钩子点：

```
on_start          → Agent 启动时
on_message        → 收到消息时
on_tool_start     → 工具开始执行前
on_tool_complete  → 工具执行完成后
on_response       → 回复发送前
on_shutdown       → Agent 关闭时
```

### 7.4 Skills

通过 `SKILL.md` 文件扩展 Agent 的能力，类似"提示词插件"：

- 放在 `skills/` 目录
- 包含 YAML frontmatter（元数据）+ Markdown 正文（提示词）
- 可通过 CLI 管理：`ironclaw skills list/install/remove`

---

## 8. 数据库层

### 表结构概览

| 子 Trait | 管理的数据 |
|----------|-----------|
| `ConversationStore` | 对话历史、消息记录 |
| `JobStore` | Agent Job 记录、LLM 调用记录 |
| `SandboxStore` | 容器沙箱任务记录 |
| `RoutineStore` | 定时/事件例程及其运行记录 |
| `ToolFailureStore` | 工具失败记录（供自修复使用） |
| `SettingsStore` | 用户设置持久化 |
| `WorkspaceStore` | 记忆文档、文本块、向量嵌入 |

### 迁移

- PostgreSQL：使用 `refinery` crate 管理 SQL 迁移
- libSQL：使用自定义迁移系统 (`libsql_migrations`)

---

## 9. 安全体系

### 输入安全

```
用户输入 → Sanitizer（消毒注入模式） → Validator（格式验证） → Policy（策略判断）
```

### 密钥管理

```
密钥存储流程：
  用户密钥 → AES-256-GCM 加密 → 存入数据库
  加密主密钥 → 存入 OS Keychain (macOS: Keychain, Linux: GNOME Keyring)
```

### 沙箱隔离

- WASM 工具在 Wasmtime 沙箱中执行，无法直接访问文件系统或网络
- Docker 容器为不受信任的代码提供系统级隔离
- HTTP 代理控制容器的网络访问

---

## 10. 构建与运行

### 前置条件

- Rust 1.92+ (`rustup update`)
- PostgreSQL 或 libSQL
- Docker（可选，用于沙箱功能）

### 编译

```bash
# 默认编译（包含 postgres + libsql + html-to-markdown）
cargo build

# 仅 libSQL（无需 PostgreSQL）
cargo build --no-default-features --features libsql

# Release 编译
cargo build --release
```

### 首次运行

```bash
# 引导向导（配置数据库、LLM 密钥等）
cargo run -- onboard

# 启动 Agent
cargo run
```

### 常用命令

```bash
cargo run -- run                   # 启动 Agent（默认）
cargo run -- onboard               # 引导向导
cargo run -- tool list             # 列出工具
cargo run -- config show           # 显示配置
cargo run -- registry list         # 列出扩展
cargo run -- mcp list              # 列出 MCP 服务器
cargo run -- memory search "query" # 搜索记忆
cargo run -- doctor                # 诊断检查
cargo run -- status                # 运行状态
```

### 测试

```bash
cargo test                         # 单元测试
cargo test --test e2e_*            # E2E 测试
cargo bench                        # 性能基准
```

---

## 11. 开发实战指引

### 11.1 添加一个内置工具

1. 在 `src/tools/builtin/` 创建新文件，如 `my_tool.rs`
2. 实现 `Tool` trait：

```rust
pub struct MyTool;

#[async_trait]
impl Tool for MyTool {
    fn name(&self) -> &str { "my_tool" }
    fn description(&self) -> &str { "Does something useful" }
    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "input": { "type": "string", "description": "The input" }
            },
            "required": ["input"]
        })
    }
    async fn execute(&self, params: serde_json::Value, ctx: &JobContext) -> ToolResult {
        let input = params["input"].as_str().unwrap_or_default();
        Ok(ToolOutput::text(format!("Processed: {}", input)))
    }
}
```

3. 在 `src/tools/builtin/mod.rs` 中注册
4. 运行 `cargo test` 验证

### 11.2 添加一个新的 Channel

1. 在 `src/channels/` 创建新文件
2. 实现 `Channel` trait（重点是 `start()` 返回 `MessageStream` 和 `respond()`）
3. 在 `main.rs` 的渠道设置区域添加初始化逻辑
4. 在 `Config` 中添加相应配置

### 11.3 添加一个 WASM 工具

1. 在 `tools-src/` 创建新的 Cargo 项目
2. 实现 `wit/tool.wit` 中定义的 Guest 接口
3. 编译为 WASM Component：`cargo build --target wasm32-wasip2`
4. 将 `.wasm` 文件放到 tools 目录
5. 在 `registry/tools/` 添加元数据 JSON

### 11.4 阅读代码推荐顺序

对于初次接触项目的开发者，建议按以下顺序阅读：

1. **`src/lib.rs`** — 了解模块全局结构和 prelude
2. **`src/error.rs`** — 理解错误层次设计
3. **`src/channels/channel.rs`** — Channel trait 及消息类型
4. **`src/tools/tool.rs`** — Tool trait 及工具类型
5. **`src/llm/provider.rs`** — LLM 抽象层
6. **`src/app.rs`** — 五阶段初始化流程
7. **`src/agent/agent_loop.rs`** — Agent 主循环
8. **`src/agent/dispatcher.rs`** — Agentic Loop（LLM + 工具调度）
9. **`src/main.rs`** — 入口和启动编排（较长，可最后通读）

---

## 12. 关键设计模式

### 12.1 Builder 模式

`AppBuilder` 使用经典的 Builder 模式，分 5 个阶段逐步构建：

```rust
AppBuilder::new(config, flags, toml_path, session, log_broadcaster)
    .build_all()   // 内部依次调用 init_database → init_secrets → ...
    .await?        // 返回 AppComponents
```

`GatewayChannel` 也使用链式 Builder：

```rust
GatewayChannel::new(config)
    .with_llm_provider(llm)
    .with_workspace(ws)
    .with_session_manager(session)
    .with_tool_registry(tools)
```

### 12.2 装饰器链模式

LLM 层的每个 Provider 包装上一层，逐层叠加功能：

```rust
let base = create_base_provider(&config).await?;
let cached = CachedProvider::new(base, cache_config);
let breaker = CircuitBreakerProvider::new(cached, breaker_config);
let failover = FailoverProvider::new(vec![breaker, backup]);
let smart = SmartRoutingProvider::new(failover, routing_config);
let retry = RetryProvider::new(smart, retry_config);
let recording = RecordingLlm::new(retry);
```

### 12.3 Trait Object + Arc 动态分发

所有核心组件通过 `Arc<dyn Trait>` 在模块间传递，实现解耦：

```rust
pub struct AgentDeps {
    pub store: Option<Arc<dyn Database>>,
    pub llm: Arc<dyn LlmProvider>,
    pub safety: Arc<SafetyLayer>,
    pub tools: Arc<ToolRegistry>,
    pub workspace: Option<Arc<Workspace>>,
    // ...
}
```

### 12.4 Feature Flag 条件编译

通过 Cargo feature 控制可选功能的编译：

```rust
#[cfg(feature = "postgres")]
pub mod postgres;

#[cfg(feature = "libsql")]
pub mod libsql;
```

### 12.5 Slot 模式（解决循环依赖）

当 A 依赖 B，B 也依赖 A 时，使用 `Arc<RwLock<Option<T>>>` 作为"槽位"：

```rust
// 先创建空槽位
let scheduler_slot: Arc<RwLock<Option<Scheduler>>> = Arc::new(RwLock::new(None));

// 工具注册时传入槽位引用
tools.register_job_tools(scheduler_slot.clone(), ...);

// Agent 创建后填充槽位
*scheduler_slot.write().await = Some(agent.scheduler());
```

### 12.6 Supertrait 聚合

`Database` trait 是多个子 trait 的聚合：

```rust
pub trait Database:
    ConversationStore + JobStore + SandboxStore +
    RoutineStore + ToolFailureStore + SettingsStore +
    WorkspaceStore + Send + Sync
{ }
```

每个后端只需实现所有子 trait，即自动满足 `Database`。
