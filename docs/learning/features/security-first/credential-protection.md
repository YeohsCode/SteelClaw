# 凭据保护 (Credential Protection)

> 密钥永远不会暴露给工具；在宿主边界注入并进行泄露检测，确保敏感信息绝不外泄。

## 1. 功能概述

凭据保护是 IronClaw 安全体系中保护用户敏感信息（API 密钥、令牌、密码等）的关键机制。其核心思想是：**工具永远不知道凭据的明文值**。凭据通过 `SecretsStore` trait 进行加密存储和管理，仅在宿主边界即将发出 HTTP 请求时注入，并在响应返回后进行泄露扫描。系统还支持 OAuth Token 自动刷新、跨工具凭据共享（`SharedCredentialRegistry`）、Gemini CLI OAuth 集成、以及 Shell 子进程环境变量擦除防止凭据泄露。

## 2. 设计目标

| 目标 | 描述 | 优先级 |
|------|------|--------|
| 密钥不可见 | 工具代码无法获取凭据明文 | P0 |
| 泄露防护 | 检测并阻止凭据通过任何通道外泄 | P0 |
| 加密存储 | 凭据以 AES-256-GCM 加密存储在 PostgreSQL 中 | P0 |
| 引用式访问 | 工具通过引用名使用凭据，不接触明文 | P1 |
| OAuth 自动刷新 | Token 过期时自动刷新（v0.17+） | P1 |
| 安全密钥生成 | 使用 `OsRng` 生成加密安全密钥（v0.19） | P0 |

## 3. 核心机制

### 3.1 SecretsStore Trait（基于实际代码）

```rust
#[async_trait]
pub trait SecretsStore: Send + Sync {
    /// 创建或更新加密密钥
    async fn create(&self, user_id: &str, params: CreateSecretParams) -> Result<(), SecretError>;

    /// 获取解密后的密钥值
    async fn get_decrypted(&self, user_id: &str, name: &str) -> Result<SecretValue, SecretError>;

    /// 列出已存储的密钥（不含明文值）
    async fn list(&self, user_id: &str) -> Result<Vec<SecretMetadata>, SecretError>;

    /// 删除密钥
    async fn delete(&self, user_id: &str, name: &str) -> Result<(), SecretError>;
}
```

### 3.2 凭据生命周期

```
用户配置凭据 / OAuth 回调
     │
     ▼
┌──────────────────┐
│ 1. 加密存储       │  ← AES-256-GCM 加密，OsRng 生成密钥（v0.19）
│                  │     PostgreSQL 持久化
└────────┬─────────┘
         │
         ▼
┌──────────────────┐
│ 2. 引用注册       │  ← 为凭据生成引用名(如 `mcp_github_access_token`)
│                  │     WASM 工具通过 CredentialMapping 声明
└────────┬─────────┘
         │
         ▼
┌──────────────────┐
│ 3. 跨工具共享     │  ← SharedCredentialRegistry 收集所有 WASM 工具的映射
│                  │     HTTP 工具可透明使用 WASM 工具声明的凭据
└────────┬─────────┘
         │
         ▼
┌──────────────────┐
│ 4. 运行时注入     │  ← 在宿主边界将凭据注入到请求头/参数中
│                  │     MCP: build_request_headers() 注入 Bearer Token
└────────┬─────────┘
         │
         ▼
┌──────────────────┐
│ 5. 自动刷新       │  ← OAuthRefreshConfig 检测 Token 过期
│                  │     自动使用 refresh_token 获取新 access_token
└────────┬─────────┘
         │
         ▼
┌──────────────────┐
│ 6. 泄露扫描       │  ← 扫描所有出站请求和入站响应
│                  │     ironclaw_safety crate 提供泄露检测
└──────────────────┘
```

### 3.3 加密存储设计

```
                          系统密钥（OsRng 生成）
                                    │
                                    │ AES-256-GCM
                                    ▼
┌─────────────────────────────────────────────────────────┐
│                    PostgreSQL 数据库                     │
│                                                         │
│  ┌──────────────────────────────────────────────────┐   │
│  │  secrets 表                                       │   │
│  │                                                   │   │
│  │  user_id  │ name              │ encrypted │ nonce │   │
│  │  user_1   │ github_token      │ <AES-GCM> │ <12B> │   │
│  │  user_1   │ mcp_notion_token  │ <AES-GCM> │ <12B> │   │
│  │  user_1   │ openai_key        │ <AES-GCM> │ <12B> │   │
│  │  user_1   │ slack_bot_token   │ <AES-GCM> │ <12B> │   │
│  └──────────────────────────────────────────────────┘   │
└─────────────────────────────────────────────────────────┘
```

**加密方案详情：**

- **算法**：AES-256-GCM（提供认证加密）
- **密钥生成**：`OsRng`（v0.19 迁移，替换之前的固定 seed，确保加密安全）
- **每个凭据**：独立的随机 Nonce（12 字节），防止模式分析
- **存储**：PostgreSQL（支持用户级隔离，`user_id` 分区）

### 3.4 凭据注入机制

#### WASM 工具凭据注入

