# 插件架构 (Plugin Architecture)

> 无需重启即可加载新的 WASM 工具和渠道，实现系统能力的热扩展。

## 1. 功能概述

插件架构是 IronClaw 扩展能力的基础设施。它基于扩展管理器（`ExtensionManager`）和工具注册表（`ToolRegistry`）两大核心组件，提供了一套完整的生命周期管理机制（发现、安装、认证、激活、升级、卸载），支持热加载 WASM 工具和 MCP 服务器。最新版本扩展了 `validate_tool_schema` 验证器（支持 `oneOf`/`anyOf`/`allOf` 组合器和深度嵌套防护）、工具级 Webhook 签名验证，并新增了 GitHub Copilot 和 OpenAI Codex 作为 LLM 提供商的集成。

## 2. 设计目标

| 目标 | 描述 | 优先级 |
|------|------|--------|
| 热加载 | 无需重启即可加载/卸载插件 | P0 |
| 标准接口 | 统一的 `Tool` trait 接口 | P0 |
| 安全隔离 | WASM 工具在沙箱中运行，内置名保护 | P0 |
| 版本管理 | 支持扩展版本化和 WIT 兼容检查（v0.19） | P1 |
| 注册表目录 | JSON manifest 驱动的扩展注册表（v0.19） | P1 |
| OAuth 认证 | 内置 OAuth 2.1 流程支持 | P1 |

## 3. 核心机制（基于实际代码 `tools/registry.rs`）

### 3.1 插件类型

```
┌──────────────────────────────────────────────────────────────┐
│                       ToolRegistry                           │
│                                                              │
│  ┌──────────┐  ┌──────────┐  ┌───────┐  ┌──────────────┐  │
│  │ 内置工具 │  │ WASM 工具│  │ MCP   │  │ 动态构建工具 │  │
│  │          │  │          │  │ 工具  │  │              │  │
│  │ • echo   │  │ • 搜索   │  │ • git │  │ • Builder    │  │
│  │ • shell  │  │ • 天气   │  │ • jira│  │   生成的工具 │  │
│  │ • http   │  │ • 翻译   │  │ • ...│  │              │  │
│  │ • ...    │  │ • 自定义 │  │       │  │              │  │
│  └──────────┘  └──────────┘  └───────┘  └──────────────┘  │
│                                                              │
│  ┌────────────────────────────────────────────────────────┐ │
│  │ PROTECTED_TOOL_NAMES（受保护名称，不可被外部覆盖）     │ │
│  │ echo, time, json, http, shell, read_file, write_file,  │ │
│  │ list_dir, apply_patch, memory_*, create_job, list_jobs,│ │
│  │ build_software, tool_*, routine_*, event_emit,         │ │
│  │ skill_*, message, web_fetch, restart, image_*,         │ │
│  │ tool_info                                              │ │
│  └────────────────────────────────────────────────────────┘ │
└──────────────────────────────────────────────────────────────┘
```

### 3.2 工具注册表（`ToolRegistry`）

```rust
pub struct ToolRegistry {
    /// 所有已注册工具（name → Tool 实现）
    tools: RwLock<HashMap<String, Arc<dyn Tool>>>,
    /// 受保护的内置工具名称（不可被外部覆盖）
    builtin_names: RwLock<HashSet<String>>,
    /// 共享凭据注册表（WASM → HTTP 工具注入）
    credential_registry: Option<Arc<SharedCredentialRegistry>>,
    /// Secrets Store（凭据注入）
    secrets_store: Option<Arc<dyn SecretsStore + Send + Sync>>,
    /// 内置工具速率限制器
    rate_limiter: RateLimiter,
}
```

**注册方法层级：**

| 方法 | 用途 | 备注 |
|------|------|------|
| `register_builtin_tools()` | 注册核心工具（echo, time, json, http） | 启动时调用 |
| `register_dev_tools()` | 注册开发工具（shell, read_file, write_file, list_dir, apply_patch） | 容器/本地模式 |
| `register_memory_tools(workspace)` | 注册记忆工具（search, write, read, tree） | 需要 Workspace |
| `register_job_tools(...)` | 注册任务工具（create, list, status, cancel, events, prompt） | 需要 ContextManager |
| `register_extension_tools(manager)` | 注册扩展管理工具（search, install, auth, activate, list, remove, upgrade, info） | v0.19 新增 upgrade + info |
| `register_routine_tools(store, engine)` | 注册 Routine 工具（create, list, update, delete, fire, history, event_emit） | 需要 RoutineEngine |
| `register_skill_tools(registry, catalog)` | 注册 Skill 工具（list, search, install, remove） | 需要 SkillCatalog |
| `register_builder_tool(llm, config)` | 注册软件构建工具 | 需要 LLM Provider |
| `register_image_tools(...)` | 注册图像工具（generate, edit） | 需要 API Key |
| `register_vision_tools(...)` | 注册视觉工具（analyze） | 需要视觉模型 |
| `register_message_tools(channels)` | 注册消息发送工具 | 需要 ChannelManager |
| `register_secrets_tools(store)` | 注册密钥管理工具（list, delete） | v0.17+ |

