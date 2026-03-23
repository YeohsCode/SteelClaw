# SteelClaw — Technical Implementation Plan

> **Version**: 1.0  
> **Date**: 2026-03-23  
> **Base**: IronClaw v0.19.0 (Rust 1.92, Axum 0.8, Tokio, PostgreSQL 16 + pgvector)

---

## 1. 技术栈选型

### 后端

| 组件 | 技术 | 版本 | 选型理由 |
|------|------|------|----------|
| 语言 | Rust | 1.92+ | 复用 IronClaw 全部代码资产；内存安全、高并发性能 |
| HTTP 框架 | Axum | 0.8 | 已有大量 handler 代码；Tower 中间件生态 |
| 异步运行时 | Tokio | 1.x | IronClaw 已深度依赖 |
| 数据库 | PostgreSQL + pgvector | 16 | 已有 13 个 migration；向量搜索能力 |
| 连接池 | deadpool-postgres | 0.14 | 已在使用 |
| 缓存/消息 | Redis | 7.x | Session 存储、Pub/Sub 消息分发、限流计数器、分布式锁 |
| 序列化 | serde + serde_json | 1.x | Rust 生态标准 |
| LLM 抽象 | rig-core | 0.30 | 已深度集成，支持多 Provider |
| WASM 运行时 | wasmtime | 28 | 工具沙箱执行 |
| 容器管理 | bollard | 0.18 | Docker API 客户端，已在使用 |
| 认证 | jsonwebtoken | latest | JWT 签发/验证；轻量级 |
| 密码哈希 | argon2 | latest | 抗 GPU 暴力破解 |
| 可观测性 | tracing + OpenTelemetry | 0.1 / latest | 已有 tracing 基础，扩展为分布式追踪 |

### 前端

| 组件 | 技术 | 选型理由 |
|------|------|----------|
| Web SPA | React 19 + TypeScript 5 | 生态成熟，组件丰富 |
| 构建工具 | Vite 6 | 快速 HMR，ESM 原生 |
| 状态管理 | Zustand | 轻量，TypeScript 友好 |
| UI 组件 | shadcn/ui + Tailwind CSS 4 | 可定制、现代设计 |
| HTTP 客户端 | ky (fetch wrapper) | 轻量，支持 SSE |
| 桌面客户端 | Tauri 2.0 | 共享 Web 代码，Rust 后端一致 |

### 基础设施

| 组件 | 技术 | 选型理由 |
|------|------|----------|
| 容器 (Dev) | Docker Compose | 本地开发一键启动 |
| 容器 (Prod) | Kubernetes | 自动扩缩容、滚动更新 |
| CI/CD | GitHub Actions | 已有 workflow 基础 |
| 镜像仓库 | GitHub Container Registry | 与代码仓库集成 |

---

## 2. 服务拆分方案

### 从单体到服务

IronClaw 是单进程单体架构。SteelClaw 拆分为 **5 个独立可部署的服务** + **1 个共享库**：

```
steelclaw/
├── crates/
│   ├── steelclaw-core/          # 共享核心库 (从 IronClaw src/ 提取)
│   ├── steelclaw-harness/       # Harness Engine 服务
│   ├── steelclaw-chat/          # Chat Service
│   ├── steelclaw-gateway/       # AI Gateway 服务
│   ├── steelclaw-scheduler/     # Sandbox Scheduler 服务
│   └── steelclaw-safety/        # 安全库 (从 ironclaw_safety 迁移)
├── frontend/
│   ├── web/                     # React SPA
│   └── desktop/                 # Tauri 壳
├── migrations/                  # PG migrations (扩展自 IronClaw)
├── deploy/
│   ├── docker-compose.yml       # 开发环境
│   ├── docker-compose.prod.yml  # 生产 Docker Compose
│   └── k8s/                     # Kubernetes manifests
├── docs/neo/                    # 本文档所在目录
├── Cargo.toml                   # Workspace root
└── Dockerfile.*                 # 各服务 Dockerfile
```

### 服务职责与通信

