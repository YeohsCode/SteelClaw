# 定时任务 (Scheduled Tasks)

> Cron 调度、事件触发器、Webhook 处理器，实现后台自动化任务执行。

## 1. 功能概述

定时任务引擎（`RoutineEngine`）使 IronClaw 能够在无用户交互的情况下自动执行预设的任务。支持四种触发模式：基于时间的 Cron 调度、基于消息匹配的事件触发、结构化系统事件触发和外部 Webhook 驱动的任务。最新版本新增了公共 Webhook 触发端点、CLI `ironclaw cron` 子命令、Web/CLI 修改后自动刷新事件触发缓存、以及 live owner tool scope 用于自主例程。

## 2. 设计目标

| 目标 | 描述 | 优先级 |
|------|------|--------|
| 定时精确 | Cron 表达式精确调度，支持 IANA 时区 | P0 |
| 事件驱动 | 基于消息正则匹配和系统事件触发任务 | P0 |
| Webhook 支持 | 接收外部 Webhook 触发任务（HMAC-SHA256 签名验证） | P1 |
| 失败重试 | 任务失败时支持自动重试，自动连续失败计数 | P1 |
| 并发控制 | 全局 + 按 Routine 的双层并发限制 | P1 |
| 可视化管理 | Web UI 管理定时任务，含人类可读 Cron 摘要 | P1 |
| 轻量执行 | 轻量 Routine 支持内联 LLM 调用 + 工具执行 | P1 |
| 全量任务 | 全量 Routine 委派给调度器 `Scheduler` | P1 |

## 3. 核心机制

### 3.1 引擎架构（基于实际代码 `routine_engine.rs`）

```
┌──────────────────────────────────────────────────────────┐
│                      RoutineEngine                       │
│                                                          │
│  ┌─────────────┐  ┌──────────────┐  ┌────────────────┐ │
│  │ Cron 滴答器 │  │  事件缓存    │  │ 系统事件匹配   │ │
│  │             │  │ (EventCache) │  │ (SystemEvent)  │ │
│  │ 轮询 DB     │  │              │  │                │ │
│  │ 定期检查    │  │ Message 正则 │  │ source:type    │ │
│  └──────┬──────┘  └──────┬───────┘  └──────┬─────────┘ │
│         │               │                  │            │
│    check_cron     check_event        emit_system        │
│    _triggers()    _triggers()        _event()           │
│         │               │                  │            │
│         └───────────────┼──────────────────┘            │
│                         │                               │
│              ┌──────────▼──────────┐                    │
│              │    守卫检查         │                    │
│              │  • cooldown 冷却   │                    │
│              │  • max_concurrent  │                    │
│              │  • global capacity │                    │
│              └──────────┬─────────┘                    │
│                         │                               │
│              ┌──────────▼──────────┐                    │
│              │  spawn_fire()       │                    │
│              │  RoutineRun 记录    │                    │
│              └──────────┬─────────┘                    │
│                         │                               │
│         ┌───────────────┼───────────────┐               │
│         ▼                               ▼               │
│  ┌──────────────┐              ┌──────────────────┐    │
│  │ Lightweight  │              │   FullJob         │    │
│  │ 单次 LLM +  │              │  委派 Scheduler   │    │
│  │ 工具调用     │              │  + FullJobWatcher │    │
│  └──────────────┘              └──────────────────┘    │
│                                                          │
│  ┌────────────────────────────────────────────────────┐ │
│  │  sync_dispatched_runs()                            │ │
│  │  崩溃恢复：基于 boot_time 识别孤儿 Run 并补偿终结 │ │
│  └────────────────────────────────────────────────────┘ │
└──────────────────────────────────────────────────────────┘
```

### 3.2 触发器类型（来自实际 `Trigger` 枚举）

```rust
pub enum Trigger {
    /// 基于 Cron 表达式的定时触发
    Cron {
        schedule: String,         // 如 "0 9 * * MON-FRI"
        timezone: Option<String>, // IANA 时区，如 "Asia/Shanghai"
    },
    /// 基于消息正则匹配的事件触发
    Event {
        pattern: String,             // 正则表达式（受 64KB 编译大小限制，防 ReDoS）
        channel: Option<String>,     // 可选频道过滤
    },
    /// 结构化系统事件触发
    SystemEvent {
        source: String,              // 事件来源（如 "github", "routine"）
        event_type: String,          // 事件类型（如 "push", "completion"）
        filters: HashMap<String, String>,  // key=value 载荷过滤
    },
    /// fire_at 时间点调度 (v0.19+)
    FireAt {
        time: String,               // 每天触发时间，如 "09:00"
        timezone: String,           // IANA 时区
    },
}
```

### 3.3 Cron 调度（含 IANA 时区支持）

支持标准 Cron 表达式，v0.19 新增 `fire_at` 时间点调度和 IANA 时区：

**Cron 表达式示例：**

| 表达式 | 描述 |
|--------|------|
| `0 9 * * *` | 每天 9:00 |
| `*/5 * * * *` | 每 5 分钟 |
| `0 9 * * MON-FRI` | 工作日 9:00 |
| `0 0 1 * *` | 每月 1 号 00:00 |
| `@daily` | 每天一次 |
| `@hourly` | 每小时一次 |

