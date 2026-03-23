# 动态工具构建 (Dynamic Tool Building)

> 描述你的需求，IronClaw 会将其构建为 WASM 工具 — 让 AI 按需扩展自身能力。

## 1. 功能概述

动态工具构建是 IronClaw 最具创新性的特性之一。系统通过 `SoftwareBuilder` trait 和 `LlmSoftwareBuilder` 实现，提供 LLM 驱动的迭代构建循环。用户只需用自然语言描述需要的功能，IronClaw 会自动完成需求分析、代码生成、编译为 WASM 模块、测试验证，并将新工具热加载到工具注册表中。此能力同时被自修复系统用于自动修复损坏的工具。

## 2. 设计目标

| 目标 | 描述 | 优先级 |
|------|------|--------|
| 自然语言驱动 | 用户用自然语言描述工具需求 | P0 |
| 自动编译 | 自动将代码编译为 WASM | P0 |
| 迭代构建 | LLM 驱动的编译-错误-修复循环 | P0 |
| 安全审查 | 生成的工具经过安全审查 | P0 |
| 自修复集成 | 作为工具故障自动修复的后端 | P1 |
| 多语言支持 | 支持 Rust、CLI 脚本等多种构建类型 | P1 |

## 3. 核心机制（基于实际代码 `tools/builder/`）

### 3.1 SoftwareBuilder Trait

```rust
#[async_trait]
pub trait SoftwareBuilder: Send + Sync {
    /// 构建软件项目
    async fn build(
        &self,
        requirement: BuildRequirement,
        context: &JobContext,
    ) -> Result<BuildResult, BuildError>;
}
```

### 3.2 构建流程

```
用户: "我需要一个检查网站 SSL 证书到期时间的工具"
     │
     ▼
┌──────────────────────────┐
│ 1. 需求分析              │  ← LLM 分析用户需求
│                          │
│  BuildRequirement {      │
│    name: "ssl_checker",  │
│    description: "...",   │
│    software_type: WasmTool, │
│    language: Rust,       │
│    requirements: [...],  │
│  }                       │
└──────────┬───────────────┘
           │
           ▼
┌──────────────────────────┐
│ 2. LLM 代码生成          │  ← 使用开发工具（shell, read_file, write_file）
│                          │
│  LlmSoftwareBuilder      │
│  使用 ToolRegistry 中的  │
│  dev_tools 工具执行       │
└──────────┬───────────────┘
           │
           ▼
┌──────────────────────────┐
│ 3. 迭代编译 + 修复       │  ← 编译失败 → LLM 分析错误 → 修复代码 → 重试
│                          │     (最大迭代次数由 BuilderConfig 控制)
│  循环：                  │
│  cargo build --target    │
│    wasm32-wasip1         │
│  ├─ 成功 → 继续         │
│  └─ 失败 → LLM 修复     │
└──────────┬───────────────┘
           │
           ▼
┌──────────────────────────┐
│ 4. 验证 + 注册           │  ← 热加载到工具注册表
│                          │
│  register_wasm()         │
│  设置 Capabilities       │
│  启用工具                │
└──────────────────────────┘
```

### 3.3 构建需求定义

```rust
pub struct BuildRequirement {
    /// 工具名称
    pub name: String,
    /// 工具描述
    pub description: String,
    /// 软件类型
    pub software_type: SoftwareType,
    /// 编程语言
    pub language: Language,
    /// 功能需求列表
    pub requirements: Vec<String>,
    /// 安全能力需求
    pub capabilities: Option<Capabilities>,
    /// 已知错误信息（自修复模式下传入）
    pub error_context: Option<String>,
    /// 失败次数（自修复模式下传入）
    pub failure_count: Option<u32>,
}

pub enum SoftwareType {
    WasmTool,    // WASM 工具组件
    CliApp,      // CLI 应用
    Script,      // 脚本
}

pub enum Language {
    Rust,
    Python,
    JavaScript,
}
```

### 3.4 LlmSoftwareBuilder 实现

```rust
pub struct LlmSoftwareBuilder {
    config: BuilderConfig,
    llm: Arc<dyn LlmProvider>,
    tools: Arc<ToolRegistry>,
}
```

Builder 使用 `ToolRegistry` 中的开发工具（shell, read_file, write_file, list_dir, apply_patch）执行构建操作。构建过程相当于一个内嵌的迭代 LLM 代理循环：

1. **分析需求** — LLM 理解用户描述和技术约束
2. **生成项目结构** — 使用 write_file 创建 Cargo.toml、src/lib.rs
3. **编译** — 使用 shell 执行 `cargo build --target wasm32-wasip1`
4. **错误处理** — 编译失败时 LLM 读取错误信息并修复代码
5. **迭代** — 重复步骤 3-4 直到成功或达到最大迭代次数

### 3.5 BuildSoftwareTool（面向用户的工具）

```rust
pub struct BuildSoftwareTool {
    builder: Arc<dyn SoftwareBuilder>,
}
```

注册为 `build_software` 工具（受 `PROTECTED_TOOL_NAMES` 保护），允许在对话中通过自然语言触发构建。

### 3.6 自修复集成（与 `self_repair.rs` 协作）

自修复系统检测到损坏的工具时，自动调用 `SoftwareBuilder`：

```
detect_broken_tools()
    → BrokenTool { name, failure_count, last_error }
    → repair_broken_tool()
        → BuildRequirement {
            name: tool.name,
            error_context: tool.last_error,
            software_type: WasmTool,
            language: Rust,
          }
        → builder.build(requirement, context)
        → 成功: store.mark_tool_repaired()
        → 失败: RepairResult::Retry
```

### 3.7 工具代码模板

```rust
// 自动生成的 WASM 工具代码结构
use ironclaw_sdk::prelude::*;

#[tool(
    name = "ssl_checker",
    description = "检查网站 SSL 证书到期时间",
    version = "1.0.0"
)]
pub struct SslChecker;

impl Capabilities for SslChecker {
    fn required_capabilities() -> Vec<Capability> {
        vec![
            Capability::Http {
                hosts: vec![HostPattern::Any],
                methods: vec![Method::GET],
            },
        ]
    }
}

#[derive(Deserialize, JsonSchema)]
pub struct SslCheckerInput {
    #[schemars(description = "要检查 SSL 证书的网站 URL")]
    pub url: String,
}

#[tool_handler]
async fn execute(input: SslCheckerInput, ctx: ToolContext) -> Result<SslCheckerOutput> {
    // 工具逻辑...
}
```

## 4. 安全考量

- **沙箱执行**：所有生成的工具都在 WASM 沙箱中运行
- **代码审查**：自动静态分析 + 可选的用户手动审查
- **最小权限**：LLM 自动推断并声明最小必要权限
- **构建隔离**：构建过程使用独立的临时目录
- **生产安全**：生产代码禁止 `.unwrap()`/`.expect()`/`assert!()`（v0.19 强制策略）
- **来源追踪**：记录每个工具的生成提示和修改历史

## 5. 与其他子特性的关系

- **MCP 协议**：MCP 工具与动态构建的 WASM 工具在同一注册表中共存
- **插件架构**：生成的工具通过 `register_wasm()` 加载到 ToolRegistry
- **WASM 沙箱**：所有生成的工具在沙箱中运行
- **自修复**：自修复系统复用 Builder 动态修复损坏工具
- **Web 网关**：Web UI 的扩展页面可查看动态构建的工具
