# 多渠道接入 (Multi-Channel Access)

> REPL、HTTP webhook、WASM 渠道（Telegram、Slack、飞书）和 Web 网关，让你随时随地与 IronClaw 交互。

## 1. 功能概述

多渠道接入使 IronClaw 可以通过多种方式与用户交互，无论是开发者偏好的命令行、自动化集成的 HTTP 接口，还是日常使用的即时通讯平台。所有渠道共享同一个代理核心，确保行为一致且上下文统一。v0.19 新增了飞书（Feishu）渠道、channel-relay 中继架构支持、Slack DM 审批按钮、Telegram owner 热激活验证、以及活跃回合期间的消息排队合并。

## 2. 设计目标

| 目标 | 描述 | 优先级 |
|------|------|--------|
| 统一核心 | 所有渠道共享同一个代理循环 | P0 |
| 上下文同步 | 跨渠道保持对话上下文和记忆 | P0 |
| 独立部署 | 每个渠道可独立启用/禁用 | P1 |
| 扩展性 | 支持通过 WASM 插件添加新渠道 | P1 |
| 安全隔离 | 不同渠道的认证和权限独立管理 | P1 |

## 3. 渠道架构

```
┌──────────────────────────────────────────────────────┐
│                     渠道层                            │
│                                                      │
│  ┌─────────┐ ┌──────────┐ ┌──────────────────────┐  │
│  │  REPL   │ │   HTTP   │ │    WASM 渠道         │  │
│  │         │ │ Webhook  │ │  ┌────────┐ ┌─────┐  │  │
│  │ 交互式  │ │          │ │  │Telegram│ │Slack│  │  │
│  │ 命令行  │ │ 自动化   │ │  └────────┘ └─────┘  │  │
│  └────┬────┘ └────┬─────┘ └────────┬─────────────┘  │
│       │           │                │                 │
│       └───────────┴────────────────┘                 │
│                       │                              │
│              ┌────────▼────────┐                     │
│              │   消息适配器    │  ← 统一消息格式      │
│              └────────┬────────┘                     │
│                       │                              │
└───────────────────────┼──────────────────────────────┘
                        │
                ┌───────▼──────┐
                │   代理循环    │
                └──────────────┘
```

### 3.1 REPL 渠道

**交互式命令行界面，面向开发者和高级用户。**

| 特性 | 描述 |
|------|------|
| 命令补全 | 支持 Tab 自动补全工具和命令名称 |
| 历史记录 | 保存命令历史，支持上下翻阅 |
| 多行输入 | 支持多行输入模式 |
| 调试模式 | `RUST_LOG=debug` 输出详细执行信息 |
| 流式输出 | LLM 响应实时流式显示 |

### 3.2 HTTP Webhook 渠道

**RESTful API 接口，面向自动化和第三方系统集成。**

```
POST /api/v1/message
Content-Type: application/json
Authorization: Bearer <token>

{
  "content": "用户消息内容",
  "context": {
    "channel": "webhook",
    "source": "automation-system",
    "metadata": {}
  }
}
```

| 端点 | 方法 | 描述 |
|------|------|------|
| `/api/v1/message` | POST | 发送消息并获取响应 |
| `/api/v1/tasks` | GET | 查询当前任务列表 |
| `/api/v1/tasks/:id` | GET | 查询指定任务状态 |
| `/api/v1/health` | GET | 健康检查 |

### 3.3 WASM 渠道

**基于 WebAssembly 的渠道插件，可动态加载。**

WASM 渠道实现了渠道接口的标准化：

```rust
/// 渠道接口 trait
pub trait Channel {
    /// 初始化渠道连接
    async fn connect(&mut self, config: ChannelConfig) -> Result<()>;
    /// 接收消息
    async fn receive(&mut self) -> Result<IncomingMessage>;
    /// 发送消息
    async fn send(&mut self, msg: OutgoingMessage) -> Result<()>;
    /// 断开连接
    async fn disconnect(&mut self) -> Result<()>;
}
```

**已支持的 WASM 渠道：**

| 渠道 | 协议 | 特性 |
|------|------|------|
| Telegram | Bot API / Long Polling | 私信配对、群聊、内联查询、Markdown 格式 |
| Slack | Events API / WebSocket | 频道消息、线程回复、斜杠命令、批量消息（v0.19） |
| 飞书 (Feishu) | 机器人 API | 群聊、私聊、富文本消息（v0.19 新增） |

**渠道中继架构（channel-relay，v0.19）：**

支持通过中继服务器连接 WASM 渠道，解耦渠道实现与 IronClaw 核心：
- Slack via channel-relay（支持 OAuth 回调代理）
- 自定义 relay 接入点

### 3.4 消息发送工具（`message` tool，v0.13+）

LLM 可以通过 `message` 工具主动向特定渠道发送消息：

| 参数 | 描述 |
|------|------|
| channel | 目标渠道（如 "telegram", "slack"）|
| target | 目标用户/群组 |
| content | 消息内容 |

消息工具支持设置每轮上下文（默认渠道和目标），并可通过 ExtensionManager 发送到 WASM 渠道。

### 3.4 Web 网关

详见 [web-gateway.md](./web-gateway.md)

## 4. 消息适配器

所有渠道的消息在进入代理循环前，先通过消息适配器统一格式：

```rust
pub struct UnifiedMessage {
    /// 消息 ID
    pub id: String,
    /// 来源渠道
    pub channel: ChannelType,
    /// 用户标识
    pub user_id: String,
    /// 消息内容
    pub content: MessageContent,
    /// 会话 ID
    pub conversation_id: Option<String>,
    /// 渠道特定元数据
    pub metadata: serde_json::Value,
    /// 时间戳
    pub timestamp: DateTime<Utc>,
}

pub enum MessageContent {
    Text(String),
    Command { name: String, args: Vec<String> },
    File { name: String, data: Vec<u8> },
    Mixed(Vec<MessagePart>),
}
```

## 5. 认证与授权

每个渠道有独立的认证机制：

| 渠道 | 认证方式 | 授权粒度 |
|------|----------|----------|
| REPL | 本地进程权限 | 完全权限 |
| HTTP | Bearer Token / API Key | 可配置 |
| Telegram | 用户绑定 + 私信配对 | 绑定用户 |
| Slack | OAuth 2.0 | 工作空间级 |
| Web | Session / JWT | 可配置 |

## 6. 与其他子特性的关系

- **Web 网关**：Web 网关是多渠道的一种，提供浏览器端完整 UI
- **并行任务**：多渠道的并发请求由调度器管理
- **定时任务**：Routine 执行结果可通过任意渠道通知用户（v0.13+）
- **配对用户**：WASM 渠道支持配对审批机制（Web UI `/api/pairing`）
- **扩展管理**：渠道通过 ExtensionManager 安装和配置
- **Slack 审批按钮**：Slack DM 中支持工具执行审批按钮（v0.19）
- **Telegram 热验证**：Telegram owner 绑定在热激活时自动验证（v0.19）
- **消息排队合并**：活跃回合期间收到的消息自动排队并合并，避免中断当前会话
