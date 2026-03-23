# Web 网关 (Web Gateway)

> 浏览器 UI，支持实时 SSE/WebSocket 流式传输，提供完整的 Web 端交互体验。

## 1. 功能概述

Web 网关为 IronClaw 提供基于浏览器的完整交互界面，支持聊天、记忆管理、任务监控、日志查看、扩展管理、定时任务管理和技能管理等功能。通过 SSE（Server-Sent Events）和 WebSocket 技术实现实时流式传输。系统基于 Axum HTTP 框架构建，内置安全中间件（CORS、CSP、速率限制）和 i18n 国际化支持。最近新增了 dark/light/system 主题切换、活跃回合期间的消息排队合并、以及扩展配置的 text setup fields 支持。

## 2. 设计目标

| 目标 | 描述 | 优先级 |
|------|------|--------|
| 完整 UI | 覆盖所有核心功能的浏览器界面 | P0 |
| 实时流式 | LLM 响应的实时流式传输（SSE + WebSocket） | P0 |
| 安全防护 | CSP、CORS、速率限制、Token 认证 | P0 |
| 国际化 | 支持简体中文和英语（i18n） | P1 |
| 响应式 | 支持桌面和移动端（含 Safari IME 兼容） | P1 |
| 低延迟 | SSE/WebSocket 实时推送 | P1 |

## 3. 核心机制（基于实际代码 `web/server.rs`）

### 3.1 页面结构

```
┌─────────────────────────────────────────────────┐
│                   Web 网关                      │
│                                                 │
│  ┌──────┐  ┌────────────────────────────────┐  │
│  │      │  │                                │  │
│  │ 导航 │  │          主内容区              │  │
│  │ 栏   │  │                                │  │
│  │      │  │  ┌──────────────────────────┐  │  │
│  │ 聊天 │  │  │   聊天 / 记忆 / 任务     │  │  │
│  │ 记忆 │  │  │   日志 / 扩展 / 定时任务 │  │  │
│  │ 任务 │  │  │   技能 / 设置            │  │  │
│  │ 日志 │  │  └──────────────────────────┘  │  │
│  │ 扩展 │  │                                │  │
│  │ 定时 │  │  ┌──────────────────────────┐  │  │
│  │ 技能 │  │  │   建议芯片 / 幽灵文本    │  │  │
│  │ 设置 │  │  │   (v0.19 follow-up)      │  │  │
│  │      │  │  └──────────────────────────┘  │  │
│  └──────┘                                      │
└─────────────────────────────────────────────────┘
```

**核心页面：**

| 页面 | 功能 | API 路径前缀 |
|------|------|-------------|
| 聊天 | 对话交互 + 建议芯片 + 线程管理 | `/api/chat/*` |
| 记忆 | 工作空间文件浏览/搜索/编辑 | `/api/memory/*` |
| 任务 | DB 持久化的任务列表/详情/文件浏览 | `/api/jobs/*` |
| 日志 | 实时日志流，支持动态日志级别调整 | `/api/logs/*` |
| 扩展 | 安装/卸载/认证/激活 WASM 工具和 MCP | `/api/extensions/*` |
| 定时任务 | Routine 管理/手动触发/历史查看 | `/api/routines/*` |
| 技能 | Skill 搜索/安装/移除 | `/api/skills/*` |
| 设置 | 键值配置导入/导出 | `/api/settings/*` |
| 配对 | WASM 渠道用户配对审批 | `/api/pairing/*` |

### 3.2 完整 API 端点列表

**公共路由（无需认证）：**

| 端点 | 方法 | 描述 |
|------|------|------|
| `/api/health` | GET | 健康检查 |
| `/oauth/callback` | GET | OAuth 回调（WASM 工具/MCP 认证） |
| `/oauth/slack/callback` | GET | Slack 中继 OAuth 回调 |

**受保护路由（Bearer Token 认证）：**