```
┌─────────────────────────────────────────────────────────────────────┐
│                        steelclaw-harness                            │
│  (统一入口: REST API + WebSocket/SSE)                                │
│  - JWT 认证/授权                                                     │
│  - 会话管理 (Redis)                                                  │
│  - 请求路由到下游服务                                                  │
│  - 客户端版本检查                                                     │
│  端口: 8080 (HTTP) / 8081 (WS)                                      │
└────────┬──────────────┬──────────────┬──────────────────────────────┘
         │              │              │
    ┌────▼────┐   ┌─────▼─────┐  ┌────▼──────────┐
    │  Chat   │   │  Memory   │  │ Skill/MCP     │
    │ Service │   │ (内嵌于   │  │ Registry      │
    │         │   │  Harness) │  │ (内嵌于Harness)│
    └────┬────┘   └───────────┘  └───────────────┘
         │
    ┌────▼──────────┐
    │   Scheduler   │
    │ (容器编排)      │
    └────┬──────────┘
         │
    ┌────▼──────────┐     ┌──────────────┐
    │  User Pod 1   │────▶│  AI Gateway  │──▶ OpenAI / Anthropic / ...
    │  User Pod 2   │────▶│  (LLM 代理)  │
    │  User Pod N   │────▶│              │
    └───────────────┘     └──────────────┘
```

**服务间通信:**
- Harness <-> Chat Service: gRPC (内部高性能) 或 HTTP (初期简化)
- Chat Service <-> Scheduler: HTTP API (容器管理)
- User Pod <-> AI Gateway: HTTP (LLM 请求代理)
- 所有服务 <-> PostgreSQL: 直连 (deadpool 连接池)
- 所有服务 <-> Redis: 直连 (Session, Pub/Sub)

> **初期简化策略**: Phase 1 中 Harness、Chat Service、Memory、Skill Registry 可以作为同一个进程的不同模块运行 (类似 IronClaw 单体)，通过 feature flag 控制。待稳定后再拆分为独立服务。

---

## 3. 核心代码路径映射 (IronClaw -> SteelClaw)

### 3.1 steelclaw-core (共享核心库)

从 IronClaw `src/` 提取的可复用模块：

| SteelClaw 模块 | IronClaw 源 | 改造要点 |
|----------------|-------------|----------|
| `core::agent` | `src/agent/agentic_loop.rs`, `agent_loop.rs`, `router.rs`, `dispatcher.rs` | 添加 `tenant_id` 参数贯穿调用链 |
| `core::llm` | `src/llm/provider.rs`, `config.rs`, `models.rs`, `retry.rs`, `failover.rs` | 提取为独立库，移除硬编码配置 |
| `core::tools` | `src/tools/registry.rs`, `execute.rs`, `tool.rs`, `schema_validator.rs` | 工具注册改为从 DB 加载 |
| `core::safety` | `crates/ironclaw_safety/`, `src/safety/` | 直接复用，无需大改 |
| `core::workspace` | `src/workspace/` | 所有查询添加 `user_id` 过滤 |
| `core::skills` | `src/skills/registry.rs`, `parser.rs`, `catalog.rs`, `selector.rs` | 注册源从文件系统改为 DB |
| `core::context` | `src/context/` | 添加租户隔离 |
| `core::history` | `src/history/` | 添加租户隔离 |
| `core::estimation` | `src/estimation/` | 直接复用 |
| `core::hooks` | `src/hooks/` | 直接复用 |

### 3.2 steelclaw-harness (Harness Engine)

新建服务，部分复用 IronClaw Web Gateway 代码：

| 模块 | IronClaw 源 | 改造要点 |
|------|-------------|----------|
| `harness::auth` | 新建 | JWT 签发/验证、用户注册/登录 |
| `harness::session` | 新建 | Redis Session 管理 |
| `harness::api::chat` | `src/channels/web/handlers/chat.rs` | 改为多租户，路由到 Chat Service |
| `harness::api::memory` | `src/channels/web/handlers/memory.rs` | 添加 user_id 隔离 |
| `harness::api::skills` | `src/channels/web/handlers/skills.rs` | 添加权限控制 |
| `harness::api::extensions` | `src/channels/web/handlers/extensions.rs` | MCP 管理 API |
| `harness::api::settings` | `src/channels/web/handlers/settings.rs` | 按用户隔离 |
| `harness::api::admin` | 新建 | 用户管理、系统监控 |
| `harness::ws` | `src/channels/web/ws.rs` | 多租户 WebSocket 连接管理 |
| `harness::sse` | `src/channels/web/sse.rs` | 多租户 SSE 流 |
| `harness::middleware` | `src/channels/web/auth.rs` | JWT 中间件替换 Token 认证 |

