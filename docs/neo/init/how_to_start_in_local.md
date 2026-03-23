# SteelClaw 本地开发指南

> 适用版本: Phase 2 (v0.2.0)
> 最后更新: 2026-03-23

---

## 目录

1. [系统要求](#1-系统要求)
2. [新环境初始化 (首次)](#2-新环境初始化-首次)
3. [一键管理脚本 (推荐)](#3-一键管理脚本-推荐)
4. [手动启动服务](#4-手动启动服务)
5. [如何访问服务](#5-如何访问服务)
6. [停止 / 重启服务](#6-停止--重启服务)
7. [验证服务状态](#7-验证服务状态)
8. [端口与服务一览](#8-端口与服务一览)
9. [Troubleshooting](#9-troubleshooting)

---

## 1. 系统要求

| 依赖 | 最低版本 | 说明 |
|---|---|---|
| Rust | 1.75+ | `rustup update stable` |
| Node.js | 20+ | 前端 React SPA 开发 |
| npm | 10+ | 随 Node.js 安装 |
| PostgreSQL | 15+ | 推荐 16 + pgvector 扩展 |
| Redis | 7+ | Session / Rate Limit / Pub-Sub |
| Docker | 24+ | 仅 Docker Compose 方式需要 |
| psql | 任意 | CLI 工具, 用于手动执行 migration |

确认工具链:

```bash
rustc --version        # >= 1.75
cargo --version
node --version         # >= 20
npm --version          # >= 10
psql --version
redis-cli --version    # 可选, 用于调试
docker --version       # 仅 Docker 方式需要
```

---

## 2. 新环境初始化 (首次)

### 2.1 克隆仓库

```bash
git clone <your-repo-url> && cd SteelClaw
```

或者如果已在 `Ironclaw` workspace 中:

```bash
cd /Users/Work/Lab/Ironclaw/SteelClaw
```

### 2.2 配置 .env

项目根目录已有 `.env` 模板, 按需修改:

```bash
cp .env .env.local   # 可选: 保留一份本地副本
```

**必须配置的变量:**

| 变量 | 说明 | 示例 |
|---|---|---|
| `DATABASE_URL` | PostgreSQL 连接串 (URL-encoded) | `postgresql://postgres:PASS@localhost:10111/steelclaw` |
| `REDIS_URL` | Redis 地址 | `redis://127.0.0.1:6379` |
| `JWT_SECRET` | JWT 签名密钥, 生产环境必须更换 | 任意长随机字符串 |
| `GATEWAY_INTERNAL_TOKEN` | Pod → Gateway 内部认证 token | 任意长随机字符串 |

**可选变量:**

| 变量 | 默认值 | 说明 |
|---|---|---|
| `HARNESS_PORT` | `8080` | Harness Engine 端口 |
| `GATEWAY_PORT` | `8090` | AI Gateway 端口 |
| `SCHEDULER_PORT` | `8091` | Sandbox Scheduler 端口 |
| `OPENAI_API_KEY` | 空 | 不设则 Gateway 使用 mock 响应 |
| `RUST_LOG` | `steelclaw=debug,tower_http=debug` | 日志级别 |

> **注意:** 密码中的特殊字符需要 URL-encode. `@` → `%40`, `#` → `%23`.

### 2.3 创建数据库

确保 PostgreSQL 正在运行, 然后:

```bash
# 创建数据库 (如果不存在)
psql -h localhost -p 10111 -U postgres -c "CREATE DATABASE steelclaw;"

# 启用 pgvector 扩展 (可选, 不影响基本功能)
psql -h localhost -p 10111 -U postgres -d steelclaw -c "CREATE EXTENSION IF NOT EXISTS vector;"
```

如果使用 Docker Compose 方式, 数据库会自动创建, 跳过此步.

### 2.4 执行 Migration

```bash
psql -h localhost -p 10111 -U postgres -d steelclaw \
  -f migrations/V1__steelclaw_init.sql
```

预期输出: 一系列 `CREATE TABLE`, `CREATE FUNCTION`, `CREATE INDEX` 等. 如果 pgvector 未安装会看到一条 NOTICE, 不影响运行.

验证表已创建:

```bash
psql -h localhost -p 10111 -U postgres -d steelclaw -c "\dt"
```

应看到 13 张表: `users`, `user_tokens`, `user_quotas`, `conversations`, `conversation_messages`, `ai_gateway_logs`, `ai_usage_daily`, `sandbox_instances`, `skill_registry`, `mcp_server_registry`, `user_skill_preferences`, `memory_documents`, `memory_chunks`.

### 2.5 编译后端

```bash
cargo build --workspace
```

首次编译约 2-5 分钟 (取决于机器性能), 后续增量编译很快.

### 2.6 安装前端依赖

```bash
cd frontend/web
npm install
cd ../..
```

> 如果使用一键管理脚本启动, 会自动检测并安装前端依赖, 可跳过此步.

---

## 3. 一键管理脚本 (推荐)

项目提供 `scripts/steelclaw.sh`, 支持一键启动/停止/重启, 自动记录 PID, 按 PID 精确关闭.

```bash
cd /Users/Work/Lab/Ironclaw/SteelClaw

./scripts/steelclaw.sh start     # 一键启动全部 (自动编译 + 后台运行 + 记录 PID)
./scripts/steelclaw.sh stop      # 一键停止全部 (按 PID 优雅关闭, 5s 超时后 SIGKILL)
./scripts/steelclaw.sh restart   # 一键重启全部
./scripts/steelclaw.sh status    # 查看各服务 PID / 端口 / 运行状态
./scripts/steelclaw.sh logs      # tail 所有日志
./scripts/steelclaw.sh logs steelclaw-harness   # 只看 harness 日志
./scripts/steelclaw.sh build     # 仅编译, 不启动
```

启动后脚本会打印访问地址:

```
[steelclaw] Service status:
  SERVICE                  PID      PORT     STATUS
  steelclaw-harness        12345    8080     running
  steelclaw-gateway        12346    8090     running
  steelclaw-scheduler      12347    8091     running
  frontend-dev             12348    5173     running

[steelclaw] Access points:
  Web UI        http://localhost:5173
  Harness API   http://localhost:8080
  AI Gateway    http://localhost:8090
  Scheduler     http://localhost:8091

  Open browser: http://localhost:5173
```

**文件位置:**

| 类型 | 路径 | 说明 |
|---|---|---|
| PID 文件 | `.pids/steelclaw-harness.pid` 等 | 每个服务一个, stop/restart 时读取 |
| 日志文件 | `.logs/steelclaw-harness.log` 等 | 追加写入, 可用 `logs` 命令 tail |

---

## 4. 手动启动服务

如果不使用管理脚本, 也可以手动启动.

### 方式 A: 多终端直接运行

需要 3 个终端窗口 (或使用 tmux / zellij):

**终端 1 — Harness Engine (主 API)**

```bash
cd /Users/Work/Lab/Ironclaw/SteelClaw
cargo run --bin steelclaw-harness
```

**终端 2 — AI Gateway**

```bash
cd /Users/Work/Lab/Ironclaw/SteelClaw
cargo run --bin steelclaw-gateway
```

**终端 3 — Sandbox Scheduler**

```bash
cd /Users/Work/Lab/Ironclaw/SteelClaw
cargo run --bin steelclaw-scheduler
```

> 如果端口冲突, 通过环境变量覆盖: `HARNESS_PORT=8180 cargo run --bin steelclaw-harness`

### 方式 B: Docker Compose (全容器化)

```bash
cd /Users/Work/Lab/Ironclaw/SteelClaw

docker compose -f deploy/docker-compose.dev.yml up --build      # 前台
docker compose -f deploy/docker-compose.dev.yml up --build -d   # 后台
docker compose -f deploy/docker-compose.dev.yml down             # 停止
docker compose -f deploy/docker-compose.dev.yml down -v          # 停止 + 清数据
docker compose -f deploy/docker-compose.dev.yml restart harness  # 重启单个
docker compose -f deploy/docker-compose.dev.yml logs -f harness  # 查看日志
```

此方式会同时启动 PostgreSQL, Redis 和三个 Rust 服务.

### 方式 C: 手动启动前端开发服务器

无论使用方式 A 还是方式 B, 都需要单独启动前端:

```bash
cd /Users/Work/Lab/Ironclaw/SteelClaw/frontend/web
npm install    # 首次或依赖变更后
npm run dev    # 启动 Vite 开发服务器 (http://localhost:5173)
```

> 使用一键管理脚本 (`./scripts/steelclaw.sh start`) 会自动启动前端, 无需手动操作.

前端功能页面:

| 页面 | 说明 |
|---|---|
| **Login / Register** | 注册新账号或登录已有账号 |
| **Chat** | AI 对话界面 — 创建会话、发送消息、上传文件、查看 AI 流式回复 |
| **Memory** | 持久化记忆文档浏览器 — 创建/编辑/搜索 Memory Documents |
| **Settings** | 个人设置 — 默认模型选择、配额查看、登出 |

---

## 5. 如何访问服务

### 访问地址

服务启动后, 通过以下地址访问:

| 服务 | 地址 | 说明 |
|---|---|---|
| **Web UI** | `http://localhost:5173` | **用户入口** — React SPA 前端, 在浏览器中打开即可使用 |
| **Harness API** | `http://localhost:8080` | 面向用户的主 API, 所有业务操作入口 |
| **AI Gateway** | `http://localhost:8090` | 内部 LLM 代理, 仅供 Sandbox Pod 调用 |
| **Scheduler** | `http://localhost:8091` | 内部容器调度, 仅供 Harness 调用 |

> **日常使用**: 打开浏览器访问 `http://localhost:5173`, 注册账号后即可开始使用 Chat.
>
> Vite 开发服务器会自动将 `/api/*` 请求代理到 Harness API. Gateway 和 Scheduler 是内部服务, 无需直接访问.

### 快速验证

```bash
# 1. 确认 Harness 在线 (返回 401 = 正常, 说明 JWT 校验生效)
curl -s http://localhost:8080/api/v1/auth/me
# -> {"error":{"code":"UNAUTHORIZED","message":"missing Authorization header"}}

# 2. 确认 Gateway 在线
curl -s http://localhost:8090/health
# -> ok

# 3. 确认 Scheduler 在线
curl -s http://localhost:8091/health
# -> ok
```

### 注册 + 登录 + 使用 API

```bash
# ---- 注册 ----
curl -s -X POST http://localhost:8080/api/v1/auth/register \
  -H "Content-Type: application/json" \
  -d '{"email":"you@example.com","password":"YourPass123!","display_name":"Your Name"}' \
  | python3 -m json.tool

# 返回中包含 access_token 和 refresh_token, 复制 access_token

# ---- 登录 (已注册用户) ----
curl -s -X POST http://localhost:8080/api/v1/auth/login \
  -H "Content-Type: application/json" \
  -d '{"email":"you@example.com","password":"YourPass123!"}' \
  | python3 -m json.tool

# ---- 使用 token 访问受保护接口 ----
TOKEN="<粘贴上面返回的 access_token>"

# 查看个人信息 + 配额
curl -s http://localhost:8080/api/v1/auth/me \
  -H "Authorization: Bearer $TOKEN" | python3 -m json.tool

# 创建对话
curl -s -X POST http://localhost:8080/api/v1/chat/conversations \
  -H "Authorization: Bearer $TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"title":"My Chat","model":"gpt-4o"}' | python3 -m json.tool

# 发送消息 (替换 CONV_ID)
CONV_ID="<粘贴上面返回的 conversation id>"
curl -s -X POST "http://localhost:8080/api/v1/chat/conversations/$CONV_ID/messages" \
  -H "Authorization: Bearer $TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"content":"Hello SteelClaw!"}' | python3 -m json.tool

# 列出所有对话
curl -s http://localhost:8080/api/v1/chat/conversations \
  -H "Authorization: Bearer $TOKEN" | python3 -m json.tool

# 刷新 token (access_token 过期后使用)
curl -s -X POST http://localhost:8080/api/v1/auth/refresh \
  -H "Content-Type: application/json" \
  -d '{"refresh_token":"<粘贴 refresh_token>"}' | python3 -m json.tool

# 登出 (吊销所有 refresh token)
curl -s -X DELETE http://localhost:8080/api/v1/auth/logout \
  -H "Authorization: Bearer $TOKEN"
# -> 204 No Content
```

### 数据库验证

```bash
psql -h localhost -p 10111 -U postgres -d steelclaw \
  -c "SELECT id, email, role, status FROM users;" \
  -c "SELECT COUNT(*) as tables FROM information_schema.tables WHERE table_schema = 'public';"
```

---

## 6. 停止 / 重启服务

### 推荐: 使用管理脚本

```bash
./scripts/steelclaw.sh stop      # 按 PID 停止全部
./scripts/steelclaw.sh restart   # 先停后启
./scripts/steelclaw.sh status    # 确认状态
```

### 手动停止

```bash
# 如果用 Ctrl+C 在终端启动的, 直接 Ctrl+C 即可

# 如果是后台进程, 查看 .env 中的端口, 查找并杀掉
lsof -i :<HARNESS_PORT>    # 找 harness PID
lsof -i :<GATEWAY_PORT>    # 找 gateway PID
lsof -i :<SCHEDULER_PORT>  # 找 scheduler PID
kill <PID>
```

---

## 7. 验证服务状态

> 端口以 `.env` 中的配置为准 (默认: Harness 8080, Gateway 8090, Scheduler 8091).

```bash
# 脚本方式 (推荐, 自动读取 .env 端口)
./scripts/steelclaw.sh status

# 手动方式 (替换为你 .env 中的端口)
curl -s http://localhost:$HARNESS_PORT/api/v1/auth/me   # 401 = harness 正常
curl -s http://localhost:$GATEWAY_PORT/health            # "ok" = gateway 正常
curl -s http://localhost:$SCHEDULER_PORT/health          # "ok" = scheduler 正常
```

---

## 8. 端口与服务一览

> 实际端口以 `.env` 文件中的配置为准. 下表为代码默认值.

| 服务 | 代码默认端口 | 环境变量 | 用途 |
|---|---|---|---|
| **frontend-dev** | `5173` | — | React SPA 开发服务器 (Vite) — **用户入口** |
| **steelclaw-harness** | `8080` | `HARNESS_PORT` | 主 API (Auth, Chat, Memory, Skills, Admin) |
| **steelclaw-gateway** | `8090` | `GATEWAY_PORT` | AI LLM 代理 (OpenAI-compatible) — 内部服务 |
| **steelclaw-scheduler** | `8091` | `SCHEDULER_PORT` | Sandbox 容器调度 — 内部服务 |
| **PostgreSQL** | `10111` | `DATABASE_URL` | 数据持久化 |
| **Redis** | `6379` | `REDIS_URL` | 缓存 / Rate Limit |

### API 路由速查

```
Harness (8080):
  POST   /api/v1/auth/register
  POST   /api/v1/auth/login
  POST   /api/v1/auth/refresh
  GET    /api/v1/auth/me              [JWT]
  DELETE /api/v1/auth/logout           [JWT]
  GET    /api/v1/chat/conversations    [JWT]
  POST   /api/v1/chat/conversations    [JWT]
  GET    /api/v1/chat/conversations/:id          [JWT]
  DELETE /api/v1/chat/conversations/:id          [JWT]
  POST   /api/v1/chat/conversations/:id/messages [JWT]

Gateway (8090):
  POST   /v1/chat/completions   [Internal Token]
  GET    /health

Scheduler (8091):
  POST   /v1/sandbox/allocate   [Internal]
  POST   /v1/sandbox/:id/release    [Internal]
  POST   /v1/sandbox/:id/heartbeat  [Internal]
  GET    /v1/sandboxes              [Internal]
  GET    /health
```

---

## 9. Troubleshooting

### T-001: `Address already in use (os error 48)`

**原因:** 端口被占用 (之前的进程未退出, 或其他程序占用).

```bash
# 查看谁占用了端口
lsof -i :8080

# 杀掉占用进程
kill -9 <PID>

# 或者换一个端口
HARNESS_PORT=8180 cargo run --bin steelclaw-harness
```

### T-002: `Error: environment variable not found: DATABASE_URL`

**原因:** `.env` 文件缺失或不在工作目录.

```bash
# 确认 .env 存在
ls -la .env

# 确认在 SteelClaw 根目录运行
pwd  # 应为 .../SteelClaw
```

### T-003: `connection refused` 连接 PostgreSQL 失败

**原因:** PostgreSQL 未启动, 或端口/密码不对.

```bash
# 检查 PG 是否在运行
pg_isready -h localhost -p 10111

# 测试连接
psql -h localhost -p 10111 -U postgres -c "SELECT 1;"

# 如果用 Docker Compose
docker compose -f deploy/docker-compose.dev.yml ps postgres
docker compose -f deploy/docker-compose.dev.yml logs postgres
```

### T-004: Migration 报错 `relation "xxx" already exists`

**原因:** Migration 已经执行过.

```bash
# 查看已有的表
psql -h localhost -p 10111 -U postgres -d steelclaw -c "\dt"

# 如果需要重新初始化 (会丢失所有数据!)
psql -h localhost -p 10111 -U postgres -c "DROP DATABASE steelclaw;"
psql -h localhost -p 10111 -U postgres -c "CREATE DATABASE steelclaw;"
psql -h localhost -p 10111 -U postgres -d steelclaw \
  -f migrations/V1__steelclaw_init.sql
```

### T-005: `NOTICE: SteelClaw: pgvector extension not available`

**原因:** PostgreSQL 未安装 pgvector 扩展.

**影响:** 不影响基本功能. 向量搜索 (Memory hybrid search) 暂不可用.

**解决:** 使用 Docker Compose 方式启动 PG (镜像 `pgvector/pgvector:pg16` 自带扩展), 或手动安装:

```bash
# macOS (Homebrew)
brew install pgvector

# 然后在数据库中启用
psql -h localhost -p 10111 -U postgres -d steelclaw \
  -c "CREATE EXTENSION IF NOT EXISTS vector;"
```

### T-006: `cargo build` 编译失败

```bash
# 确认 Rust 版本
rustc --version  # 需要 >= 1.75

# 清理缓存重新编译
cargo clean && cargo build --workspace

# 如果是依赖下载问题, 检查网络
cargo update
```

### T-007: AI Gateway 返回 mock 响应而非真实 LLM 结果

**原因:** 未配置 `OPENAI_API_KEY`.

```bash
# 在 .env 中取消注释并填入 API Key
OPENAI_API_KEY=sk-your-key-here

# 重启 gateway
pkill -f steelclaw-gateway && cargo run --bin steelclaw-gateway
```

### T-008: JWT token 过期 / `UNAUTHORIZED` 错误

**原因:** Access token 默认 1 小时过期.

```bash
# 使用 refresh token 获取新的 access token
curl -s -X POST http://localhost:8080/api/v1/auth/refresh \
  -H "Content-Type: application/json" \
  -d '{"refresh_token":"<your_refresh_token>"}'
```

### T-009: Redis 连接失败

**原因:** Redis 未启动. 当前 Phase 1 中 Redis 未被 Harness 直接使用, 但 `Config::from_env()` 要求 `REDIS_URL` 存在.

```bash
# 启动 Redis
redis-server

# 或 Docker
docker run -d --name steelclaw-redis -p 6379:6379 redis:7-alpine

# 或临时绕过 (在 .env 中设置即可, 不需要真的连接)
# REDIS_URL=redis://127.0.0.1:6379 已在 .env 中配置
```

### T-010: Docker Compose 构建慢 / 失败

```bash
# 查看详细构建日志
docker compose -f deploy/docker-compose.dev.yml build --progress=plain

# 清理 Docker 缓存
docker builder prune

# 如果 Rust 编译在容器内太慢, 推荐本地编译 (方式 A)
```

### T-011: `database "steelclaw" does not exist`

```bash
# 创建数据库
psql -h localhost -p 10111 -U postgres -c "CREATE DATABASE steelclaw;"

# 然后执行 migration
psql -h localhost -p 10111 -U postgres -d steelclaw \
  -f migrations/V1__steelclaw_init.sql
```

### T-012: 密码中特殊字符导致连接失败

DATABASE_URL 中的密码需要 URL-encode:

| 字符 | 编码 |
|---|---|
| `@` | `%40` |
| `#` | `%23` |
| `!` | `%21` |
| `$` | `%24` |
| `&` | `%26` |
| `+` | `%2B` |
| ` ` (空格) | `%20` |

示例: 密码 `P@ss#123` → `P%40ss%23123`

### T-013: 前端 `npm install` 失败

```bash
# 清理缓存重试
cd frontend/web
rm -rf node_modules package-lock.json
npm install
```

### T-014: 前端页面空白 / API 请求 404

**原因:** Vite 代理配置不匹配 Harness 端口.

```bash
# 确认 Harness 端口
grep HARNESS_PORT .env

# vite.config.ts 中的代理目标会自动读取 .env 中的 HARNESS_PORT
# 如果手动启动, 确保 Harness 在运行
curl -s http://localhost:$(grep HARNESS_PORT .env | cut -d= -f2)/api/v1/auth/me
```

### T-015: 前端热更新 (HMR) 不工作

```bash
# 确认 Vite 在运行
lsof -i :5173

# 如果不在运行, 重启
cd frontend/web && npm run dev
```

---

## 附: 快速重置开发环境

当需要完全重置本地环境时:

```bash
cd /Users/Work/Lab/Ironclaw/SteelClaw

# 1. 停止所有服务
./scripts/steelclaw.sh stop
# 或: pkill -f "steelclaw-" && pkill -f "vite"

# 2. 重建数据库
psql -h localhost -p 10111 -U postgres -c "DROP DATABASE IF EXISTS steelclaw;"
psql -h localhost -p 10111 -U postgres -c "CREATE DATABASE steelclaw;"
psql -h localhost -p 10111 -U postgres -d steelclaw \
  -f migrations/V1__steelclaw_init.sql

# 3. 清理编译缓存 (可选)
cargo clean

# 4. 重新编译并启动
cargo build --workspace

# 5. 重新安装前端依赖 (可选)
cd frontend/web && rm -rf node_modules && npm install && cd ../..
```

Docker Compose 方式:

```bash
docker compose -f deploy/docker-compose.dev.yml down -v
docker compose -f deploy/docker-compose.dev.yml up --build
```
