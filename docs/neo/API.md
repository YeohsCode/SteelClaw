# SteelClaw — API Specification

> **Version**: 1.0  
> **Date**: 2026-03-23  
> **Base URL**: `https://{host}/api/v1`  
> **Protocol**: HTTPS + WSS  
> **Auth**: Bearer JWT (unless noted)

---

## 通用约定

### 认证

所有 API (除 Auth 组) 需要在 Header 中携带 JWT:
```
Authorization: Bearer <access_token>
```

### 响应格式

**成功响应:**
```json
{
  "data": { ... },
  "meta": {
    "request_id": "uuid",
    "timestamp": "2026-03-23T10:00:00Z"
  }
}
```

**列表响应 (带分页):**
```json
{
  "data": [ ... ],
  "meta": {
    "request_id": "uuid",
    "timestamp": "2026-03-23T10:00:00Z"
  },
  "pagination": {
    "page": 1,
    "per_page": 20,
    "total": 150,
    "total_pages": 8
  }
}
```

**错误响应:**
```json
{
  "error": {
    "code": "QUOTA_EXCEEDED",
    "message": "Monthly token quota exceeded. Upgrade your plan or wait for reset.",
    "details": {
      "limit": 1000000,
      "used": 1000001,
      "resets_at": "2026-04-01T00:00:00Z"
    }
  },
  "meta": {
    "request_id": "uuid",
    "timestamp": "2026-03-23T10:00:00Z"
  }
}
```

### 错误码

| HTTP Status | Error Code | 描述 |
|-------------|------------|------|
| 400 | `INVALID_REQUEST` | 请求参数无效 |
| 401 | `UNAUTHORIZED` | 未认证或 Token 过期 |
| 403 | `FORBIDDEN` | 无权限访问该资源 |
| 404 | `NOT_FOUND` | 资源不存在 |
| 409 | `CONFLICT` | 资源冲突 (如邮箱已注册) |
| 422 | `VALIDATION_ERROR` | 请求体验证失败 |
| 429 | `RATE_LIMITED` | 请求频率超限 |
| 429 | `QUOTA_EXCEEDED` | 配额超限 |
| 500 | `INTERNAL_ERROR` | 服务器内部错误 |
| 503 | `SERVICE_UNAVAILABLE` | 服务暂不可用 |

### 分页参数

| 参数 | 类型 | 默认 | 描述 |
|------|------|------|------|
| `page` | int | 1 | 页码 |
| `per_page` | int | 20 | 每页条数 (max: 100) |

---

## 1. Auth — 认证

> 前缀: `/api/v1/auth`  
> 认证: 无 (公开端点)

### POST /auth/register

注册新用户。

**Request:**
```json
{
  "email": "user@example.com",
  "password": "SecureP@ss123",
  "display_name": "Alice"
}
```

**Response (201):**
```json
{
  "data": {
    "user": {
      "id": "uuid",
      "email": "user@example.com",
      "display_name": "Alice",
      "role": "user",
      "created_at": "2026-03-23T10:00:00Z"
    },
    "tokens": {
      "access_token": "eyJ...",
      "refresh_token": "eyJ...",
      "expires_in": 3600
    }
  }
}
```

**Errors:** `CONFLICT` (邮箱已注册), `VALIDATION_ERROR` (密码太弱)

### POST /auth/login

用户登录。

**Request:**
```json
{
  "email": "user@example.com",
  "password": "SecureP@ss123",
  "device_info": "web"
}
```

**Response (200):**
```json
{
  "data": {
    "user": {
      "id": "uuid",
      "email": "user@example.com",
      "display_name": "Alice",
      "role": "user"
    },
    "tokens": {
      "access_token": "eyJ...",
      "refresh_token": "eyJ...",
      "expires_in": 3600
    }
  }
}
```

**Errors:** `UNAUTHORIZED` (邮箱或密码错误)

### POST /auth/refresh

刷新 Access Token。

**Request:**
```json
{
  "refresh_token": "eyJ..."
}
```

**Response (200):**
```json
{
  "data": {
    "access_token": "eyJ...",
    "refresh_token": "eyJ...",
    "expires_in": 3600
  }
}
```

**Errors:** `UNAUTHORIZED` (Refresh Token 无效或已过期)

### DELETE /auth/logout

注销当前 Session (需认证)。

**Response (204):** No content.

### GET /auth/me

获取当前用户信息 (需认证)。