### 3.3 steelclaw-chat (Chat Service)

核心 Agent 执行服务：

| 模块 | IronClaw 源 | 改造要点 |
|------|-------------|----------|
| `chat::service` | `src/agent/mod.rs`, `agent_loop.rs` | 从 Channel 驱动改为 API 驱动 |
| `chat::session` | `src/agent/session.rs`, `session_manager.rs` | 多用户会话管理 |
| `chat::scheduler` | `src/agent/scheduler.rs` | 任务调度，对接 Sandbox Scheduler |
| `chat::compaction` | `src/agent/compaction.rs` | 直接复用 |
| `chat::cost_guard` | `src/agent/cost_guard.rs` | 按用户独立计费 |
| `chat::self_repair` | `src/agent/self_repair.rs` | 直接复用 |

### 3.4 steelclaw-gateway (AI Gateway)

新建服务，部分复用 IronClaw LLM 模块：

| 模块 | IronClaw 源 | 改造要点 |
|------|-------------|----------|
| `gateway::proxy` | `src/worker/proxy_llm.rs` | 扩展为完整代理层 |
| `gateway::router` | `src/llm/smart_routing.rs`, `failover.rs` | 多模型路由 + fallback |
| `gateway::rate_limiter` | 新建 | Redis Token Bucket 限流 |
| `gateway::quota` | 新建 | 用户配额管理 |
| `gateway::billing` | `src/llm/costs.rs` | 扩展为完整计费系统 |
| `gateway::audit` | 新建 | 调用审计日志 |
| `gateway::circuit_breaker` | `src/llm/circuit_breaker.rs` | 直接复用 |
| `gateway::cache` | `src/llm/response_cache.rs` | 扩展为 Redis 缓存 |

### 3.5 steelclaw-scheduler (Sandbox Scheduler)

容器编排服务：

| 模块 | IronClaw 源 | 改造要点 |
|------|-------------|----------|
| `scheduler::manager` | `src/orchestrator/job_manager.rs` | 多租户容器管理 |
| `scheduler::container` | `src/sandbox/container.rs`, `manager.rs` | 容器池 + 预热 |
| `scheduler::reaper` | `src/orchestrator/reaper.rs` | 直接复用 |
| `scheduler::autoscaler` | 新建 | 基于指标的自动扩缩容 |
| `scheduler::api` | `src/orchestrator/api.rs` | 扩展容器分配 API |
| `scheduler::auth` | `src/orchestrator/auth.rs` | Pod 身份认证 |

---

## 4. 代码规范红线

### 4.1 安全红线 (违反即阻塞合并)

| 编号 | 规则 | 检查方式 |
|------|------|----------|
| S1 | **禁止硬编码密钥/凭据** | `cargo deny` + CI secret scanning |
| S2 | **所有 SQL 必须参数化** | 禁止字符串拼接 SQL；`clippy` 自定义 lint |
| S3 | **多租户查询必须带 tenant_id/user_id** | Code review checklist；考虑 PG RLS |
| S4 | **API 响应禁止泄露内部错误** | 统一错误处理中间件，仅返回 error_code + message |
| S5 | **容器必须有资源限制** | Dockerfile + K8s resource limits 强制 |
| S6 | **AI Gateway 调用必须有审计日志** | 中间件强制记录 |
| S7 | **用户输入必须经过 Safety 层** | 复用 IronClaw prompt injection defense |

### 4.2 代码质量红线

| 编号 | 规则 | 检查方式 |
|------|------|----------|
| Q1 | `cargo fmt` 格式化 | CI 检查 `cargo fmt --check` |
| Q2 | `cargo clippy --all --all-features` 零警告 | CI 检查 |
| Q3 | 所有公开 API 必须版本化 (`/api/v1/`) | Code review |
| Q4 | 所有公开 API 必须有认证中间件 | Axum Router 层级强制 |
| Q5 | 新增 API 必须有集成测试 | CI 测试覆盖率检查 |
| Q6 | 前端 TypeScript strict mode | `tsconfig.json` 强制 |
| Q7 | 前端 ESLint + Prettier | CI 检查 |
| Q8 | 提交信息遵循 Conventional Commits | `feat:`, `fix:`, `refactor:`, `docs:` |

### 4.3 架构红线

