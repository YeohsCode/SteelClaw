# WASM 沙箱 (WASM Sandbox)

> 所有不受信任的工具在隔离的 WebAssembly 容器中运行，采用基于能力的权限模型，确保工具无法越权访问系统资源。

## 1. 功能概述

WASM 沙箱是 IronClaw 安全架构的基石。通过将第三方工具编译为 WebAssembly Component 并在 `WasmToolRuntime` 受控环境中执行，实现了完全隔离、可审计执行和确定性运行。系统使用 `wasmtime` 引擎，支持 WIT（WASM Interface Types）接口定义。

## 2. 设计目标

| 目标 | 描述 | 优先级 |
|------|------|--------|
| 安全隔离 | 工具代码不能访问沙箱外的任何资源 | P0 |
| 基于能力的权限 | 通过 `Capabilities` 结构精细控制工具权限 | P0 |
| 性能开销最小 | WASM Component 执行性能接近原生 | P1 |
| 凭据注入 | 运行时从 SecretsStore 注入凭据，工具不接触明文 | P1 |
| OAuth 自动刷新 | 过期 Token 自动刷新（`OAuthRefreshConfig`） | P1 |
| 开发者友好 | 标准 WIT 接口，多语言编写工具 | P1 |

## 3. 核心机制

### 3.1 基于能力的权限模型（`Capabilities` 结构）

每个 WASM 工具在加载时通过 `Capabilities` 声明所需能力：

```rust
pub struct Capabilities {
    /// HTTP 请求能力
    pub http: Option<HttpCapability>,
    /// 工作空间文件访问
    pub workspace: Option<WorkspaceCapability>,
    /// 允许调用的其他工具
    pub tool_calls: Vec<String>,
}

pub struct HttpCapability {
    /// 允许的 HTTP 请求规则
    pub allow: Vec<HttpAllowRule>,
    /// 凭据映射（引用名 → 注入配置）
    pub credentials: HashMap<String, CredentialMapping>,
}
```

**能力类型详表：**

| 能力类型 | 描述 | 授权方式 |
|----------|------|----------|
| `http.allow` | 发起 HTTP 请求 | 需配合端点白名单（host + path + methods） |
| `http.credentials` | 读取指定凭据 | 通过 `CredentialMapping`，运行时从 SecretsStore 注入 |
| `tool_calls` | 调用其他已注册工具 | 需明确声明目标工具名称 |
| `workspace.read` | 读取工作空间文件 | 可指定路径模式 |
| `workspace.write` | 写入工作空间文件 | 可指定路径模式 |

### 3.2 沙箱生命周期

```
工具加载请求（register_wasm）
     │
     ▼
┌──────────────────┐
│ 1. prepare()     │  ← 验证 WASM Component + 编译（Module Cache）
│    模块编译验证   │     WIT 兼容性检查（v0.19）
└────────┬─────────┘
         │
         ▼
┌──────────────────┐
│ 2. 能力审查       │  ← 提取 Capabilities，审查声明的合理性
└────────┬─────────┘
         │
         ▼
┌──────────────────┐
│ 3. WasmToolWrapper│  ← 创建包裹器（含 Capabilities、SecretsStore、OAuthRefresh）
│   + 凭据映射提取  │     注入到 SharedCredentialRegistry
└────────┬─────────┘
         │
         ▼
┌──────────────────┐
│ 4. 注册到         │  ← 添加到 ToolRegistry（受 PROTECTED_TOOL_NAMES 保护）
│   ToolRegistry    │
└────────┬─────────┘
         │
         ▼
┌──────────────────┐
│ 5. 运行时执行     │  ← 每次调用创建隔离实例
│                  │     ResourceLimits 限制资源
└────────┬─────────┘
         │
         ▼
┌──────────────────┐
│ 6. 结果清理       │  ← sanitization 扫描输出
└──────────────────┘
```

### 3.3 资源限制（`ResourceLimits`）

每个 WASM 实例都受到严格的资源限制：