**Response (200):**
```json
{
  "data": {
    "id": "uuid",
    "email": "user@example.com",
    "display_name": "Alice",
    "role": "user",
    "quota": {
      "plan": "free",
      "monthly_token_limit": 1000000,
      "monthly_tokens_used": 250000,
      "token_reset_at": "2026-04-01T00:00:00Z"
    },
    "created_at": "2026-03-23T10:00:00Z"
  }
}
```

---

## 2. Chat — 会话与消息

> 前缀: `/api/v1/chat`  
> 认证: 必须

### GET /chat/conversations

列出当前用户的会话。

**Query Parameters:**
| 参数 | 类型 | 描述 |
|------|------|------|
| `archived` | bool | 是否包含已归档会话 (默认 false) |
| `search` | string | 搜索会话标题 |
| `page`, `per_page` | int | 分页 |

**Response (200):**
```json
{
  "data": [
    {
      "id": "uuid",
      "title": "Help me debug this Rust code",
      "channel": "web",
      "archived": false,
      "message_count": 12,
      "last_activity": "2026-03-23T09:30:00Z",
      "created_at": "2026-03-23T08:00:00Z"
    }
  ],
  "pagination": { ... }
}
```

### POST /chat/conversations

创建新会话。

**Request:**
```json
{
  "title": "New conversation",
  "model": "claude-sonnet-4",
  "system_prompt": "You are a helpful assistant."
}
```

**Response (201):**
```json
{
  "data": {
    "id": "uuid",
    "title": "New conversation",
    "model": "claude-sonnet-4",
    "created_at": "2026-03-23T10:00:00Z"
  }
}
```

### GET /chat/conversations/{id}

获取会话详情 (含最近消息)。

**Response (200):**
```json
{
  "data": {
    "id": "uuid",
    "title": "Help me debug this Rust code",
    "model": "claude-sonnet-4",
    "messages": [
      {
        "id": "uuid",
        "role": "user",
        "content": "Why does this code panic?",
        "created_at": "2026-03-23T08:00:00Z"
      },
      {
        "id": "uuid",
        "role": "assistant",
        "content": "The panic occurs because...",
        "created_at": "2026-03-23T08:00:05Z",
        "metadata": {
          "model": "claude-sonnet-4",
          "input_tokens": 150,
          "output_tokens": 300
        }
      }
    ]
  }
}
```

### DELETE /chat/conversations/{id}

删除会话及所有消息。

**Response (204):** No content.

### PATCH /chat/conversations/{id}

更新会话 (标题、归档状态)。

**Request:**
```json
{
  "title": "Rust debugging session",
  "archived": true
}
```

**Response (200):** Updated conversation object.

### POST /chat/conversations/{id}/messages

发送消息并获取 AI 响应。

**Request:**
```json
{
  "content": "Explain this error message: thread 'main' panicked at...",
  "attachments": []
}
```

**Response (202):** 消息已接受，通过 SSE/WebSocket 接收流式响应。
```json
{
  "data": {
    "message_id": "uuid",
    "status": "processing",
    "stream_url": "/api/v1/chat/conversations/{id}/stream"
  }
}
```

### GET /chat/conversations/{id}/stream

SSE 端点，接收流式 AI 响应。

**SSE Events:**
```
event: message_start
data: {"message_id": "uuid", "model": "claude-sonnet-4"}

event: content_delta
data: {"delta": "The error occurs because "}

event: content_delta
data: {"delta": "the variable `x` is moved..."}

event: tool_use
data: {"tool": "read_file", "input": {"path": "src/main.rs"}, "status": "running"}

event: tool_result
data: {"tool": "read_file", "output": "fn main() { ... }"}

event: message_end
data: {"message_id": "uuid", "usage": {"input_tokens": 150, "output_tokens": 300}}

event: error
data: {"code": "QUOTA_EXCEEDED", "message": "..."}
```

---

## 3. Memory — 持久化记忆

> 前缀: `/api/v1/memory`  
> 认证: 必须

### GET /memory/documents

列出 Memory Documents。

**Query Parameters:**
| 参数 | 类型 | 描述 |
|------|------|------|
| `path_prefix` | string | 路径前缀过滤 (如 `context/`) |
| `search` | string | 全文搜索 |
| `page`, `per_page` | int | 分页 |

**Response (200):**
```json
{
  "data": [
    {
      "id": "uuid",
      "path": "context/vision.md",
      "content_preview": "Our product vision is...",
      "updated_at": "2026-03-23T09:00:00Z"
    }
  ]
}
```

### GET /memory/documents/{id}

获取完整文档内容。

### PUT /memory/documents

创建或更新文档 (upsert by path)。

**Request:**
```json
{
  "path": "context/vision.md",
  "content": "# Product Vision\n\nOur goal is to..."
}
```