| 端点 | 方法 | 描述 |
|------|------|------|
| `/api/chat/send` | POST | 发送聊天消息 |
| `/api/chat/events` | GET | SSE 事件流 |
| `/api/chat/ws` | GET | WebSocket 连接 |
| `/api/chat/history` | GET | 聊天历史 |
| `/api/chat/threads` | GET | 线程列表 |
| `/api/chat/thread/new` | POST | 创建新线程 |
| `/api/chat/approval` | POST | 工具审批操作 |
| `/api/jobs` | GET | 任务列表 |
| `/api/jobs/summary` | GET | 任务摘要 |
| `/api/jobs/{id}` | GET | 任务详情 |
| `/api/jobs/{id}/cancel` | POST | 取消任务 |
| `/api/jobs/{id}/restart` | POST | 重启任务 |
| `/api/jobs/{id}/prompt` | POST | 发送跟进提示 |
| `/api/jobs/{id}/events` | GET | 任务事件流 |
| `/api/jobs/{id}/files/list` | GET | 列出任务文件 |
| `/api/jobs/{id}/files/read` | GET | 读取任务文件 |
| `/api/routines` | GET | Routine 列表 |
| `/api/routines/{id}/trigger` | POST | 手动触发 |
| `/api/routines/{id}/toggle` | POST | 启用/禁用 |
| `/api/routines/{id}` | DELETE | 删除 Routine |
| `/api/routines/{id}/runs` | GET | 运行历史 |
| `/api/gateway/status` | GET | 网关状态（版本、配置、运行时间） |
| `/v1/chat/completions` | POST | OpenAI 兼容 API |
| `/v1/models` | GET | 模型列表 |

### 3.3 流式传输协议

**SSE（Server-Sent Events）：**

```
客户端                          服务器
  │                              │
  │  GET /api/chat/events        │
  │  Authorization: Bearer ...   │
  │─────────────────────────────►│
  │                              │
  │  event: token                │
  │  data: {"content": "你"}     │
  │◄─────────────────────────────│
  │                              │
  │  event: tool_call            │
  │  data: {"tool": "search"}   │
  │◄─────────────────────────────│
  │                              │
  │  event: approval_required    │  ← 工具审批卡片（v0.15+）
  │  data: {"tool": "shell"}    │
  │◄─────────────────────────────│
  │                              │
  │  event: auth_completed       │  ← OAuth 完成通知
  │  data: {"extension": "..."}  │
  │◄─────────────────────────────│
  │                              │
  │  event: done                 │
  │  data: {"usage": {...}}     │
  │◄─────────────────────────────│
```

### 3.4 安全中间件

```rust
// 速率限制器（滑动窗口）
pub struct RateLimiter {
    remaining: AtomicU64,
    window_start: AtomicU64,
    max_requests: u64,         // 聊天: 30/60s, OAuth: 10/60s
    window_secs: u64,
}
```

**安全层配置：**

| 安全机制 | 实现 | 详情 |
|----------|------|------|
| 认证 | Bearer Token | 所有受保护路由通过 `auth_middleware` 验证 |
| CORS | 同源限制 | 仅允许 `localhost` / 绑定 IP 的同端口来源 |
| CSP | Content-Security-Policy | `script-src 'self' cdn.jsdelivr.net cdnjs.cloudflare.com` |
| X-Content-Type-Options | nosniff | 防止 MIME 类型嗅探 |
| X-Frame-Options | DENY | 防止 Clickjacking |
| 速率限制 | 聊天 30/60s, OAuth 10/60s | 滑动窗口原子计数器 |
| 请求体限制 | 10 MB | 支持图片上传 |
| SSE Token 鉴权 | 查询参数 Token | 仅限 SSE 端点使用（v0.15） |
| Webhook 签名 | HMAC-SHA256 Header | v0.17 迁移至 Header |
| HTML 清理 | DOMPurify | 替换正则清理器防 XSS |

### 3.5 国际化（i18n）支持（v0.19）

Web 网关内置简体中文和英语两种语言，静态文件包含：
- `/i18n/index.js` — 语言检测和切换逻辑
- `/i18n/en.js` — 英语翻译
- `/i18n/zh-CN.js` — 简体中文翻译
- `/i18n-app.js` — 应用国际化集成