### 3.3 扩展生命周期

```
┌────────┐   ┌──────────┐   ┌──────────┐   ┌────────┐   ┌──────────┐
│  发现  │──►│   安装   │──►│   认证   │──►│  激活  │──►│   升级   │
│        │   │          │   │          │   │        │   │          │
│ 注册表 │   │ 下载     │   │ OAuth    │   │ 加载   │   │ 版本比对 │
│ 搜索   │   │ WASM或   │   │ 2.1/API  │   │ WASM   │   │ WIT兼容  │
│ 或手动 │   │ MCP配置  │   │ Key配置  │   │ 注册   │   │ 热替换   │
└────────┘   └──────────┘   └──────────┘   └────────┘   └──────────┘
                                                │               │
                                                ▼               │
                                           ┌──────────┐        │
                                           │   卸载   │◄───────┘
                                           │          │
                                           │ 注销工具 │
                                           │ 资源回收 │
                                           └──────────┘
```

### 3.4 WASM 工具注册（基于实际代码）

```rust
pub struct WasmToolRegistration<'a> {
    pub name: &'a str,
    pub wasm_bytes: &'a [u8],
    pub runtime: &'a Arc<WasmToolRuntime>,
    pub capabilities: Capabilities,
    pub limits: Option<ResourceLimits>,
    pub description: Option<&'a str>,
    pub schema: Option<serde_json::Value>,
    pub secrets_store: Option<Arc<dyn SecretsStore + Send + Sync>>,
    pub oauth_refresh: Option<OAuthRefreshConfig>,
}
```

完整注册流程：
1. **Prepare** — 验证和编译 WASM Component
2. **提取凭据映射** — 从 Capabilities.http.credentials 提取
3. **创建 WasmToolWrapper** — 含运行时、能力、可选描述/Schema/Secrets/OAuth
4. **注册到 ToolRegistry** — 受 `PROTECTED_TOOL_NAMES` 保护
5. **同步凭据映射** — 注入到 `SharedCredentialRegistry`（供 HTTP 工具使用）

### 3.5 注册表 Manifest（v0.19 新增，`registry/` 目录）

扩展定义从代码硬编码迁移到 JSON Manifest 文件：

```json
{
  "name": "weather_tool",
  "version": "1.2.0",
  "description": "获取全球天气信息",
  "type": "wasm",
  "capabilities": {
    "http": [
      { "host": "api.openweathermap.org", "paths": ["/data/2.5/*"], "methods": ["GET"] }
    ],
    "credentials": ["openweather_api_key"]
  }
}
```

### 3.6 扩展版本化和 WIT 兼容检查（v0.19）

- WASM 扩展安装时进行 WIT（WASM Interface Types）兼容性检查
- 确保扩展 ABI 与当前 IronClaw 运行时兼容
- `tool_upgrade` 工具支持在对话中升级扩展版本

### 3.7 工具域划分

```rust
pub enum ToolDomain {
    Orchestrator,  // 编排域：echo, time, json, http（主进程安全）
    Container,     // 容器域：shell, read_file, write_file（沙箱内执行）
}
```

`tool_definitions_for_domain()` 支持按域过滤工具定义，确保容器域工具不在主进程中暴露。

## 4. 安全考量

- **名称保护**：`PROTECTED_TOOL_NAMES` 防止外部工具覆盖内置安全关键工具
- **沙箱运行**：所有 WASM 工具在沙箱中运行
- **完整性验证**：从 DB 加载 WASM 工具时进行完整性校验
- **能力最小化**：工具只能使用 Manifest 中声明的能力
- **速率限制**：内置工具共享 `RateLimiter` 防止滥用
- **凭据隔离**：凭据通过 `SharedCredentialRegistry` 跨工具安全共享，工具代码无法获取明文
- **Schema 验证**：`validate_tool_schema` 支持 `oneOf`/`anyOf`/`allOf` 组合器变体递归验证，最大嵌套深度 16 层阻止恶意 schema 棈溢出
- **Webhook 签名验证**：工具级 `webhook_capability()` 支持共享密钥/签名验证，在调用工具前验证请求
- **LLM 提供商集成**：新增 GitHub Copilot（自动 Token 交换 + 401 重试）和 OpenAI Codex 提供商，均支持 `unsupported_params` 配置

## 5. 与其他子特性的关系

- **动态工具构建**：`SoftwareBuilder` 生成的工具通过 `register_wasm()` 加载
- **MCP 协议**：MCP 工具通过 `McpToolWrapper` 注册到同一注册表
- **WASM 沙箱**：工具的运行时安全由 `WasmToolRuntime` 保证
- **Web 网关**：Web UI 的扩展页面提供完整的生命周期管理界面
- **自修复**：损坏工具通过 `SoftwareBuilder` 自动重建并重新注册
- **技能系统**：Skill 工具通过 `register_skill_tools()` 独立注册
