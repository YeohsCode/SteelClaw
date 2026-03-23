# 端点白名单 (Endpoint Whitelist)

> HTTP 请求仅限于明确批准的主机和路径，从网络层面限制工具的外部访问范围。

## 1. 功能概述

端点白名单是 IronClaw 安全架构中的网络访问控制机制。所有工具发起的 HTTP 请求都必须经过白名单验证，仅允许访问明确批准的主机（Host）和路径（Path），从根本上防止工具向未授权的外部服务发送数据。

## 2. 设计目标

| 目标 | 描述 | 优先级 |
|------|------|--------|
| 精确控制 | 支持主机 + 路径级别的白名单规则 | P0 |
| 默认拒绝 | 未经白名单批准的请求一律阻止 | P0 |
| 动态管理 | 支持运行时增删白名单规则 | P1 |
| 审计追踪 | 记录所有请求的白名单验证结果 | P1 |
| 通配符支持 | 支持路径通配符和子域名匹配 | P2 |

## 3. 核心机制

### 3.1 白名单规则模型

```rust
pub struct WhitelistRule {
    /// 规则 ID
    pub id: String,
    /// 允许的主机（支持通配符）
    pub host_pattern: HostPattern,
    /// 允许的路径（支持通配符）
    pub path_pattern: PathPattern,
    /// 允许的 HTTP 方法
    pub methods: Vec<HttpMethod>,
    /// 关联的工具（None 表示所有工具）
    pub tool_scope: Option<Vec<String>>,
    /// 速率限制
    pub rate_limit: Option<RateLimit>,
    /// 规则描述（用于审计）
    pub description: String,
}

pub enum HostPattern {
    /// 精确匹配：`api.github.com`
    Exact(String),
    /// 子域名通配符：`*.github.com`
    Wildcard(String),
}

pub enum PathPattern {
    /// 精确路径：`/repos/owner/repo/issues`
    Exact(String),
    /// 前缀匹配：`/api/v1/*`
    Prefix(String),
    /// 正则匹配：`/repos/[^/]+/[^/]+/issues`
    Regex(Regex),
}
```

### 3.2 验证流程

```
HTTP 请求 (来自 WASM 工具)
     │
     ▼
┌──────────────────────┐
│ 1. URL 解析          │  ← 提取 scheme, host, port, path
└──────────┬───────────┘
           │
           ▼
┌──────────────────────┐
│ 2. 安全检查          │  ← 防止 SSRF (如 localhost, 内网 IP)
└──────────┬───────────┘
           │
           ▼
┌──────────────────────┐
│ 3. 主机匹配          │  ← 查找匹配的白名单 host 规则
└──────────┬───────────┘
           │ 匹配 / 不匹配
           ▼
┌──────────────────────┐
│ 4. 路径匹配          │  ← 验证路径是否在允许范围内
└──────────┬───────────┘
           │ 匹配 / 不匹配
           ▼
┌──────────────────────┐
│ 5. 方法检查          │  ← 验证 HTTP 方法是否被允许
└──────────┬───────────┘
           │ 匹配 / 不匹配
           ▼
┌──────────────────────┐
│ 6. 速率限制检查       │  ← 检查是否超出频率限制
└──────────┬───────────┘
           │
           ▼
      通过 / 拒绝
```

### 3.3 SSRF 防护

除白名单验证外，还内置服务端请求伪造（SSRF）防护：

| 检查项 | 描述 | 被阻止的示例 |
|--------|------|-------------|
| 内网 IP | 阻止访问私有 IP 段 | `10.0.0.1`, `192.168.1.1`, `172.16.0.1` |
| 回环地址 | 阻止访问 localhost | `127.0.0.1`, `::1`, `localhost` |
| 链接本地 | 阻止链接本地地址 | `169.254.x.x` |
| 元数据端点 | 阻止云元数据服务 | `169.254.169.254` (AWS/GCP/Azure) |
| DNS 重绑定 | 解析后再次验证 IP | 防止 DNS 重绑定攻击 |
| 端口限制 | 仅允许标准端口 | 默认仅 80, 443 |

### 3.4 白名单配置示例

```toml
# 工具级别的白名单配置示例

[[whitelist.rules]]
description = "允许 GitHub API 访问"
host = "api.github.com"
paths = ["/repos/*", "/users/*"]
methods = ["GET", "POST"]
tools = ["github_tool"]
rate_limit = { max_requests = 100, window_seconds = 3600 }

[[whitelist.rules]]
description = "允许 OpenAI API"
host = "api.openai.com"
paths = ["/v1/chat/completions", "/v1/embeddings"]
methods = ["POST"]
tools = ["llm_tool"]
rate_limit = { max_requests = 50, window_seconds = 60 }

[[whitelist.rules]]
description = "允许天气 API"
host = "api.openweathermap.org"
paths = ["/data/2.5/*"]
methods = ["GET"]
tools = ["weather_tool"]
```

### 3.5 速率限制

每条白名单规则可配置独立的速率限制：

```rust
pub struct RateLimit {
    /// 时间窗口内的最大请求数
    pub max_requests: u32,
    /// 时间窗口大小（秒）
    pub window_seconds: u32,
}
```

**速率限制实现：**

- 使用滑动窗口算法
- 每个工具 × 每条规则独立计数
- 超限后返回 `TooManyRequests` 错误
- 支持配置告警阈值（如 80% 时发出警告）

## 4. 数据流转

```
WASM 工具                    白名单验证器                    外部服务
   │                            │                            │
   │  HTTP 请求 (url, method)   │                            │
   │──────────────────────────►│                            │
   │                            │  验证 host + path + method │
   │                            │  检查 SSRF 防护            │
   │                            │  检查速率限制              │
   │                            │                            │
   │                            │──── 通过 ────────────────►│
   │                            │                            │
   │  ◄──── 或拒绝（403）──────│                            │
   │                            │                            │
```

## 5. 错误处理

| 错误类型 | HTTP 状态码 | 用户消息 | 日志级别 |
|----------|------------|----------|----------|
| 主机不在白名单 | 403 | "不允许访问 host: X" | WARN |
| 路径不在白名单 | 403 | "不允许访问路径: Y" | WARN |
| 方法不允许 | 405 | "不允许的 HTTP 方法: Z" | WARN |
| SSRF 检测 | 403 | "不允许访问内部地址" | ERROR |
| 速率超限 | 429 | "请求频率超限，请稍后再试" | WARN |

## 6. 安全考量

- **无绕过路径**：白名单检查在网络层执行，无法通过应用层绕过
- **DNS 安全**：解析 DNS 后验证 IP，防止 DNS 重绑定攻击
- **重定向追踪**：跟随 HTTP 重定向时，每个跳转目标都需要重新验证
- **审计日志**：记录所有被阻止的请求，便于安全分析
- **定期审查**：建议定期审查白名单规则，移除不再需要的访问权限

## 7. 与其他子特性的关系

- **WASM 沙箱**：白名单在沙箱的宿主函数层面执行，是沙箱安全的延伸
- **凭据保护**：凭据注入在白名单验证通过后执行
- **提示注入防御**：即使 LLM 被注入恶意指令，白名单也会阻止未授权的网络请求