### DELETE /memory/documents/{id}

删除文档。

### POST /memory/search

混合搜索 (FTS + Vector)。

**Request:**
```json
{
  "query": "deployment strategy",
  "limit": 10,
  "search_type": "hybrid"
}
```

**Response (200):**
```json
{
  "data": [
    {
      "document_id": "uuid",
      "path": "notes/deployment.md",
      "chunk_content": "Our deployment strategy involves...",
      "score": 0.85,
      "search_type": "vector"
    }
  ]
}
```

---

## 4. Skills — Skill 管理

> 前缀: `/api/v1/skills`  
> 认证: 必须

### GET /skills

列出可用 Skill。

**Query Parameters:**
| 参数 | 类型 | 描述 |
|------|------|------|
| `category` | string | 分类过滤 |
| `search` | string | 搜索 |
| `enabled_only` | bool | 仅显示用户已启用的 |

**Response (200):**
```json
{
  "data": [
    {
      "id": "uuid",
      "name": "code-review",
      "description": "Automated code review with best practices",
      "version": "1.2.0",
      "category": "coding",
      "enabled": true,
      "author": "steelclaw-team"
    }
  ]
}
```

### POST /skills/{id}/enable

启用 Skill。

### POST /skills/{id}/disable

禁用 Skill。

### GET /skills/{id}

获取 Skill 详情 (含完整 SKILL.md 内容)。

---

## 5. MCP — MCP Server 管理

> 前缀: `/api/v1/mcp`  
> 认证: 必须

### GET /mcp/servers

列出可用 MCP Server。

**Response (200):**
```json
{
  "data": [
    {
      "id": "uuid",
      "name": "github",
      "description": "GitHub API integration",
      "transport": "stdio",
      "health_status": "healthy",
      "tools": [
        {"name": "create_issue", "description": "Create a GitHub issue"},
        {"name": "list_prs", "description": "List pull requests"}
      ],
      "enabled": true
    }
  ]
}
```

### POST /mcp/servers

注册新 MCP Server (Admin only)。

**Request:**
```json
{
  "name": "custom-db",
  "description": "Custom database tool server",
  "transport": "stdio",
  "command": "npx",
  "args": ["-y", "@my-org/db-mcp-server"],
  "env_vars": {
    "DB_URL": "postgres://..."
  }
}
```

### POST /mcp/servers/{id}/enable

用户启用 MCP Server。

### POST /mcp/servers/{id}/disable

用户禁用 MCP Server。

### POST /mcp/servers/{id}/health-check

触发健康检查 (Admin only)。

---

## 6. Admin — 管理接口

> 前缀: `/api/v1/admin`  
> 认证: 必须 (role = admin)

### GET /admin/users

列出所有用户。

**Query Parameters:** `search`, `status`, `role`, `page`, `per_page`

**Response (200):**
```json
{
  "data": [
    {
      "id": "uuid",
      "email": "user@example.com",
      "display_name": "Alice",
      "role": "user",
      "status": "active",
      "quota": {
        "plan": "free",
        "monthly_tokens_used": 250000,
        "monthly_token_limit": 1000000
      },
      "last_login_at": "2026-03-23T09:00:00Z",
      "created_at": "2026-03-20T10:00:00Z"
    }
  ]
}
```

### PATCH /admin/users/{id}

更新用户 (角色、状态、配额)。

**Request:**
```json
{
  "role": "admin",
  "status": "active",
  "quota": {
    "plan": "pro",
    "monthly_token_limit": 5000000,
    "max_concurrent_sandboxes": 5
  }
}
```

### GET /admin/stats

系统统计概览。

**Response (200):**
```json
{
  "data": {
    "users": {
      "total": 150,
      "active_today": 42,
      "new_this_week": 12
    },
    "sandboxes": {
      "active": 15,
      "warm_pool": 5,
      "max_capacity": 100
    },
    "ai_usage": {
      "today": {
        "requests": 1250,
        "input_tokens": 5000000,
        "output_tokens": 2500000,
        "estimated_cost_usd": 12.50
      },
      "this_month": {
        "requests": 35000,
        "total_cost_usd": 350.00
      }
    },
    "system": {
      "cpu_usage_percent": 45,
      "memory_usage_percent": 62,
      "db_connections_active": 25,
      "db_connections_max": 100
    }
  }
}
```

### GET /admin/ai-usage

AI 用量详细报表。

**Query Parameters:**
| 参数 | 类型 | 描述 |
|------|------|------|
| `user_id` | uuid | 按用户过滤 |
| `provider` | string | 按 Provider 过滤 |
| `model` | string | 按模型过滤 |
| `date_from` | date | 开始日期 |
| `date_to` | date | 结束日期 |
| `group_by` | string | 分组: `user`, `model`, `day` |