### 3.6 GatewayState（共享状态）

```rust
pub struct GatewayState {
    pub msg_tx: ...,               // 消息发送通道
    pub sse: SseManager,           // SSE 广播管理
    pub workspace: ...,            // 工作空间
    pub session_manager: ...,      // 会话管理
    pub log_broadcaster: ...,      // 日志广播
    pub extension_manager: ...,    // 扩展管理
    pub tool_registry: ...,        // 工具注册表
    pub store: ...,                // 数据库
    pub job_manager: ...,          // 容器任务管理
    pub skill_registry: ...,       // 技能注册表
    pub skill_catalog: ...,        // 技能目录
    pub routine_engine: ...,       // 定时任务引擎
    pub cost_guard: ...,           // Token 用量和成本追踪
    pub chat_rate_limiter: ...,    // 聊天速率限制
    pub oauth_rate_limiter: ...,   // OAuth 速率限制
    pub active_config: ...,        // 活动配置快照（LLM 后端、模型、渠道）
    pub startup_time: ...,         // 启动时间（计算运行时长）
}
```

### 3.7 新增 UI 特性（v0.19）

| 特性 | 描述 |
|------|------|
| 建议芯片（Suggestion Chips） | 对话后自动展示后续建议选项 |
| 幽灵文本（Ghost Text） | 输入框中显示浅色提示文本 |
| 消息复制按钮 | 悬停时显示复制按钮（纯文本格式） |
| 建议芯片 | LLM 回复后生成 2-3 个跟进建议（SSE: `suggestions`） |
| 幽灵文本 | 输入框显示灰色的 AI 建议文本 |
| 斜杠命令 | 输入 `/` 触发命令菜单（`/undo`、`/model`、`/threads`） |
| 审批请求实时推送 | 无需刷新页面即可看到审批请求 |
| 明暗主题切换 | dark/light/system 三种主题模式 |
| 消息排队合并 | 活跃回合期间发送的消息自动排队并合并 |
| 消息悬浮复制 | 用户/助手消息悬浮复制按钮 |
| 扩展 text setup | 扩展配置模态框支持 text 类型字段 |

## 4. 前端技术栈

| 技术 | 用途 |
|------|------|
| HTML5 + CSS3 | 页面结构和样式（无模板引擎，`include_str!` 内嵌） |
| JavaScript (ES6+) | 前端逻辑（Vanilla JS，无框架） |
| EventSource API | SSE 客户端 |
| WebSocket API | 双向通信 |
| DOMPurify (CDN) | HTML 安全清理 |
| Marked.js (CDN) | Markdown 渲染 |
| highlight.js (CDN) | 代码高亮 |
| Google Fonts | 自定义字体 |

## 5. 安全考量

- **CORS 配置**：严格限制为同源（localhost + 绑定 IP）
- **CSP 策略**：完整 Content-Security-Policy 防止 XSS
- **认证**：Bearer Token + auth_middleware 中间件
- **速率限制**：聊天和 OAuth 端点独立限速
- **XSS 防护**：DOMPurify 替换正则 HTML 清理器（v0.16）
- **SSRF 防护**：Webhook 服务器在配置隧道时默认绑定 loopback（v0.19）；嵌入 base URL 验证防止 SSRF
- **CSP 合规**：移除所有内联事件处理器（v0.19）
- **OAuth 安全**：拒绝格式错误的 `ic2.*` state 参数（`decode_hosted_oauth_state`）

## 6. 与其他子特性的关系

- **多渠道接入**：Web 网关是多渠道之一，共享代理核心
- **并行任务**：任务监控页面实时显示并行任务状态和文件
- **定时任务**：Web UI 提供完整的 Routine 生命周期管理
- **扩展管理**：提供可视化的 WASM 工具和 MCP 安装/认证/激活流程
- **技能系统**：提供 ClawHub 技能搜索、安装和移除界面
- **OpenAI 兼容**：暴露 `/v1/chat/completions` 和 `/v1/models` API