| 资源 | 默认限制 | 可配置 |
|------|----------|--------|
| 内存上限 | 64 MB | ✓ |
| CPU 时间 | 30 秒 | ✓ |
| HTTP 请求数 | 10 次 / 调用 | ✓ |
| 输出大小 | 1 MB | ✓ |
| 嵌套工具调用深度 | 3 层 | ✓ |

### 3.4 工具包裹器（WasmToolWrapper）

```rust
pub struct WasmToolWrapper {
    runtime: Arc<WasmToolRuntime>,
    prepared: PreparedModule,
    capabilities: Capabilities,
    description_override: Option<String>,
    schema_override: Option<serde_json::Value>,
    secrets_store: Option<Arc<dyn SecretsStore + Send + Sync>>,
    oauth_refresh: Option<OAuthRefreshConfig>,
}
```

**安全属性：**
- `requires_sanitization() -> true` — 输出始终经过安全清理
- `requires_approval()` — 根据工具声明决定是否需要用户审批

**凭据注入流程：**
1. 工具声明需要凭据引用（如 `github_token`）
2. 运行时从 `SecretsStore` 解密凭据
3. 在宿主边界注入到 HTTP 请求头/参数中
4. 如果 Token 过期且配置了 `OAuthRefreshConfig`，自动刷新

### 3.5 从数据库加载（完整性校验）

```rust
pub async fn register_wasm_from_storage(
    &self,
    store: &dyn WasmToolStore,
    runtime: &Arc<WasmToolRuntime>,
    user_id: &str,
    name: &str,
) -> Result<(), WasmRegistrationError> {
    // 1. 从 DB 加载工具 + WASM 二进制（含完整性验证）
    let tool = store.get_with_binary(user_id, name).await?;
    // 2. 加载存储的 Capabilities
    let caps = store.get_capabilities(tool.id).await?;
    // 3. 注册到 ToolRegistry
    self.register_wasm(...).await?;
}
```

## 4. 数据流转

```
                    WASM 沙箱边界
                         │
用户请求 ──► 代理循环 ──►│──► WASM 实例 ──► 宿主函数调用 ──►│──► 安全层 ──► 外部服务
                         │                                  │
                         │◄── 执行结果 ◄── 宿主函数返回 ◄──│◄── 响应 ◄──
                         │                                  │
                         │    凭据注入在宿主边界完成          │
```

## 5. 错误处理

| 错误类型 | 处理方式 | 用户可见信息 |
|----------|----------|-------------|
| WASM 编译失败 | `WasmError` | "WASM 模块无效或不兼容" |
| 权限不足 | 中止执行，记录审计日志 | "工具 X 缺少能力 Y" |
| 资源超限 | 强制终止，回收资源 | "工具执行超时/内存超限" |
| 白名单拒绝 | 阻止请求，记录日志 | "不允许访问目标 Z" |
| 泄露检测 | 阻止请求/响应，告警 | "检测到潜在凭据泄露" |
| 运行时错误 | 捕获异常，隔离影响 | "工具执行失败：..." |
| Storage 错误 | `WasmStorageError` | "WASM 存储操作失败" |

## 6. 安全考量

- **WASM Component 验证**：加载前验证模块结构完整性和 WIT 兼容性（v0.19）
- **无直接系统调用**：WASM 模块只能通过宿主函数与外部交互
- **内存隔离**：每个实例独立的线性内存，无法跨实例访问
- **凭据不可见**：工具代码无法获取凭据明文，仅在宿主边界注入
- **输出清理**：`requires_sanitization()` 确保输出经过安全处理
- **审计日志**：所有宿主函数调用均记录完整的调用参数和返回值
- **完整性校验**：从 DB 加载时验证 WASM 二进制完整性

## 7. 与其他子特性的关系

- **凭据保护**：WASM 沙箱是凭据隔离的物理边界，凭据在宿主侧注入
- **端点白名单**：在 `HttpCapability.allow` 中定义白名单规则
- **提示注入防御**：工具输出在返回 LLM 前经过 `ironclaw_safety` 内容清理
- **插件架构**：WASM 工具注册到统一的 `ToolRegistry`
- **动态构建**：`SoftwareBuilder` 生成的 WASM 工具遵循相同沙箱模型
