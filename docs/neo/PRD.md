# SteelClaw — Product Requirements Document

> **Version**: 1.0  
> **Date**: 2026-03-23  
> **Status**: Draft  
> **Base Project**: IronClaw (nearai/ironclaw) — Rust, Axum, Tokio, PostgreSQL + pgvector

---

## P0: 产品愿景与目标

### 愿景

将 IronClaw 从单用户本地 AI 助手改造为 **SteelClaw** — 一个多用户、可弹性伸缩的 AI Agent 服务平台。用户通过 Browser 或桌面客户端接入后台服务，每个用户的 Chat 任务在隔离的 Sandbox/Container 中执行，由统一的 AI Gateway 管理所有 LLM 调用，由 Harness 引擎统一调控多端连接。

### 核心目标

| 编号 | 目标 | 衡量标准 |
|------|------|----------|
| G1 | 多用户并发支持 | 初期 10-50 并发，架构支持水平扩展至 5000+ |
| G2 | 执行隔离 | 每个用户 Chat 在独立 Sandbox 中运行，资源互不干扰 |
| G3 | 统一 AI Gateway | 所有 LLM 调用经过单一网关，100% 可审计、可计费 |
| G4 | 多端接入 | Web SPA + 桌面客户端 (Tauri) 通过 Harness 引擎统一管理 |
| G5 | 弹性伸缩 | Pod/Container 根据负载自动扩缩容，空闲时缩至零 |
| G6 | 可扩展性 | 支持 Skill、MCP Server 动态注册，无需重启服务 |

### 非目标 (v1 不做)

- 多租户组织管理 (Team/Org 层级)
- 真实支付对接 (仅内部额度管理)
- 多人实时协作编辑同一 Chat
- 移动端 App (iOS/Android)
- 自托管模型部署管理 (vLLM/Ollama 编排)

---

## P1: 用户角色与场景

### 角色定义

| 角色 | 描述 | 权限 |
|------|------|------|
| **End User** | 通过 Web 或桌面客户端使用 AI 助手 | Chat、Memory、Skill 使用、个人设置 |
| **Admin** | 平台管理员 | 用户管理、配额设置、系统监控、Skill/MCP 审核 |
| **System** | 自动化组件 (Scheduler, AutoScaler, AI Gateway) | 容器生命周期、限流、审计 |

### 核心用户场景

**场景 1: 用户通过 Web 发起 Chat**
```
User -> Browser -> Harness API (JWT 认证)
  -> Chat Service (创建/恢复会话)
  -> Sandbox Scheduler (分配/复用容器)
  -> User Pod (Agent Loop 执行)
  -> AI Gateway (LLM 调用, 审计记录)
  -> 流式响应 via SSE/WebSocket -> Browser
```

**场景 2: 用户通过桌面客户端发起 Chat**
```
User -> Tauri Desktop -> Harness API (JWT 认证, 同一协议)
  -> (后续流程与 Web 完全一致)
```

**场景 3: 高并发场景下自动扩容**
```
Scheduler 检测到排队任务 > 阈值
  -> AutoScaler 创建新 Pod/Container
  -> 新容器注册到 Scheduler 可用池
  -> 排队任务分配到新容器执行
  -> 空闲超时后容器自动回收
```

**场景 4: Admin 注册新 Skill/MCP Server**
```
Admin -> Admin Panel -> Skill/MCP Registry API
  -> 验证 Skill 元数据和安全策略
  -> 写入 Registry (PG)
  -> 广播更新到所有活跃 Pod
  -> 用户下次 Chat 自动可用新 Skill
```

---

## P2: 功能需求

### F1: Harness Engine (统一接入层)

Harness 引擎是 SteelClaw 的统一入口，负责调控所有客户端连接。

| 子功能 | 描述 | 优先级 |
|--------|------|--------|
| F1.1 认证 | JWT Token 签发与验证；预留 OAuth 2.0 接口 | P0 |
| F1.2 会话管理 | 基于 Redis 的分布式 Session；支持多设备同时在线 | P0 |
| F1.3 协议统一 | REST API + WebSocket/SSE 双通道；Web 和 Desktop 使用同一套 API | P0 |
| F1.4 连接管理 | 心跳检测、断线重连、连接数限制 | P1 |
| F1.5 客户端版本管理 | 最低版本检查、强制更新通知 | P2 |