| 编号 | 规则 |
|------|------|
| A1 | 服务间通信仅通过定义的 API，禁止共享内存或直接 DB 跨服务查询 |
| A2 | 每个服务独立可部署、可独立启停 |
| A3 | 配置通过环境变量注入，禁止读取其他服务的配置文件 |
| A4 | 数据库 migration 必须向后兼容 (可回滚) |
| A5 | 所有异步操作必须有超时控制 |

---

## 5. 分阶段实施路线图

### Phase 1: Foundation (4-6 weeks)

**目标**: 核心后端跑通，单节点 Docker Compose 可运行

#### Step 1.1: Workspace 重组 (Week 1)

```
# 创建 Cargo workspace
steelclaw/
├── Cargo.toml              # workspace members
├── crates/
│   ├── steelclaw-core/     # 从 IronClaw src/ 提取共享模块
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── agent/      # <- IronClaw src/agent/
│   │       ├── llm/        # <- IronClaw src/llm/
│   │       ├── tools/      # <- IronClaw src/tools/
│   │       ├── safety/     # <- IronClaw src/safety/
│   │       ├── workspace/  # <- IronClaw src/workspace/
│   │       ├── skills/     # <- IronClaw src/skills/
│   │       ├── db/         # <- IronClaw src/db/
│   │       ├── config/     # <- IronClaw src/config/
│   │       └── ...
│   └── steelclaw-safety/   # <- IronClaw crates/ironclaw_safety/
```

关键改造:
- `src/db/postgres.rs`: 所有查询函数签名添加 `user_id: &str` 参数
- `src/config.rs`: 移除单用户假设，配置改为从 DB + 环境变量加载
- `src/agent/mod.rs`: `Agent::new()` 接受 `tenant_id` 参数

#### Step 1.2: 多租户数据库 (Week 1-2)

- 新增 migration `V14__multi_tenant.sql` (详见 SCHEMA.md)
- 新增 `users`, `user_tokens`, `user_quotas` 表
- 现有表添加 `tenant_id` 列 + 索引
- 编写 migration 测试

#### Step 1.3: Harness Engine MVP (Week 2-3)

```
crates/steelclaw-harness/
├── src/
│   ├── main.rs             # 服务入口
│   ├── auth/
│   │   ├── mod.rs
│   │   ├── jwt.rs          # JWT 签发/验证
│   │   ├── password.rs     # Argon2 哈希
│   │   └── middleware.rs   # Axum auth 中间件
│   ├── session/
│   │   ├── mod.rs
│   │   └── redis.rs        # Redis session store
│   ├── api/
│   │   ├── mod.rs
│   │   ├── auth.rs         # /api/v1/auth/*
│   │   ├── chat.rs         # /api/v1/chat/*
│   │   ├── memory.rs       # /api/v1/memory/*
│   │   ├── skills.rs       # /api/v1/skills/*
│   │   └── admin.rs        # /api/v1/admin/*
│   ├── ws.rs               # WebSocket handler
│   ├── sse.rs              # SSE handler
│   └── error.rs            # 统一错误处理
```

#### Step 1.4: Chat Service MVP (Week 3-4)

- 从 IronClaw `src/agent/` 提取 Agent Loop
- 改造为 HTTP API 驱动 (而非 Channel 驱动)
- 接入 Sandbox Scheduler 分配容器

#### Step 1.5: AI Gateway MVP (Week 4-5)

```
crates/steelclaw-gateway/
├── src/
│   ├── main.rs
│   ├── proxy.rs            # LLM 请求代理
│   ├── router.rs           # 模型路由
│   ├── auth.rs             # Pod 身份验证
│   ├── rate_limiter.rs     # Redis Token Bucket
│   ├── quota.rs            # 用户配额检查
│   ├── audit.rs            # 审计日志
│   └── billing.rs          # 用量记录
```

#### Step 1.6: Sandbox Scheduler MVP (Week 5-6)

- 复用 IronClaw `src/orchestrator/` + `src/sandbox/`
- 添加容器池管理
- 添加用户亲和性 (Session Affinity)

#### Step 1.7: Docker Compose 集成 (Week 6)

