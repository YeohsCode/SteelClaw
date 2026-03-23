# Rust 入门学习指南

> 本文档面向 Rust 初学者，基于 Ironclaw 项目中实际使用的 Rust 特性和模式进行讲解。
> 建议配合 [The Rust Programming Language](https://doc.rust-lang.org/book/) 一起阅读。

---

## 目录

1. [开发环境搭建](#1-开发环境搭建)
2. [Cargo 与项目结构](#2-cargo-与项目结构)
3. [基础语法速览](#3-基础语法速览)
4. [所有权与借用](#4-所有权与借用)
5. [结构体与枚举](#5-结构体与枚举)
6. [Trait（特征）](#6-trait特征)
7. [错误处理](#7-错误处理)
8. [泛型与 Trait Bound](#8-泛型与-trait-bound)
9. [异步编程 (async/await)](#9-异步编程-asyncawait)
10. [智能指针与并发](#10-智能指针与并发)
11. [模块系统与可见性](#11-模块系统与可见性)
12. [条件编译与 Feature Flags](#12-条件编译与-feature-flags)
13. [常用 Crate 速查](#13-常用-crate-速查)
14. [学习路线推荐](#14-学习路线推荐)

---

## 1. 开发环境搭建

### 安装 Rust

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

安装完成后确认版本（Ironclaw 要求 **Rust 1.92+**，edition 2024）：

```bash
rustc --version
cargo --version
```

### 推荐工具

| 工具 | 用途 |
|------|------|
| `rust-analyzer` | IDE 语言服务器（VS Code / Cursor 必装） |
| `cargo clippy` | 代码 lint 检查 |
| `cargo fmt` | 自动格式化 |
| `cargo doc --open` | 本地生成并浏览文档 |
| `cargo watch` | 文件变更时自动编译 |

---

## 2. Cargo 与项目结构

Cargo 是 Rust 的包管理器兼构建工具。每个 Rust 项目的根目录都有一个 `Cargo.toml`。

### Workspace（工作区）

Ironclaw 使用 **Cargo Workspace** 管理多个 crate：

```toml
[workspace]
members = [".", "crates/ironclaw_safety"]
exclude = ["channels-src/discord", "tools-src/github", ...]
```

- `members` 定义工作区成员
- `exclude` 排除独立编译的 crate（如 WASM 模块）

### 常用 Cargo 命令

```bash
cargo build              # 编译
cargo build --release    # 优化编译
cargo run                # 编译并运行
cargo test               # 运行测试
cargo clippy             # Lint 检查
cargo doc --open         # 生成文档
cargo add tokio          # 添加依赖
```

### Feature Flags

Ironclaw 大量使用 Feature Flags 来控制可选功能：

```toml
[features]
default = ["postgres", "libsql", "html-to-markdown"]
postgres = ["dep:deadpool-postgres", "dep:tokio-postgres", ...]
bedrock = ["dep:aws-config", "dep:aws-sdk-bedrockruntime", ...]
```

编译时可选择性启用：

```bash
cargo build --features "postgres,bedrock"
cargo build --no-default-features --features libsql
```

---

## 3. 基础语法速览

### 变量与类型

```rust
let x = 5;               // 不可变绑定，类型自动推导
let mut y: i32 = 10;     // 可变绑定，显式类型标注
y += 1;

let name: String = String::from("Ironclaw");
let slice: &str = "hello";  // 字符串切片（借用）
```

### 函数

```rust
fn add(a: i32, b: i32) -> i32 {
    a + b  // 最后一个表达式就是返回值（无分号）
}
```

### 控制流

```rust
// if-else
if x > 0 { "positive" } else { "non-positive" };

// match（模式匹配，Ironclaw 中大量使用）
match &cli.command {
    Some(Command::Tool(cmd)) => run_tool_command(cmd).await,
    Some(Command::Config(cmd)) => run_config_command(cmd).await,
    None | Some(Command::Run) => { /* 启动 agent */ }
    _ => unreachable!(),
}

// for 循环
for name in &channel_names {
    println!("{}", name);
}
```

---

## 4. 所有权与借用

这是 Rust 最核心的概念，Ironclaw 中随处可见。

### 三条规则

1. 每个值有且仅有一个 **所有者**（owner）
2. 所有者离开作用域时，值被自动释放（Drop）
3. 任一时刻，要么有一个 **可变引用** `&mut T`，要么有任意多个 **不可变引用** `&T`

### 实际示例

```rust
// 所有权转移（move）
let config = Config::from_env().await?;
let components = AppBuilder::new(config, ...).build_all().await?;
// 此处 config 已被 move 到 AppBuilder 中，不可再使用

// 借用
let config = &components.config;    // 不可变借用
let tools = &mut self.tools;        // 可变借用

// Clone（显式拷贝）
let config_clone = config.agent.clone();
```

### `Arc<T>` — 共享所有权

当多个模块需要持有同一份数据时，用 `Arc`（原子引用计数）：

```rust
let tools: Arc<ToolRegistry> = Arc::new(ToolRegistry::new());
let tools_clone = Arc::clone(&tools);  // 增加引用计数，不拷贝数据
```

Ironclaw 中几乎所有跨模块共享的组件都通过 `Arc` 传递。

---

## 5. 结构体与枚举

### 结构体（Struct）

```rust
// Ironclaw 中的 IncomingMessage
pub struct IncomingMessage {
    pub id: Uuid,
    pub channel: String,
    pub user_id: String,
    pub content: String,
    pub thread_id: Option<String>,
    pub received_at: DateTime<Utc>,
    pub metadata: serde_json::Value,
    pub attachments: Vec<IncomingAttachment>,
}
```

### 枚举（Enum）

Rust 的枚举比 C/Java 强大得多——每个变体可以携带数据：

```rust
// Ironclaw 中的错误类型
pub enum Error {
    Config(#[from] ConfigError),
    Database(#[from] DatabaseError),
    Channel(#[from] ChannelError),
    Llm(#[from] LlmError),
    Tool(#[from] ToolError),
    Safety(#[from] SafetyError),
}

// 表示工具的审批级别
pub enum ApprovalRequirement {
    Never,
    UnlessAutoApproved,
    Always,
}
```

### `Option<T>` 与 `Result<T, E>`

Rust 没有 null，用 `Option` 和 `Result` 代替：

```rust
// Option: 有或无
let thread_id: Option<String> = Some("thread-123".to_string());
let empty: Option<String> = None;

// Result: 成功或失败
fn connect() -> Result<Database, DatabaseError> { ... }

// 常见用法
if let Some(ref msg) = cli.message {
    // msg 存在时执行
}

let config = Config::from_env().await?;  // ? 操作符：出错时提前返回
```

---

## 6. Trait（特征）

Trait 类似 Java 的 interface / Go 的 interface，定义共享行为。

### 定义 Trait

```rust
// Ironclaw 中的 Tool trait
#[async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn parameters_schema(&self) -> serde_json::Value;
    async fn execute(&self, params: serde_json::Value, ctx: &JobContext) -> ToolResult;
    fn domain(&self) -> ToolDomain { ToolDomain::General }  // 默认实现
}
```

### 实现 Trait

```rust
pub struct EchoTool;

#[async_trait]
impl Tool for EchoTool {
    fn name(&self) -> &str { "echo" }
    fn description(&self) -> &str { "Echoes back the input" }
    fn parameters_schema(&self) -> serde_json::Value { json!({}) }
    async fn execute(&self, params: serde_json::Value, _ctx: &JobContext) -> ToolResult {
        Ok(ToolOutput::text(params.to_string()))
    }
}
```

### Trait Object（动态分发）

当需要在运行时选择不同实现时：

```rust
// dyn LlmProvider 表示"实现了 LlmProvider 的某个类型"
let llm: Arc<dyn LlmProvider> = create_llm_provider(&config).await?;
let db: Option<Arc<dyn Database>> = Some(connect_db().await?);
```

### 常见 Trait

| Trait | 含义 |
|-------|------|
| `Clone` | 可以显式复制 |
| `Debug` | 可以 `{:?}` 格式化输出 |
| `Send` | 可以在线程间安全传递 |
| `Sync` | 可以在线程间安全共享引用 |
| `Serialize` / `Deserialize` | serde 序列化/反序列化 |
| `Display` | 可以 `{}` 格式化输出 |
| `From` / `Into` | 类型转换 |
| `Default` | 提供默认值 |

---

## 7. 错误处理

### `thiserror` — 定义错误类型

Ironclaw 使用 `thiserror` 宏简化错误定义：

```rust
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("Missing required environment variable: {0}")]
    MissingEnvVar(String),

    #[error("Invalid configuration value for {key}: {message}")]
    InvalidValue { key: String, message: String },

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),  // 自动实现 From<std::io::Error>
}
```

### `anyhow` — 快速错误传播

用于 `main()` 等不需要精确错误类型的地方：

```rust
fn main() -> anyhow::Result<()> {
    let config = load_config()?;
    Ok(())
}
```

### `?` 操作符

遇到 `Err` 时自动提前返回，是最常用的错误处理模式：

```rust
async fn build_all(&mut self) -> anyhow::Result<AppComponents> {
    self.init_database().await?;   // 失败就返回
    self.init_secrets().await?;
    self.init_llm().await?;
    self.init_tools().await?;
    self.init_extensions().await?;
    Ok(self.finalize())
}
```

---

## 8. 泛型与 Trait Bound

### 泛型函数

```rust
fn first<T>(list: &[T]) -> Option<&T> {
    list.first()
}
```

### Trait Bound（约束）

```rust
// T 必须实现 Serialize
fn to_json<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap()
}

// where 子句（参数多时更清晰）
fn process<T>(item: T) -> Result<(), Error>
where
    T: Tool + Send + Sync + 'static,
{
    // ...
}
```

### `impl Trait`

```rust
// 参数位置：接受任何实现了 IntoIterator 的类型
pub fn autonomous_with_tools(tools: impl IntoIterator<Item = String>) -> Self { ... }

// 返回位置：返回某个实现了 Future 的类型（编译器自动推导）
async fn connect() -> impl Future<Output = Result<(), Error>> { ... }
```

---

## 9. 异步编程 (async/await)

Ironclaw 是一个重度异步项目，基于 **Tokio** 运行时。

### 基础语法

```rust
// 异步函数
async fn fetch_data(url: &str) -> Result<String, Error> {
    let response = reqwest::get(url).await?;  // .await 等待异步操作完成
    let body = response.text().await?;
    Ok(body)
}
```

### Tokio 运行时

```rust
fn main() -> anyhow::Result<()> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(async_main())  // 在异步运行时中执行
}
```

### 并发任务

```rust
// 生成后台任务
tokio::spawn(async move {
    loop {
        check_heartbeat().await;
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
});

// 等待多个 Future
tokio::select! {
    _ = shutdown_rx.recv() => { break; }
    msg = stream.next() => { handle(msg).await; }
}
```

### `async_trait` 宏

Rust 标准库尚未完全稳定 async trait，Ironclaw 使用 `async_trait` crate：

```rust
use async_trait::async_trait;

#[async_trait]
pub trait Channel: Send + Sync {
    async fn start(&self) -> Result<MessageStream, ChannelError>;
    async fn respond(&self, response: OutgoingResponse) -> Result<(), ChannelError>;
}
```

### Stream（异步迭代器）

```rust
use futures::StreamExt;

// 合并多个 channel 的消息流
let mut merged = channel_manager.merge().await;
while let Some(msg) = merged.next().await {
    agent.handle(msg).await;
}
```

---

## 10. 智能指针与并发

### 常用智能指针

| 类型 | 用途 | Ironclaw 中的典型使用 |
|------|------|------------------------|
| `Box<T>` | 堆分配 | `Box::new(repl_channel)` — trait object |
| `Arc<T>` | 线程安全的引用计数 | `Arc<ToolRegistry>`、`Arc<dyn Database>` |
| `Arc<Mutex<T>>` | 线程安全的互斥锁 | `Arc<tokio::sync::Mutex<WebhookServer>>` |
| `Arc<RwLock<T>>` | 读写锁（多读少写） | `Arc<tokio::sync::RwLock<Option<Scheduler>>>` |

### 示例

```rust
// Arc + Mutex：多个异步任务共享可变状态
let webhook_server = Arc::new(tokio::sync::Mutex::new(server));

// 在 spawned task 中使用
let ws_arc = Arc::clone(&webhook_server);
tokio::spawn(async move {
    let mut ws = ws_arc.lock().await;  // 获取锁
    ws.do_something();
});  // 锁自动释放

// Arc + RwLock：读多写少的场景
let scheduler_slot: Arc<tokio::sync::RwLock<Option<Scheduler>>> =
    Arc::new(tokio::sync::RwLock::new(None));

let reader = scheduler_slot.read().await;   // 多个读可以并行
let mut writer = scheduler_slot.write().await;  // 写是独占的
*writer = Some(agent.scheduler());
```

### Channel（消息通道）

```rust
// broadcast channel：一对多
let (shutdown_tx, _) = tokio::sync::broadcast::channel::<()>(1);
let mut rx = shutdown_tx.subscribe();

// mpsc channel：多对一
let (tx, mut rx) = tokio::sync::mpsc::channel(100);
```

---

## 11. 模块系统与可见性

### 模块声明

```rust
// lib.rs 中声明模块
pub mod agent;       // 对应 src/agent/mod.rs 或 src/agent.rs
pub mod channels;    // 对应 src/channels/mod.rs
pub mod config;
mod internal_only;   // 不加 pub，仅 crate 内可见
```

### 可见性修饰符

| 修饰符 | 可见范围 |
|--------|---------|
| `pub` | 所有人可见 |
| `pub(crate)` | 当前 crate 内可见 |
| `pub(super)` | 父模块可见 |
| 无修饰符 | 当前模块内可见 |

### 使用路径

```rust
// 完整路径
crate::config::Config::from_env();

// use 导入
use crate::agent::{Agent, AgentDeps};
use crate::channels::{ChannelManager, IncomingMessage};

// 使用 prelude
use crate::prelude::*;
```

---

## 12. 条件编译与 Feature Flags

Ironclaw 通过 `cfg` 属性实现跨平台和可选功能：

### Feature 条件

```rust
// 仅在启用 postgres feature 时编译
#[cfg(feature = "postgres")]
pub mod postgres;

#[cfg(feature = "libsql")]
pub mod libsql;
```

### 平台条件

```rust
// macOS 专用
#[cfg(target_os = "macos")]
use security_framework;

// Unix 专用
#[cfg(unix)]
use tokio::signal::unix::{SignalKind, signal};
```

### 条件代码块

```rust
#[cfg(any(feature = "postgres", feature = "libsql"))]
if !cli.no_onboard {
    let mut wizard = SetupWizard::new()?;
    wizard.run().await?;
}

#[cfg(not(any(feature = "postgres", feature = "libsql")))]
{
    eprintln!("Onboarding wizard requires 'postgres' or 'libsql' feature.");
}
```

---

## 13. 常用 Crate 速查

以下是 Ironclaw 项目中使用的核心 crate，也是 Rust 生态中最常用的：

### 异步 & 网络

| Crate | 用途 |
|-------|------|
| `tokio` | 异步运行时 |
| `futures` | 异步工具（Stream、FutureExt 等） |
| `reqwest` | HTTP 客户端 |
| `axum` | Web 框架 |
| `hyper` | 底层 HTTP 库 |

### 序列化 & 配置

| Crate | 用途 |
|-------|------|
| `serde` + `serde_json` | JSON 序列化/反序列化 |
| `toml` | TOML 配置文件解析 |
| `dotenvy` | `.env` 文件加载 |

### 错误处理

| Crate | 用途 |
|-------|------|
| `thiserror` | 为自定义错误类型派生 `Error` trait |
| `anyhow` | 快捷错误传播，适用于应用层 |

### CLI & 终端

| Crate | 用途 |
|-------|------|
| `clap` | 命令行参数解析 |
| `crossterm` | 终端控制 |
| `rustyline` | 交互式行编辑（REPL） |

### 数据库

| Crate | 用途 |
|-------|------|
| `tokio-postgres` | PostgreSQL 异步客户端 |
| `deadpool-postgres` | PostgreSQL 连接池 |
| `libsql` | libSQL (Turso) 嵌入式数据库 |

### 安全 & 加密

| Crate | 用途 |
|-------|------|
| `aes-gcm` | AES-256-GCM 对称加密 |
| `sha2` / `blake3` | 哈希算法 |
| `secrecy` | 防止敏感值意外泄露 |

### 其他

| Crate | 用途 |
|-------|------|
| `uuid` | UUID 生成 |
| `chrono` | 日期时间处理 |
| `regex` | 正则表达式 |
| `tracing` | 结构化日志 |
| `wasmtime` | WebAssembly 运行时 |
| `bollard` | Docker API 客户端 |

---

## 14. 学习路线推荐

### 第一阶段：基础（1-2 周）

1. 完成 [Rust Book](https://doc.rust-lang.org/book/) 第 1-10 章
2. 在 [Rustlings](https://github.com/rust-lang/rustlings) 上做练习
3. 重点掌握：所有权、借用、生命周期、枚举、模式匹配

### 第二阶段：进阶（2-3 周）

1. 学习 Trait 系统（泛型、trait object、dyn）
2. 学习错误处理（Result、Option、`?` 操作符）
3. 了解 `serde` 序列化框架
4. 了解 `clap` 命令行解析

### 第三阶段：异步编程（1-2 周）

1. 学习 async/await 基础
2. 学习 Tokio 运行时
3. 理解 `Arc`、`Mutex`、`RwLock` 在异步中的使用
4. 学习 `futures::Stream`

### 第四阶段：项目实践

1. 阅读 Ironclaw 的 `src/error.rs`，理解错误层次设计
2. 阅读 `src/tools/tool.rs`，理解 Trait 设计模式
3. 阅读 `src/channels/channel.rs`，理解异步 Stream 模式
4. 阅读 `src/app.rs`，理解 Builder 模式
5. 尝试添加一个新的内置 Tool 或 Channel

### 推荐资源

- [The Rust Programming Language](https://doc.rust-lang.org/book/) — 官方教程
- [Rust By Example](https://doc.rust-lang.org/rust-by-example/) — 示例驱动学习
- [Rustlings](https://github.com/rust-lang/rustlings) — 交互式练习
- [Async Rust Book](https://rust-lang.github.io/async-book/) — 异步编程专题
- [Tokio Tutorial](https://tokio.rs/tokio/tutorial) — Tokio 官方教程
- [Comprehensive Rust](https://google.github.io/comprehensive-rust/) — Google 出品的 Rust 课程