**认证流程:**
```
POST /api/v1/auth/register   -> 注册 (email + password hash)
POST /api/v1/auth/login      -> 登录 -> 返回 JWT (access_token + refresh_token)
POST /api/v1/auth/refresh    -> 刷新 Token
DELETE /api/v1/auth/logout   -> 注销 (Redis 黑名单)
```

### F2: Multi-tenant Chat Service

将 IronClaw 的单用户 Agent Loop 改造为多租户服务。

| 子功能 | 描述 | 优先级 |
|--------|------|--------|
| F2.1 会话 CRUD | 创建、列表、归档、删除会话 | P0 |
| F2.2 消息处理 | 发送消息 -> 分配 Sandbox -> Agent 执行 -> 流式返回 | P0 |
| F2.3 数据隔离 | 所有查询按 user_id 隔离，用户只能访问自己的数据 | P0 |
| F2.4 上下文管理 | 会话历史加载、上下文窗口管理、Token 预算控制 | P0 |
| F2.5 消息队列 | 用户消息排队，Sandbox 忙时异步处理 | P1 |
| F2.6 会话导出 | 导出为 Markdown/JSON | P2 |

### F3: Sandbox Execution Layer

每个用户的 Chat 任务在隔离容器中执行。

| 子功能 | 描述 | 优先级 |
|--------|------|--------|
| F3.1 容器生命周期 | 创建、启动、停止、销毁容器 | P0 |
| F3.2 任务分配 | 将 Chat 任务路由到可用容器 | P0 |
| F3.3 资源限制 | CPU/Memory/Timeout 硬限制 | P0 |
| F3.4 容器池管理 | 预热池 (warm pool) + 按需创建 | P1 |
| F3.5 自动扩缩容 | 基于队列深度和活跃用户数自动调整容器数量 | P1 |
| F3.6 容器复用 | 同一用户的连续请求复用同一容器 (Session Affinity) | P1 |
| F3.7 孤儿容器回收 | 定期清理超时/断连的容器 (复用 IronClaw SandboxReaper) | P0 |

**容器分配策略:**
```
1. 检查用户是否有活跃容器 -> 复用
2. 检查预热池是否有空闲容器 -> 分配
3. 检查是否达到最大容器数 -> 排队等待
4. 创建新容器 -> 分配
```

### F4: AI Gateway

统一管理所有 LLM API 调用的中心网关。

| 子功能 | 描述 | 优先级 |
|--------|------|--------|
| F4.1 请求代理 | 转发 LLM 请求到上游 Provider (OpenAI, Anthropic, Gemini 等) | P0 |
| F4.2 模型路由 | 根据请求类型/用户配置选择模型；支持 fallback 链 | P0 |
| F4.3 限流 | 按用户/全局的 RPM/TPM 限流 (Token Bucket) | P0 |
| F4.4 配额管理 | 每用户 Token 配额，超额拒绝或降级 | P0 |
| F4.5 用量统计 | 按用户/模型/时间维度统计 Token 用量和费用 | P0 |
| F4.6 审计日志 | 记录每次 LLM 调用的元数据 (不含完整 prompt) | P0 |
| F4.7 流式支持 | 透传 SSE 流式响应，逐 token 转发 | P0 |
| F4.8 重试与熔断 | Provider 故障时自动重试或切换备用 Provider | P1 |
| F4.9 A/B 测试 | 按比例分流到不同模型，对比效果 | P2 |
| F4.10 缓存 | 相同 prompt 的响应缓存 (可选, 需考虑隐私) | P2 |

**AI Gateway 数据流:**
```
Sandbox Pod -> AI Gateway
  -> Auth (验证 Pod 身份 + 用户配额)
  -> Rate Limiter (检查 RPM/TPM)
  -> Model Router (选择 Provider + Model)
  -> Upstream LLM API
  -> Response -> Audit Logger -> Usage Counter -> Pod
```