```yaml
# deploy/docker-compose.yml
services:
  postgres:
    image: pgvector/pgvector:pg16
  redis:
    image: redis:7-alpine
  harness:
    build: { dockerfile: Dockerfile.harness }
    depends_on: [postgres, redis]
    ports: ["8080:8080", "8081:8081"]
  gateway:
    build: { dockerfile: Dockerfile.gateway }
    depends_on: [postgres, redis]
    ports: ["8090:8090"]
  scheduler:
    build: { dockerfile: Dockerfile.scheduler }
    depends_on: [postgres]
    volumes: ["/var/run/docker.sock:/var/run/docker.sock"]
```

### Phase 2: Clients (Week 7-10)

#### Step 2.1: React SPA (Week 7-8)

```
frontend/web/
├── package.json
├── vite.config.ts
├── tsconfig.json
├── src/
│   ├── main.tsx
│   ├── App.tsx
│   ├── api/                # API 客户端
│   │   ├── client.ts       # ky instance + JWT interceptor
│   │   ├── auth.ts
│   │   ├── chat.ts
│   │   └── memory.ts
│   ├── store/              # Zustand stores
│   │   ├── auth.ts
│   │   ├── chat.ts
│   │   └── ui.ts
│   ├── components/
│   │   ├── chat/
│   │   │   ├── ChatView.tsx
│   │   │   ├── MessageList.tsx
│   │   │   ├── MessageInput.tsx
│   │   │   └── StreamingMessage.tsx
│   │   ├── auth/
│   │   │   ├── LoginForm.tsx
│   │   │   └── RegisterForm.tsx
│   │   ├── layout/
│   │   │   ├── Sidebar.tsx
│   │   │   └── Header.tsx
│   │   └── ui/             # shadcn/ui 组件
│   ├── hooks/
│   │   ├── useChat.ts      # Chat WebSocket/SSE hook
│   │   └── useAuth.ts
│   └── pages/
│       ├── ChatPage.tsx
│       ├── LoginPage.tsx
│       ├── SettingsPage.tsx
│       └── AdminPage.tsx
```

#### Step 2.2: Tauri 桌面客户端 (Week 9-10)

```
frontend/desktop/
├── src-tauri/
│   ├── Cargo.toml
│   ├── src/
│   │   ├── main.rs
│   │   ├── commands.rs     # Tauri IPC commands
│   │   └── tray.rs         # 系统托盘
│   └── tauri.conf.json
├── src/                    # 共享 Web SPA 代码 (symlink 或 monorepo)
└── package.json
```

### Phase 3: Scale (Week 11-14)

#### Step 3.1: Kubernetes 部署

```
deploy/k8s/
├── namespace.yaml
├── postgres/
│   ├── statefulset.yaml
│   └── service.yaml
├── redis/
│   ├── deployment.yaml
│   └── service.yaml
├── harness/
│   ├── deployment.yaml
│   ├── service.yaml
│   ├── hpa.yaml            # Horizontal Pod Autoscaler
│   └── ingress.yaml
├── gateway/
│   ├── deployment.yaml
│   ├── service.yaml
│   └── hpa.yaml
├── scheduler/
│   ├── deployment.yaml     # 单副本 (leader election)
│   └── service.yaml
└── worker/
    └── pod-template.yaml   # Scheduler 动态创建
```

#### Step 3.2: 自动扩缩容

Scheduler 自动扩缩容策略:
```
if pending_tasks > warm_pool_size:
    scale_up(min(pending_tasks - warm_pool_size, max_scale_step))

if idle_containers > warm_pool_target && idle_time > cooldown:
    scale_down(idle_containers - warm_pool_target)
```

Harness/Gateway HPA:
```yaml
metrics:
  - type: Resource
    resource:
      name: cpu
      target:
        type: Utilization
        averageUtilization: 70
  - type: Pods
    pods:
      metric:
        name: active_websocket_connections
      target:
        type: AverageValue
        averageValue: 5000
```

### Phase 4: Ecosystem (Week 15-17)

- Skill Registry 完整 CRUD + 版本管理
- MCP Server 动态注册 + 健康检查
- Admin Dashboard (React)
- 用量报表 + 导出

### Phase 5: Hardening (持续)

- OAuth 2.0 Provider 集成 (Google, GitHub)
- E2E 测试 (复用 IronClaw `tests/e2e/` Playwright 框架)
- 安全审计 (依赖扫描, SAST)
- 性能基准测试

---

## 6. 部署架构

### 开发环境 (Docker Compose)