```rust
pub struct CredentialMapping {
    /// 凭据引用名（SecretStore 中的 key）
    pub secret_name: String,
    /// 注入点（Header / QueryParam / BearerToken）
    pub injection: InjectionConfig,
}
```

WASM 工具通过 `HttpCapability.credentials` 声明凭据映射，运行时自动注入。

#### MCP 服务器凭据注入

```rust
// McpClient.build_request_headers()
async fn build_request_headers(&self) -> Result<HashMap<String, String>, ToolError> {
    let mut headers = self.custom_headers.clone();

    // 仅当用户未设置自定义 Authorization 时注入 OAuth Token
    let has_custom_auth = self.custom_headers.keys()
        .any(|k| k.eq_ignore_ascii_case("authorization"));
    if !has_custom_auth {
        if let Some(token) = self.get_access_token().await? {
            headers.insert("Authorization", format!("Bearer {}", token));
        }
    }
    // 注入 Session ID（如有）
    if let Some(session_id) = session_manager.get_session_id(&self.server_name).await {
        headers.insert("Mcp-Session-Id", session_id);
    }
    Ok(headers)
}
```

**关键设计**：用户显式设置的 `Authorization` Header 不会被 OAuth Token 覆盖。

#### 共享凭据注册表（SharedCredentialRegistry）

`SharedCredentialRegistry` 跨工具共享凭据映射，使 HTTP 内置工具能透明使用 WASM 工具声明的凭据：

```rust
// WASM 工具注册时提取凭据映射
let credential_mappings = reg.capabilities.http.credentials.values().collect();
// 注入到共享注册表
credential_registry.add_mappings(credential_mappings);
```

### 3.5 OAuth 自动刷新

```rust
pub struct OAuthRefreshConfig {
    pub token_url: String,
    pub client_id: String,
    pub client_secret: Option<String>,
    pub secret_name: String,
    pub provider: Option<String>,
}
```

刷新流程：
1. HTTP 请求返回 401/Unauthorized
2. 检测到配置了 `OAuthRefreshConfig`
3. 使用 `refresh_token` 调用 `token_url` 获取新 `access_token`
4. 更新 SecretsStore 中的加密 Token
5. 重试原始请求

### 3.6 泄露检测 (Leak Detection)

双向扫描机制，确保凭据不会通过请求或响应泄露：

```
请求方向（出站）：
  WASM 输出 ──► 泄露扫描 ──► 凭据注入 ──► 发送请求
                  │
                  └─ ironclaw_safety 检测 WASM 是否尝试嵌入凭据

响应方向（入站）：
  外部响应 ──► 泄露扫描 ──► 返回 WASM
                  │
                  └─ 检测响应中是否意外包含凭据值
```

### 3.7 用户端密钥管理工具（v0.17+）

通过 LLM 对话管理密钥：

| 工具 | 描述 |
|------|------|
| `secret_list` | 列出已存储的密钥（仅名称和元数据，不含明文） |
| `secret_delete` | 删除指定密钥 |

## 4. 安全考量

- **OsRng 密钥**：加密密钥使用 `OsRng` 生成（v0.19 修复，确保加密安全而非确定性）
- **内存安全**：凭据明文在内存中使用后立即清零（Zeroize / `SecretValue`）
- **不可逆设计**：工具 API 中不存在获取凭据明文的接口
- **审计追踪**：每次凭据使用都记录在审计日志中（不含明文）
- **权限隔离**：每个工具只能使用其声明并被授权的凭据
- **用户级隔离**：SecretsStore 按 `user_id` 分区，防止跨用户访问
- **HTML 安全**：DOMPurify 替换正则 HTML 清理器（v0.16）防止 XSS 泄露
- **Shell 环境擦除**：子进程仅继承安全环境变量（`SAFE_ENV_VARS`），API Key 不会泄露到 `env`/`printenv`
- **参数脱敏**：工具的 `sensitive_params()` 声明在日志、Hook、审批 UI 中自动替换为 `[REDACTED]`
- **Gemini OAuth**：支持复用 Gemini CLI OAuth 凭据（PKCE + Cloud Code API）

## 5. 错误处理

| 错误场景 | 处理方式 | 用户通知 |
|----------|----------|----------|
| 凭据不存在 | `SecretError::NotFound` | "凭据 X 未找到，请运行认证" |
| 解密失败 | 中止并告警 | "凭据解密失败，可能需要重新配置" |
| 泄露检测触发 | 阻止请求，记录事件 | "检测到凭据泄露风险，请求已阻止" |
| Token 过期 | 自动刷新（如有 refresh_token） | 静默刷新或提示重新认证 |
| OAuth 回调失败 | 通知 UI + 清除 auth mode | "认证失败：[错误详情]" |

## 6. 与其他子特性的关系

- **WASM 沙箱**：沙箱是凭据隔离的物理屏障，确保工具代码无法直接读取凭据
- **端点白名单**：凭据注入后，请求仍需通过白名单验证
- **提示注入防御**：`ironclaw_safety` crate 防止 LLM 被诱导向工具透露凭据信息
- **MCP 协议**：MCP 客户端通过 SecretsStore 获取 OAuth Token
- **Web 网关**：OAuth 回调通过 Web 网关的公共端点接收和处理