### F5: Skill & MCP Registry

支持动态注册和管理 Skill 与 MCP Server。

| 子功能 | 描述 | 优先级 |
|--------|------|--------|
| F5.1 Skill 注册 | 上传/注册 SKILL.md 格式的 Skill | P0 |
| F5.2 MCP Server 注册 | 注册 MCP Server 连接信息和工具清单 | P0 |
| F5.3 版本管理 | Skill/MCP 版本追踪，支持回滚 | P1 |
| F5.4 权限控制 | Admin 审核后才能全局启用；用户可自行启用/禁用 | P1 |
| F5.5 热更新 | 注册后广播到活跃 Pod，无需重启 | P1 |
| F5.6 Marketplace | 用户可浏览和安装社区 Skill (未来) | P2 |

### F6: Memory & Workspace (多租户)

将 IronClaw 的 Workspace 模块改造为多租户持久化记忆。

| 子功能 | 描述 | 优先级 |
|--------|------|--------|
| F6.1 文档 CRUD | 按用户隔离的 Memory Document 读写 | P0 |
| F6.2 混合搜索 | FTS + Vector 搜索 (复用现有 pgvector 方案) | P0 |
| F6.3 身份文件 | 跨会话的用户偏好和 Agent 个性配置 | P1 |
| F6.4 存储配额 | 每用户存储空间限制 | P1 |

### F7: Web SPA 前端

全新的 React SPA 前端，替代 IronClaw 内嵌的简易 Web UI。

| 子功能 | 描述 | 优先级 |
|--------|------|--------|
| F7.1 登录/注册 | JWT 认证 UI | P0 |
| F7.2 Chat 界面 | 流式消息显示、Markdown 渲染、代码高亮 | P0 |
| F7.3 会话管理 | 会话列表、搜索、归档 | P0 |
| F7.4 Memory 浏览 | 查看和编辑 Memory Documents | P1 |
| F7.5 设置面板 | 模型选择、Skill 管理、个人偏好 | P1 |
| F7.6 Admin Dashboard | 用户管理、系统监控、用量统计 | P1 |

### F8: Tauri 桌面客户端

基于 Tauri 2.0 的桌面客户端，复用 Web SPA 的 UI 代码。

| 子功能 | 描述 | 优先级 |
|--------|------|--------|
| F8.1 核心 Chat | 与 Web 版功能一致的 Chat 体验 | P0 |
| F8.2 系统托盘 | 后台运行、快捷唤起 | P1 |
| F8.3 本地文件访问 | 读取本地文件作为 Chat 上下文 | P1 |
| F8.4 离线缓存 | 会话历史本地缓存，断网可查看 | P2 |

---

## P3: 非功能需求

### 性能

| 指标 | 目标 |
|------|------|
| API 响应延迟 (P99) | < 200ms (不含 LLM 调用) |
| Chat 首 Token 延迟 | < 2s (含容器分配) |
| 容器冷启动时间 | < 5s (预热池命中 < 500ms) |
| 并发 WebSocket 连接 | 单节点 10,000+ |
| 数据库查询 (P99) | < 50ms |

### 安全

| 要求 | 描述 |
|------|------|
| 传输加密 | 全链路 TLS (HTTPS/WSS) |
| 数据隔离 | 行级安全 (RLS) 或查询级 tenant_id 过滤 |
| 密钥管理 | 用户密钥 AES-256-GCM 加密存储，运行时注入 |
| 容器隔离 | 非 root 运行、网络策略限制、资源 cgroup 限制 |
| 注入防御 | 复用 IronClaw Safety 层 (prompt injection detection) |
| 审计 | 所有 LLM 调用、管理操作可追溯 |

### 可用性

| 要求 | 目标 |
|------|------|
| 服务可用性 | 99.9% (单月停机 < 43 分钟) |
| 数据持久性 | PostgreSQL WAL + 定期备份 |
| 故障恢复 | 容器故障自动重启，会话状态可恢复 |
| 零停机部署 | 滚动更新，无中断 |