```
┌──────────────────────────────────────────────────────┐
│                  Docker Compose                       │
│                                                      │
│  ┌──────────┐  ┌──────────┐  ┌──────────────────┐   │
│  │ Postgres │  │  Redis   │  │    Harness       │   │
│  │ :5432    │  │  :6379   │  │    :8080/:8081   │   │
│  └──────────┘  └──────────┘  └──────────────────┘   │
│                                                      │
│  ┌──────────────────┐  ┌──────────────────────────┐  │
│  │   AI Gateway     │  │   Sandbox Scheduler      │  │
│  │   :8090          │  │   :8091                  │  │
│  └──────────────────┘  │   + Docker-in-Docker     │  │
│                        └──────────────────────────┘  │
│                                                      │
│  ┌──────────────────┐                                │
│  │  Frontend (Vite) │                                │
│  │  :5173           │                                │
│  └──────────────────┘                                │
└──────────────────────────────────────────────────────┘
```

### 生产环境 (Kubernetes)

```
┌─────────────────────────────────────────────────────────────────┐
│                        Kubernetes Cluster                        │
│                                                                  │
│  ┌────────────────────────────────────────────────────────────┐  │
│  │ Ingress Controller (nginx/traefik)                         │  │
│  │ TLS termination, routing                                   │  │
│  └────────────┬───────────────────────────┬───────────────────┘  │
│               │                           │                      │
│  ┌────────────▼────────────┐  ┌───────────▼──────────────────┐  │
│  │ Harness (2-N replicas)  │  │ Frontend (CDN / static pod)  │  │
│  │ HPA: CPU + WS conns    │  └──────────────────────────────┘  │
│  └────────────┬────────────┘                                    │
│               │                                                  │
│  ┌────────────▼────────────┐  ┌──────────────────────────────┐  │
│  │ AI Gateway (2-N)        │  │ Scheduler (1, leader elect)  │  │
│  │ HPA: CPU + req rate     │  │ manages worker pods          │  │
│  └─────────────────────────┘  └──────────────┬───────────────┘  │
│                                               │                  │
│  ┌────────────────────────────────────────────▼───────────────┐  │
│  │ Worker Pods (0-M, dynamic)                                 │  │
│  │ Created/destroyed by Scheduler                             │  │
│  │ Each pod = 1 user sandbox                                  │  │
│  └────────────────────────────────────────────────────────────┘  │
│                                                                  │
│  ┌──────────────────┐  ┌──────────────────┐                     │
│  │ PostgreSQL       │  │ Redis            │                     │
│  │ (StatefulSet     │  │ (Deployment      │                     │
│  │  or Cloud SQL)   │  │  or Elasticache) │                     │
│  └──────────────────┘  └──────────────────┘                     │
└─────────────────────────────────────────────────────────────────┘
```

---

## 7. 关键设计决策记录

### D1: 初期单体 vs 立即微服务

**决策**: 初期以 Cargo workspace 多 crate 组织，但 Harness + Chat + Memory + Skills 在同一进程运行。AI Gateway 和 Scheduler 独立进程。

**理由**: 减少初期分布式复杂度，同时代码结构已按服务边界组织，后续拆分成本低。

### D2: 容器内运行什么

**决策**: Worker Pod 运行 IronClaw Worker 二进制 (复用 `Dockerfile.worker`)，通过 `ironclaw worker` 子命令启动。

**理由**: 最大化代码复用。Worker 已有完整的 Agent Loop + Tool 执行能力。

### D3: AI Gateway 自建 vs 使用现有方案

**决策**: 自建 Rust AI Gateway。

**理由**: 需要深度集成用户配额、审计、计费；现有方案 (LiteLLM) 是 Python，与 Rust 生态不一致。

### D4: 前端共享策略

**决策**: Web SPA 和 Tauri 桌面客户端共享同一套 React 代码。Tauri 通过 WebView 加载 SPA，仅在需要原生能力时通过 Tauri IPC 扩展。

**理由**: 最小化前端维护成本，保持 UI 一致性。

### D5: Session Affinity vs Stateless Pods

**决策**: 优先 Session Affinity (同一用户的连续请求路由到同一 Pod)，Pod 内维持会话上下文。Pod 故障时从 DB 恢复状态。

**理由**: 减少上下文加载开销，提升响应速度。
