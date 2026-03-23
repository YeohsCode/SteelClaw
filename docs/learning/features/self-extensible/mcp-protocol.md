# MCP 协议 (Model Context Protocol)

> 连接模型上下文协议（Model Context Protocol）服务器以获取额外能力，标准化地接入外部工具生态。

## 1. 功能概述

MCP 协议支持使 IronClaw 能够连接符合 Model Context Protocol 标准的外部服务器，获取额外的工具能力。系统实现了完整的 MCP 客户端，支持可插拔传输层（HTTP、stdio、Unix Domain Socket）、OAuth 2.1 认证、自动 Token 刷新、会话管理和工具缓存。最新版本新增了 ExtensionManager 持久化（卸载后删除数据库记录）和 CLI `hooks list` 子命令（枚举工具/渠道插件声明的 Hook）。

## 2. 设计目标

| 目标 | 描述 | 优先级 |
|------|------|--------|
| 协议兼容 | 完整实现 MCP 客户端规范（initialize / tools/list / tools/call） | P0 |
| 多服务器 | 同时连接多个 MCP 服务器 | P0 |
| 可插拔传输 | 支持 HTTP、stdio、Unix Domain Socket 传输 | P0 |
| 安全认证 | OAuth 2.1 认证 + Token 自动刷新 | P1 |
| 优雅降级 | MCP 服务器不可用时不影响核心功能 | P1 |
| 自定义 Headers | 支持 API Key 等自定义请求头 | P1 |

## 3. 核心机制（基于实际代码 `mcp/client.rs`）

### 3.1 MCP 架构集成

```
┌────────────────────────────────────────────────────────────────┐
│                        IronClaw                                │
│                                                                │
│  ┌──────────────┐     ┌───────────────────────────────────┐   │
│  │  代理循环    │     │         工具注册表                │   │
│  │              │────►│                                   │   │
│  └──────────────┘     │  ┌─────────┐ ┌──────┐ ┌───────┐ │   │
│                        │  │  内置   │ │ WASM │ │  MCP  │ │   │
│                        │  │  工具   │ │ 工具 │ │  工具 │ │   │
│                        │  └─────────┘ └──────┘ └───┬───┘ │   │
│                        └───────────────────────────┼─────┘   │
│                                                     │         │
│                        ┌───────────────────────────▼─────┐   │
│                        │         McpClient                │   │
│                        │                                  │   │
│                        │  ┌────────────────────────────┐ │   │
│                        │  │  Transport (可插拔)        │ │   │
│                        │  │  • HttpMcpTransport        │ │   │
│                        │  │  • StdioTransport          │ │   │
│                        │  │  • UnixTransport           │ │   │
│                        │  └────────────┬───────────────┘ │   │
│                        │               │                  │   │
│                        │  ┌────────────┼────────────┐    │   │
│                        │  │ Session    │ OnceCell   │    │   │
│                        │  │ Manager    │ 初始化      │    │   │
│                        │  └────────────┴────────────┘    │   │
│                        │                                  │   │
│                        │  ┌──────────────────────────┐   │   │
│                        │  │  token 刷新 + 自定义     │   │   │
│                        │  │  headers + 工具缓存      │   │   │
│                        │  └──────────────────────────┘   │   │
│                        └──────┬──────────┬──────────┬────┘   │
└────────────────────────────────┼──────────┼──────────┼────────┘
                                 │          │          │
                          ┌──────▼──┐ ┌────▼───┐ ┌───▼──────┐
                          │ MCP     │ │  MCP   │ │  MCP     │
                          │ 服务器A │ │ 服务器B│ │ 服务器C  │
                          │(GitHub) │ │(Notion)│ │(自定义)  │
                          └─────────┘ └────────┘ └──────────┘
```

### 3.2 McpClient 实现

```rust
pub struct McpClient {
    /// 可插拔传输层
    transport: Arc<dyn McpTransport>,
    /// 服务器 URL
    server_url: String,
    /// 服务器名称（用于日志和会话管理）
    server_name: String,
    /// 请求 ID 计数器（原子单调递增）
    next_id: AtomicU64,
    /// 工具缓存
    tools_cache: RwLock<Option<Vec<McpTool>>>,
    /// 会话管理器（跨客户端共享）
    session_manager: Option<Arc<McpSessionManager>>,
    /// Secrets Store（获取访问令牌）
    secrets: Option<Arc<dyn SecretsStore + Send + Sync>>,
    /// 自定义 Headers（支持 API Key 等）
    custom_headers: HashMap<String, String>,
    /// OnceCell 保证初始化握手仅执行一次
    initialized: tokio::sync::OnceCell<InitializeResult>,
}
```

**创建方式：**

| 方法 | 用途 |
|------|------|
| `McpClient::new(url)` | 简单客户端，无认证 |
| `McpClient::new_with_name(name, url)` | 指定名称的简单客户端 |
| `McpClient::new_with_config(config)` | 从配置创建（支持自定义 Headers） |
| `McpClient::new_authenticated(config, session, secrets, user)` | 完整 OAuth 认证客户端 |
| `McpClient::new_with_transport(name, transport, ...)` | 自定义传输（stdio/UDS） |

### 3.3 可插拔传输层（v0.17+ `McpTransport` trait）

