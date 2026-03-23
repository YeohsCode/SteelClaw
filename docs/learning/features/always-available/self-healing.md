# 自修复 (Self-Healing)

> 自动检测并恢复卡住的操作和损坏的工具，确保系统持续稳定运行，无需人工干预。

## 1. 功能概述

自修复机制使 IronClaw 能够自动检测系统中的异常状态（如卡住的任务、损坏的 WASM 工具），并尝试自动恢复。系统实现了两大修复能力：**卡住任务修复**和**损坏工具自动重建**。最新版本还集成了 LLM 层的 `RetryProvider` 智能重试（支持 `retry-after` 解析）、GitHub Copilot 401 自动 Token Invalidation + 重试、以及网络瞬时故障的隐式重贞。

## 2. 设计目标

| 目标 | 描述 | 优先级 |
|------|------|--------|
| 卡住任务检测 | 检测 Stuck 状态的任务 | P0 |
| 自动恢复 | 尝试自动修复已知异常模式 | P0 |
| 工具自动修复 | 检测损坏工具并使用 Builder 重建 | P1 |
| 最小干扰 | 修复过程不影响正常操作 | P1 |
| 渐进策略 | 从自动恢复到人工干预的分级策略 | P1 |
| 记录追踪 | 完整记录异常和修复过程 | P1 |

## 3. 核心机制（基于实际代码 `self_repair.rs`）

### 3.1 SelfRepair Trait

```rust
#[async_trait]
pub trait SelfRepair: Send + Sync {
    /// 检测卡住的任务
    async fn detect_stuck_jobs(&self) -> Vec<StuckJob>;

    /// 尝试修复卡住的任务
    async fn repair_stuck_job(&self, job: &StuckJob) -> Result<RepairResult, RepairError>;

    /// 检测损坏的工具
    async fn detect_broken_tools(&self) -> Vec<BrokenTool>;

    /// 尝试修复损坏的工具
    async fn repair_broken_tool(&self, tool: &BrokenTool) -> Result<RepairResult, RepairError>;
}
```

### 3.2 自修复流程

```
┌──────────────┐    ┌──────────────┐    ┌──────────────┐    ┌──────────────┐
│   检测       │──►│   诊断       │──►│   修复       │──►│   验证       │
│              │    │              │    │              │    │              │
│ 卡住任务检测 │    │ 分类异常     │    │ 选择策略     │    │ 检查修复     │
│ 工具故障检测 │    │ 确定根因     │    │ 执行修复     │    │ 确认恢复     │
│ 阈值过滤     │    │ 评估影响     │    │ 记录操作     │    │ 更新状态     │
└──────────────┘    └──────────────┘    └──────────────┘    └──────────────┘
                                                                    │
                                                             成功 / 失败
                                                              │       │
                                                          继续运行  升级
                                                                    │
                                                              人工通知
```

### 3.3 卡住任务检测与修复

```rust
pub struct StuckJob {
    pub job_id: Uuid,
    pub last_activity: DateTime<Utc>,
    pub stuck_duration: Duration,
    pub last_error: Option<String>,
    pub repair_attempts: u32,
}
```

**检测逻辑（v0.19 增强）：**
- 基于 `ContextManager` 查找 `JobState::Stuck` 状态的任务
- **`stuck_duration` 从 Stuck 状态转换时间计算**，而非 `started_at`（回归修复：长时间运行后才卡住的任务不会被误判超时）
- 仅报告 `stuck_duration >= stuck_threshold` 的任务

**修复逻辑：**
1. 检查修复尝试次数是否超过 `max_repair_attempts`
2. 超过则返回 `ManualRequired`（需人工干预）
3. 未超过则调用 `context_manager.update_context()` 执行 `attempt_recovery()`
4. 恢复成功：任务转回 `InProgress` 状态重试
5. 恢复失败：返回 `Retry` 等待下次检测

### 3.4 损坏工具检测与自动修复

```rust
pub struct BrokenTool {
    pub name: String,
    pub failure_count: u32,
    pub last_error: Option<String>,
    pub first_failure: DateTime<Utc>,
    pub last_failure: DateTime<Utc>,
    pub last_build_result: Option<serde_json::Value>,
    pub repair_attempts: u32,
}
```

**检测逻辑：**
- 通过 `store.get_broken_tools(threshold)` 从数据库查询失败次数 >= 5 的工具
- 数据库追踪每个工具的失败计数

**修复逻辑（集成 SoftwareBuilder）：**