**Web UI 人类可读摘要**（v0.19）：Cron 表达式在 Web 界面中自动转换为人类可读文本。

### 3.4 事件触发器（消息匹配 + 系统事件）

#### 消息匹配事件
基于正则表达式匹配用户消息：
- 支持频道过滤（仅在指定频道触发）
- 用户作用域隔离（`routine.user_id`）
- 正则编译大小限制 64KB（防止 ReDoS 攻击）

#### 系统事件（v0.19 新增 `emit_system_event`）
结构化事件由系统内部组件发出，支持 source/type/filters 三级匹配：

```rust
// 示例：监听 GitHub push 事件
Trigger::SystemEvent {
    source: "github".to_string(),
    event_type: "push".to_string(),
    filters: HashMap::from([
        ("repository".to_string(), "ironclaw".to_string()),
    ]),
}
```

### 3.5 执行模式

| 模式 | 适用场景 | 实现 |
|------|----------|------|
| **Lightweight** | 简单任务（单次 LLM + 工具调用） | 内联执行，无调度器 |
| **FullJob** | 复杂任务（多步骤代理循环） | 委派 `Scheduler` + `FullJobWatcher` 异步监控 |
| **Manual** | 用户手动触发 | `fire_manual()` 跳过 cooldown 检查 |

**轻量 Routine 工具执行（v0.19 增强）：** 轻量 Routine 现支持内联工具调用，但自动排除需要审批的工具和黑名单工具（使用 `tool_definitions_excluding`）。

### 3.6 守卫机制（Guardrails）

```rust
pub struct Guardrails {
    /// 冷却时间（同一 Routine 两次执行间的最小间隔）
    pub cooldown: Duration,       // 默认: 300s
    /// 每个 Routine 的最大并发运行数
    pub max_concurrent: u32,      // 默认: 1
}
```

**批量并发查询优化（v0.19）：** 事件触发时，使用 `batch_concurrent_counts()` 单次 DB 查询批量加载所有 Routine 的并发计数，避免 N+1 查询模式。

### 3.7 崩溃恢复机制

`sync_dispatched_runs()` 每次 Cron tick 时运行：
- 查找 `status = running` 且有 `job_id` 的 FullJob Run 记录
- 仅处理 `started_at < boot_time` 的记录（孤儿 Run，属于前一进程）
- 检查关联 Job 状态，将终态映射为 Run 状态并补偿终结
- 更新 `consecutive_failures`、`next_fire_at`、`run_count`

### 3.8 Webhook 处理器

接收外部 HTTP 请求触发任务：

```
外部系统 ──► POST /webhook/tools/{tool}
                    │
                    ▼
            ┌──────────────┐
            │  HMAC-SHA256 │  ← 签名 Header 验证（v0.19 迁移至 Header）
            │  签名验证    │
            └──────┬───────┘
                   │
            ┌──────▼───────┐
            │  Payload 解析│  ← JSON 解析
            └──────┬───────┘
                   │
            ┌──────▼───────┐
            │  路由匹配    │  ← 宿主验证的通用 Webhook 入口
            └──────┬───────┘
                   │
            ┌──────▼───────┐
            │  任务入队    │
            └──────────────┘
```

## 4. 任务通知

Routine 执行完毕后通过配置的渠道发送通知：

```rust
pub struct NotifyConfig {
    /// 通知的目标渠道（如 "telegram", "slack", "web"）
    pub channels: Vec<String>,
    /// 仅在失败时通知
    pub on_failure_only: bool,
}
```

通知传递到所有已安装的渠道（v0.13+ `routines` deliver notifications to all installed channels）。

## 5. 安全考量

- **Webhook 签名**：Webhook 认证已迁移至 HMAC-SHA256 签名 Header（v0.17），不再在 Body 中传输 Secret
- **公共 Webhook**：新增 `/webhook/tools/{tool}` 公共触发端点，支持主机端签名验证
- **ReDoS 防护**：事件正则表达式的编译大小限制为 64KB
- **超时控制**：所有定时任务有严格的超时限制
- **权限约束**：轻量 Routine 自动排除需要审批的工具；自主执行使用 live owner tool scope
- **元数据安全**：防止内部 `job_monitor` 标志被元数据欺骗（v0.19）
- **审计日志**：记录所有定时任务的执行历史和结果
- **并发保护**：全局 `max_concurrent_routines` + 每 Routine `max_concurrent` 双层限制
- **缓存刷新**：Web/CLI Routine 修改后自动刷新事件触发缓存（`refresh_event_cache`）

## 6. 与其他子特性的关系

- **心跳系统**：心跳系统是一种特殊的定时任务（Cron 触发的轻量 Routine）
- **并行任务**：FullJob Routine 通过 `Scheduler` 并行执行
- **多渠道接入**：任务执行结果可通过多渠道通知用户
- **自修复**：自修复与 Routine 引擎共享崩溃恢复逻辑
- **Web 网关**：Web UI 提供 Routine 管理界面（创建/启停/手动触发/历史查看）
- **CLI**：`ironclaw cron` 子命令提供命令行 Routine 管理
- **Webhook**：公共 `/webhook/tools/{tool}` 端点支持外部 Webhook 触发 Routine