### 可观测性

| 组件 | 方案 |
|------|------|
| Metrics | Prometheus + Grafana |
| Logging | 结构化 JSON 日志 -> 集中收集 |
| Tracing | OpenTelemetry 分布式追踪 |
| Alerting | 基于 Metrics 的告警规则 |

---

## P4: 数据模型设计 (概要)

### 新增表 (在 IronClaw 现有 schema 基础上扩展)

```
users                  -- 用户账户
user_tokens            -- JWT refresh token 管理
user_quotas            -- 用户配额 (Token 限额, 存储限额)
user_settings          -- 用户偏好设置

ai_gateway_logs        -- LLM 调用审计日志
ai_usage_daily         -- 每日用量汇总 (按用户/模型)
ai_rate_limits         -- 限流配置

sandbox_instances      -- 活跃容器实例追踪
sandbox_pool_config    -- 容器池配置 (预热数, 最大数)

skill_registry         -- 已注册 Skill
mcp_server_registry    -- 已注册 MCP Server
user_skill_preferences -- 用户启用的 Skill
```

### 现有表改造

```
conversations          -- 添加 tenant_id 列, 添加 RLS 策略
conversation_messages  -- 继承 conversation 的租户隔离
agent_jobs             -- 添加 tenant_id, sandbox_instance_id
memory_documents       -- user_id 已存在, 加强索引
memory_chunks          -- 无需改动
llm_calls              -- 关联 ai_gateway_logs
settings               -- 改为按 user_id 隔离
```

详细 schema 见 [SCHEMA.md](./SCHEMA.md)。

---

## P5: API 设计概要

所有 API 遵循 RESTful 规范，版本化前缀 `/api/v1/`。

### 端点分组

| 分组 | 前缀 | 描述 |
|------|------|------|
| Auth | `/api/v1/auth/` | 注册、登录、Token 刷新 |
| Chat | `/api/v1/chat/` | 会话和消息管理 |
| Memory | `/api/v1/memory/` | Memory Document CRUD + 搜索 |
| Skills | `/api/v1/skills/` | Skill 浏览、启用/禁用 |
| MCP | `/api/v1/mcp/` | MCP Server 管理 |
| Admin | `/api/v1/admin/` | 用户管理、系统配置、监控 |
| Gateway | `/internal/gateway/` | AI Gateway 内部 API (Pod -> Gateway) |
| WebSocket | `/ws/v1/chat/{session_id}` | 实时消息流 |
| SSE | `/api/v1/chat/{session_id}/stream` | SSE 消息流 (备选) |

详细 API 规格见 [API.md](./API.md)。

---

## P6: 里程碑与优先级

### Phase 1: Foundation (4-6 weeks)

**目标**: 核心后端服务化，单节点可运行

- [ ] 多租户数据库 schema 迁移
- [ ] 用户认证服务 (JWT)
- [ ] Harness Engine API 骨架
- [ ] Chat Service (复用 IronClaw Agent Loop)
- [ ] 基础 Sandbox Scheduler (Docker)
- [ ] AI Gateway MVP (代理 + 审计)

### Phase 2: Clients (3-4 weeks)

**目标**: Web 和桌面客户端可用

- [ ] React SPA 前端 (Chat + Auth)
- [ ] Tauri 桌面客户端壳
- [ ] WebSocket/SSE 流式传输
- [ ] Memory 浏览 UI

### Phase 3: Scale (3-4 weeks)

**目标**: 生产级弹性伸缩

- [ ] Kubernetes 部署配置
- [ ] 自动扩缩容策略
- [ ] 容器预热池
- [ ] AI Gateway 限流 + 配额
- [ ] 监控与告警

### Phase 4: Ecosystem (2-3 weeks)

**目标**: 可扩展生态

- [ ] Skill Registry 完整实现
- [ ] MCP Server 动态注册
- [ ] Admin Dashboard
- [ ] 用量统计与计费报表

### Phase 5: Hardening (持续)

- [ ] 安全审计
- [ ] 性能优化
- [ ] OAuth 2.0 集成
- [ ] E2E 测试覆盖