```
检测到损坏工具
     │
     ▼
┌──────────────────┐
│ 检查修复次数     │  ← 超过 max_repair_attempts → ManualRequired
└──────┬───────────┘
       │
┌──────▼───────────┐
│ 增加修复计数     │  ← store.increment_repair_attempts()
└──────┬───────────┘
       │
┌──────▼───────────┐
│ 构建修复需求     │  ← BuildRequirement 包含名称、错误信息、失败次数
│                  │     software_type: WasmTool
│                  │     language: Rust
└──────┬───────────┘
       │
┌──────▼───────────┐
│ 调用 Builder     │  ← LLM 驱动的迭代构建循环
│                  │     分析错误 → 修复代码 → 编译 → 测试
└──────┬───────────┘
       │
  成功 ──► store.mark_tool_repaired()
  │        工具自动注册到 Registry
  │
  失败 ──► RepairResult::Retry（等待下次检测）
```

### 3.5 修复结果类型

```rust
pub enum RepairResult {
    /// 修复成功
    Success { message: String },
    /// 修复失败但可重试
    Retry { message: String },
    /// 修复永久失败
    Failed { message: String },
    /// 需要人工干预
    ManualRequired { message: String },
}
```

### 3.6 后台修复任务（RepairTask）

```rust
pub struct RepairTask {
    repair: Arc<dyn SelfRepair>,
    check_interval: Duration,
}
```

`RepairTask` 运行持续循环：
1. 按 `check_interval` 间隔休眠
2. 检测并修复卡住任务
3. 检测并修复损坏工具
4. 记录所有修复尝试的结果日志

### 3.7 DefaultSelfRepair 配置

```rust
let repair = DefaultSelfRepair::new(
    context_manager,         // 任务上下文管理
    stuck_threshold,         // 卡住阈值（如 60s）
    max_repair_attempts,     // 最大修复次数（如 3）
)
.with_store(store)           // 数据库（工具故障追踪）
.with_builder(builder, tools); // SoftwareBuilder + ToolRegistry（工具修复）
```

### 3.8 断路器模式 (Circuit Breaker)

LLM 提供商的断路器已集成到 `src/llm/circuit_breaker.rs`：

```
┌──────────┐     失败达到阈值     ┌────────────┐
│          │────────────────────►│            │
│  关闭    │                     │   打开     │
│ (正常)   │                     │ (熔断)     │
│          │◄────────────────────│            │
└──────────┘     恢复成功        └──────┬─────┘
                                        │
                                   超时后
                                        │
                                 ┌──────▼─────┐
                                 │   半开     │
                                 │ (试探)     │
                                 └────────────┘
```

### 3.9 故障注入测试框架（v0.19 新增 `fault_injection.rs`）

用于测试重试、故障转移和断路器行为的故障注入框架：

```rust
pub enum FaultType {
    RequestFailed,           // 可重试的请求失败
    RateLimited { retry_after: Option<Duration> },  // 限速
    AuthFailed,              // 认证失败（不可重试）
    InvalidResponse,         // 无效响应（可重试）
    IoError,                 // IO 错误（可重试）
    ContextLengthExceeded,   // 上下文超长（不可重试）
    SessionExpired,          // 会话过期
}

// 使用示例：先失败两次，然后成功
let injector = FaultInjector::sequence([
    FaultAction::Fail(FaultType::RequestFailed),
    FaultAction::Fail(FaultType::RateLimited { retry_after: None }),
    FaultAction::Succeed,
]);
```

支持三种注入模式：`SequenceOnce`、`SequenceLoop`、`Random`（可重复的确定性随机）。

## 4. 安全考量

- **修复操作受限**：自修复操作不得执行危险操作（如删除数据）
- **操作审计**：所有修复操作都记录完整审计日志
- **防抖动**：通过 `check_interval` 和 `cooldown` 防止频繁触发
- **人工兜底**：超过 `max_repair_attempts` 自动升级到人工干预
- **生产安全**：生产代码中消除所有 `.unwrap()`/`.expect()`/`assert!()`（v0.19 强制策略）
- **LLM 重试**：`RetryProvider` 支持智能重试、`retry-after` 解析、幂等退避，网络瞬时故障透明重贞
- **Copilot 自愈**：GitHub Copilot 提供商 401 响应自动失效 Token 并重新交换

## 5. 与其他子特性的关系

- **心跳系统**：心跳检测是自修复的触发来源
- **定时任务**：`RepairTask` 本身就是一种后台持续运行的检测循环
- **并行任务**：自修复关注并行任务的卡死、工具故障问题
- **动态工具构建**：工具修复复用 `SoftwareBuilder` 的 LLM 驱动构建能力
- **Docker 沙箱**：新增后台容器清理器回收孤儿 Docker 容器（v0.17）
- **多渠道接入**：异常升级通过多渠道通知用户
