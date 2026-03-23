# 并行任务 (Parallel Tasks)

> 使用隔离上下文同时处理多个请求，充分利用系统资源提升吞吐量。

## 1. 功能概述

并行任务机制使 IronClaw 能够同时处理多个用户请求或后台任务。每个任务在独立的隔离上下文中执行，互不干扰。任务通过 `Scheduler` 调度器管理，支持 DB 持久化状态追踪、容器化执行（`ContainerJobManager`）和 Token 用量/成本追踪（`CostGuard`，v0.19）。

## 2. 设计目标

| 目标 | 描述 | 优先级 |
|------|------|--------|
| 上下文隔离 | 并行任务之间互不干扰 | P0 |
| 资源公平 | 公平分配 LLM 配额和计算资源 | P0 |
| 优先级调度 | 支持任务优先级 | P1 |
| 任务取消 | 支持取消正在执行的任务 | P1 |
| 进度反馈 | 实时报告任务执行进度 | P2 |

## 3. 核心机制

### 3.1 调度器架构

```
                    请求到达
                       │
              ┌────────▼────────┐
              │    优先级队列    │
              │                 │
              │  高 ■■■         │
              │  中 ■■■■■       │
              │  低 ■■          │
              └────────┬────────┘
                       │
              ┌────────▼────────┐
              │    调度器        │
              │                 │
              │  资源检查        │
              │  任务分配        │
              │  负载均衡        │
              └────────┬────────┘
                       │
          ┌────────────┼────────────┐
          │            │            │
    ┌─────▼──────┐ ┌──▼────────┐ ┌▼───────────┐
    │  工作器 #1 │ │ 工作器 #2 │ │ 工作器 #3  │
    │            │ │           │ │            │
    │ ┌────────┐ │ │┌────────┐ │ │┌────────┐  │
    │ │ 上下文 │ │ ││ 上下文 │ │ ││ 上下文 │  │
    │ │  隔离  │ │ ││  隔离  │ │ ││  隔离  │  │
    │ └────────┘ │ │└────────┘ │ │└────────┘  │
    └────────────┘ └───────────┘ └────────────┘
```

### 3.2 任务模型

```rust
pub struct Task {
    /// 唯一任务 ID
    pub id: TaskId,
    /// 任务状态
    pub status: TaskStatus,
    /// 优先级
    pub priority: Priority,
    /// 来源渠道
    pub source: ChannelType,
    /// 任务内容
    pub payload: TaskPayload,
    /// 创建时间
    pub created_at: DateTime<Utc>,
    /// 超时时间
    pub timeout: Duration,
    /// 执行进度 (0-100)
    pub progress: u8,
    /// 结果
    pub result: Option<TaskResult>,
}

pub enum TaskStatus {
    /// 等待调度
    Pending,
    /// 正在执行
    Running,
    /// 已完成
    Completed,
    /// 执行失败
    Failed,
    /// 已取消
    Cancelled,
    /// 暂停中
    Paused,
}

pub enum Priority {
    /// 实时交互（用户正在等待）
    Critical = 0,
    /// 高优先级
    High = 1,
    /// 普通优先级
    Normal = 2,
    /// 低优先级（后台任务）
    Low = 3,
    /// 空闲时执行
    Idle = 4,
}
```

### 3.3 上下文隔离

每个并行任务拥有独立的执行上下文：

```rust
pub struct TaskContext {
    /// 任务 ID
    pub task_id: TaskId,
    /// 独立的对话历史
    pub conversation: Vec<Message>,
    /// 独立的工具调用状态
    pub tool_state: HashMap<String, serde_json::Value>,
    /// 共享的工作空间引用（读写需加锁）
    pub workspace: Arc<RwLock<Workspace>>,
    /// 独立的 LLM 令牌预算
    pub token_budget: TokenBudget,
    /// 取消令牌
    pub cancel_token: CancellationToken,
}
```

**隔离边界：**

| 资源 | 隔离方式 | 说明 |
|------|----------|------|
| 对话历史 | 完全隔离 | 每个任务独立的对话上下文 |
| 工具状态 | 完全隔离 | 工具调用的中间状态互不干扰 |
| 工作空间 | 读写锁共享 | 共享文件存储，通过锁控制并发 |
| LLM 配额 | 独立分配 | 每个任务有独立的令牌预算 |
| 数据库连接 | 连接池共享 | 通过连接池管理并发 |

### 3.4 资源管理

```rust
pub struct ResourceManager {
    /// 最大并行任务数
    pub max_concurrent: usize,     // 默认: CPU 核心数
    /// LLM 并发请求上限
    pub max_llm_concurrent: usize, // 默认: 4
    /// 每任务最大令牌数
    pub per_task_tokens: u32,      // 默认: 32000
    /// 连接池大小
    pub db_pool_size: u32,         // 默认: 10
}
```

### 3.5 任务生命周期

```
Pending ──► Running ──► Completed
   │            │
   │            ├──► Failed
   │            │
   │            └──► Cancelled
   │
   └──► Cancelled (未开始就取消)
```

## 4. 调度策略

| 策略 | 描述 | 适用场景 |
|------|------|----------|
| 优先级调度 | 高优先级任务优先执行 | 实时用户交互 vs 后台任务 |
| 公平调度 | 同优先级任务按 FIFO | 多用户场景 |
| 资源感知 | 根据可用资源决定并发数 | 高负载场景 |
| 抢占式 | Critical 任务可抢占低优先级 | 紧急任务 |

## 5. 安全考量

- **资源限制**：防止单个任务占用过多资源
- **超时强制**：超时任务强制终止
- **上下文泄露**：确保不同任务的上下文不会交叉
- **优先级注入**：防止恶意提高任务优先级
- **成本控制**：`CostGuard` 追踪 Token 用量和成本，可设置预算限额（v0.19）
- **元数据安全**：防止内部 `job_monitor` 标志被元数据欺骗（v0.19）

## 6. 与其他子特性的关系

- **Docker 沙箱**：Docker 工作器模式天然支持并行，`ContainerJobManager` 管理容器任务
- **定时任务**：FullJob Routine 通过 Scheduler 并行执行
- **心跳系统**：监控并行任务的健康状态
- **自修复**：检测并恢复卡住的并行任务
- **Web 网关**：任务页面实时显示并行任务状态，支持取消/重启/跟进提示
- **OpenAI 兼容 API**：`/v1/chat/completions` 支持并发请求