### GET /admin/sandboxes

活跃 Sandbox 列表。

**Response (200):**
```json
{
  "data": [
    {
      "id": "uuid",
      "user_id": "uuid",
      "user_email": "alice@example.com",
      "container_id": "abc123",
      "status": "busy",
      "cpu_limit": "1",
      "memory_limit": "512Mi",
      "current_job_id": "uuid",
      "last_activity": "2026-03-23T09:55:00Z",
      "created_at": "2026-03-23T09:00:00Z"
    }
  ]
}
```

### DELETE /admin/sandboxes/{id}

强制停止并销毁 Sandbox。

---

## 7. WebSocket — 实时通信

> 端点: `wss://{host}/ws/v1/chat`  
> 认证: 连接时通过 query param `?token=<access_token>` 或首条消息认证

### 连接流程

```
Client -> WSS /ws/v1/chat?token=<jwt>
Server -> { "type": "connected", "user_id": "uuid" }

Client -> { "type": "subscribe", "conversation_id": "uuid" }
Server -> { "type": "subscribed", "conversation_id": "uuid" }

Client -> { "type": "message", "conversation_id": "uuid", "content": "Hello" }
Server -> { "type": "message_ack", "message_id": "uuid" }
Server -> { "type": "stream_start", "message_id": "uuid", "model": "..." }
Server -> { "type": "stream_delta", "message_id": "uuid", "delta": "Hi! " }
Server -> { "type": "stream_delta", "message_id": "uuid", "delta": "How can I..." }
Server -> { "type": "stream_end", "message_id": "uuid", "usage": {...} }
```

### 消息类型 (Client -> Server)

| Type | 描述 |
|------|------|
| `subscribe` | 订阅会话的实时更新 |
| `unsubscribe` | 取消订阅 |
| `message` | 发送聊天消息 |
| `cancel` | 取消正在进行的 AI 响应 |
| `ping` | 心跳 |

### 消息类型 (Server -> Client)

| Type | 描述 |
|------|------|
| `connected` | 连接成功 |
| `subscribed` | 订阅成功 |
| `message_ack` | 消息已接收 |
| `stream_start` | AI 响应开始 |
| `stream_delta` | AI 响应增量内容 |
| `stream_end` | AI 响应结束 |
| `tool_use` | Agent 正在使用工具 |
| `tool_result` | 工具执行结果 |
| `error` | 错误通知 |
| `pong` | 心跳响应 |

---

## 8. Internal — 内部 API

> 前缀: `/internal`  
> 认证: Pod Token (由 Scheduler 签发)

这些 API 仅供 Sandbox Pod 和内部服务调用，不暴露给外部。

### POST /internal/gateway/v1/chat/completions

AI Gateway 的 LLM 代理端点 (OpenAI-compatible 格式)。

**Request Headers:**
```
Authorization: Bearer <pod_token>
X-User-Id: <user_uuid>
X-Conversation-Id: <conversation_uuid>
X-Sandbox-Id: <sandbox_uuid>
```

**Request Body:** OpenAI Chat Completions API 格式
```json
{
  "model": "claude-sonnet-4",
  "messages": [
    {"role": "system", "content": "..."},
    {"role": "user", "content": "..."}
  ],
  "stream": true
}
```

**Response:** OpenAI-compatible SSE stream 或 JSON response。

### POST /internal/scheduler/v1/sandbox/allocate

请求分配 Sandbox 容器。

**Request:**
```json
{
  "user_id": "uuid",
  "job_id": "uuid",
  "resource_requirements": {
    "cpu": "1",
    "memory": "512Mi",
    "timeout_secs": 300
  }
}
```

**Response (200):**
```json
{
  "sandbox_id": "uuid",
  "container_id": "abc123",
  "status": "ready",
  "endpoint": "http://sandbox-abc123:8080"
}
```

### POST /internal/scheduler/v1/sandbox/{id}/release

释放 Sandbox 容器 (标记为空闲或销毁)。

### POST /internal/scheduler/v1/sandbox/{id}/heartbeat

Sandbox 心跳上报。

---

## 9. 速率限制 Headers

所有 API 响应包含速率限制信息:

```
X-RateLimit-Limit: 60
X-RateLimit-Remaining: 45
X-RateLimit-Reset: 1711180800
X-Quota-Limit: 1000000
X-Quota-Used: 250000
X-Quota-Reset: 2026-04-01T00:00:00Z
```