```rust
#[async_trait]
pub trait McpTransport: Send + Sync {
    /// 发送 JSON-RPC 请求
    async fn send(
        &self,
        request: &McpRequest,
        headers: &HashMap<String, String>,
    ) -> Result<McpResponse, ToolError>;

    /// 是否支持 HTTP 特性（如 Token 刷新、会话重新初始化）
    fn supports_http_features(&self) -> bool;
}
```

| 传输类型 | 实现 | 适用场景 |
|----------|------|----------|
| **HTTP** | `HttpMcpTransport` | 远程 MCP 服务器 |
| **stdio** | `StdioTransport` | 本地 MCP 进程（如 `npx @modelcontextprotocol/server-github`） |
| **Unix** | `UnixTransport` | Unix Domain Socket 本地通信 |

### 3.4 协议交互流程

```
IronClaw (McpClient)               MCP Server
       │                              │
       │  initialize (OnceCell)       │
       │─────────────────────────────►│  ← 仅执行一次，并发安全
       │                              │
       │  serverInfo + capabilities   │
       │◄─────────────────────────────│
       │                              │
       │  notifications/initialized   │
       │─────────────────────────────►│
       │                              │
       │  tools/list                  │
       │─────────────────────────────►│
       │                              │
       │  工具列表（缓存到 RwLock）   │
       │◄─────────────────────────────│
       │                              │
       │  tools/call                  │
       │  { name, arguments }         │
       │─────────────────────────────►│  ← 自动 strip_top_level_nulls
       │                              │
       │  工具执行结果                │
       │◄─────────────────────────────│
```

### 3.5 认证与 Token 管理

**请求发送（含自动重试）：**

```
send_request(request)
     │
     ├─ 非 HTTP 传输 ──► 直接发送（无重试逻辑）
     │
     └─ HTTP 传输 ──► 最多 2 次尝试
           │
           ├─ 成功 ──► 返回
           │
           ├─ 会话过期（400 session） ──► reinitialize_session() ──► 重试
           │
           ├─ 401/Unauthorized ──►
           │    ├─ 有 secrets + config ──► refresh_access_token() ──► 重试
           │    └─ 无认证信息 ──► 提示 "ironclaw mcp auth {name}"
           │
           └─ 其他错误 ──► 返回错误
```

**自定义 Headers 优先级：** 用户显式设置的 `Authorization` Header 不会被 OAuth Token 注入覆盖。

### 3.6 MCP 工具注册（`McpToolWrapper`）

MCP 服务器提供的工具自动注册到 IronClaw 的工具注册表，采用前缀命名：

```rust
// MCP 工具名称格式: {server_name}_{tool_name}
// 例如: "github_create_issue", "notion_search"

struct McpToolWrapper {
    tool: McpTool,
    prefixed_name: String,    // "{server_name}_{tool_name}"
    client: Arc<McpClient>,
}
```

**参数清理：** 调用 MCP 工具前自动 `strip_top_level_nulls()`，移除 LLM 生成的 `"field": null` 参数，避免严格 MCP 服务器（如 Notion）400 错误。

**安全属性：**
- `requires_sanitization() -> true`（所有 MCP 工具输出经过安全清理）
- 由 MCP 工具自行声明是否需要审批

### 3.7 MCP 服务器配置

```toml
# MCP 服务器配置示例

[[mcp.servers]]
name = "github"
transport = "stdio"
command = "npx"
args = ["-y", "@modelcontextprotocol/server-github"]
env = { GITHUB_TOKEN = "$GITHUB_TOKEN" }

[[mcp.servers]]
name = "notion"
url = "https://mcp.notion.com/v1"
headers = { "X-API-Key" = "$NOTION_API_KEY" }

[[mcp.servers]]
name = "custom-api"
transport = "stdio"
command = "/usr/local/bin/my-mcp-server"
```

v0.19 更新：MCP 服务器配置从代码硬编码迁移至 JSON manifests（`registry/` 目录）。

## 4. 安全考量

- **传输加密**：HTTP 传输使用 TLS
- **凭据管理**：MCP 服务器的认证凭据由 SecretsStore 加密管理
- **Header 安全验证**：自定义 Headers 经过安全校验，防止 Authorization 冲突
- **工具审查**：MCP 提供的工具在执行前经过 `requires_sanitization` 安全清理
- **SSE 缓冲区优化**：避免每个 chunk 重新分配 SSE 缓冲区（v0.19 性能优化）
- **异常隔离**：MCP 服务器故障不影响 IronClaw 核心功能（`ToolError::ExternalService`）
- **OAuth 状态参数**：授权 URL 中包含 `state` 参数防止 CSRF
- **扩展持久化**：卸载 MCP 服务器时同步删除数据库记录（ExtensionManager）
- **CLI hooks list**：`ironclaw hooks list` 子命令可枚举工具/渠道插件声明的 Hook规则

## 5. 与其他子特性的关系

- **动态工具构建**：动态生成的工具可以与 MCP 工具并存于工具注册表
- **插件架构**：MCP 连接器通过扩展管理器安装和配置
- **工具注册表**：MCP 工具与内置工具和 WASM 工具统一管理（受 `PROTECTED_TOOL_NAMES` 保护）
- **安全层**：MCP 工具调用受同等安全策略保护（`ironclaw_safety` crate）
- **Web 网关**：Web UI 的扩展页面提供 MCP 服务器的安装/OAuth 认证/激活管理
