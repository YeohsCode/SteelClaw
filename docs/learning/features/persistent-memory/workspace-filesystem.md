# 工作空间文件系统 (Workspace Filesystem)

> 灵活的基于路径的存储，用于笔记、日志和上下文，为 AI 助手提供结构化的持久记忆。

## 1. 功能概述

工作空间文件系统为 IronClaw 提供了一个类似传统文件系统的持久化存储层。用户和 AI 助手可以在工作空间中创建、读取、修改和组织文件（笔记、日志、配置等）。最新版本引入了分层记忆架构（`MemoryLayer`）和基于敏感度的隐私写入重定向（`PrivacyClassifier`），支持 Private/Shared 分层以及敏感内容自动重定向到私有层。

## 2. 设计目标

| 目标 | 描述 | 优先级 |
|------|------|--------|
| 路径寻址 | 支持层级路径访问文件 | P0 |
| 可搜索 | 所有内容可通过混合搜索检索 | P0 |
| 灵活结构 | 支持自由的目录和文件组织 | P1 |
| 版本追踪 | 文件修改的版本历史 | P1 |
| 标签系统 | 支持文件标签分类 | P2 |

## 3. 核心机制

### 3.1 工作空间结构

```
workspace/
├── notes/                      # 用户笔记
│   ├── meetings/
│   │   ├── 2024-01-15.md
│   │   └── 2024-01-20.md
│   ├── ideas/
│   │   └── project-alpha.md
│   └── daily/
│       ├── 2024-01-18.md
│       └── 2024-01-19.md
├── logs/                       # 系统日志
│   ├── tool-executions/
│   └── conversations/
├── context/                    # 上下文信息
│   ├── projects/
│   │   └── current-project.md
│   └── preferences/
│       └── code-style.md
├── knowledge/                  # 知识库
│   ├── tech/
│   │   └── rust-patterns.md
│   └── domain/
│       └── industry-terms.md
└── identity.md                 # 身份文件
```

### 3.2 数据模型

```rust
pub struct WorkspaceEntry {
    /// 唯一 ID
    pub id: i64,
    /// 文件路径（如 "/notes/meetings/2024-01-15.md"）
    pub path: String,
    /// 文件内容
    pub content: String,
    /// 内容类型
    pub content_type: ContentType,
    /// 标签
    pub tags: Vec<String>,
    /// 向量嵌入（用于语义搜索）
    pub embedding: Option<Vec<f32>>,
    /// 创建时间
    pub created_at: DateTime<Utc>,
    /// 最后修改时间
    pub updated_at: DateTime<Utc>,
    /// 修改版本号
    pub version: i32,
    /// 元数据
    pub metadata: serde_json::Value,
}

pub enum ContentType {
    /// Markdown 文本
    Markdown,
    /// 纯文本
    PlainText,
    /// JSON 数据
    Json,
    /// YAML 配置
    Yaml,
    /// 日志条目
    Log,
}
```

### 3.3 文件操作 API

```rust
pub trait WorkspaceOperations {
    /// 创建或更新文件
    async fn write(&self, path: &str, content: &str, tags: &[String]) -> Result<WorkspaceEntry>;
    
    /// 读取文件内容
    async fn read(&self, path: &str) -> Result<WorkspaceEntry>;
    
    /// 列出目录内容
    async fn list(&self, path: &str) -> Result<Vec<WorkspaceEntry>>;
    
    /// 删除文件
    async fn delete(&self, path: &str) -> Result<()>;
    
    /// 移动/重命名文件
    async fn rename(&self, from: &str, to: &str) -> Result<()>;
    
    /// 搜索文件
    async fn search(&self, query: &SearchQuery) -> Result<Vec<SearchResult>>;
    
    /// 获取文件版本历史
    async fn history(&self, path: &str) -> Result<Vec<VersionEntry>>;
    
    /// 追加内容（适用于日志）
    async fn append(&self, path: &str, content: &str) -> Result<()>;
}
```

### 3.4 数据库存储

```sql
-- 工作空间条目表
CREATE TABLE workspace_entries (
    id          BIGSERIAL PRIMARY KEY,
    path        TEXT NOT NULL UNIQUE,
    content     TEXT NOT NULL,
    content_type TEXT NOT NULL DEFAULT 'markdown',
    tags        TEXT[] DEFAULT '{}',
    embedding   vector(1536),        -- pgvector 向量字段
    metadata    JSONB DEFAULT '{}',
    version     INTEGER DEFAULT 1,
    created_at  TIMESTAMPTZ DEFAULT NOW(),
    updated_at  TIMESTAMPTZ DEFAULT NOW()
);

-- 版本历史表
CREATE TABLE workspace_versions (
    id          BIGSERIAL PRIMARY KEY,
    entry_id    BIGINT REFERENCES workspace_entries(id),
    version     INTEGER NOT NULL,
    content     TEXT NOT NULL,
    changed_by  TEXT,               -- 'user' | 'agent' | 'tool'
    change_desc TEXT,
    created_at  TIMESTAMPTZ DEFAULT NOW()
);

-- 索引
CREATE INDEX idx_workspace_path ON workspace_entries(path);
CREATE INDEX idx_workspace_tags ON workspace_entries USING gin(tags);
CREATE INDEX idx_workspace_fts ON workspace_entries 
    USING gin(to_tsvector('simple', content));
CREATE INDEX idx_workspace_embedding ON workspace_entries 
    USING ivfflat(embedding vector_cosine_ops) WITH (lists = 100);
```

### 3.5 自动索引管道

```
文件写入/更新
     │
     ├───────────────────┐
     │                   │
     ▼                   ▼
┌─────────────┐   ┌─────────────┐
│  全文索引   │   │ 向量索引    │
│             │   │             │
│ tsvector    │   │ embedding   │
│ 自动更新    │   │ 异步生成    │
│             │   │             │
└─────────────┘   └─────────────┘
```

**索引触发策略：**

| 操作 | 全文索引 | 向量索引 |
|------|----------|----------|
| 创建文件 | 同步更新 | 异步生成 |
| 修改文件 | 同步更新 | 异步重新生成 |
| 删除文件 | 同步移除 | 同步移除 |
| 批量导入 | 批量更新 | 批量异步生成 |

### 3.6 路径约定

| 路径前缀 | 用途 | 说明 |
|----------|------|------|
| `/notes/` | 用户笔记 | 由用户或 AI 创建的笔记 |
| `/logs/` | 系统日志 | 自动记录的操作日志 |
| `/context/` | 上下文信息 | 当前工作上下文和项目信息 |
| `/knowledge/` | 知识库 | 持久化的知识文档 |
| `/tasks/` | 任务记录 | 任务的执行计划和结果 |
| `/identity.md` | 身份文件 | AI 助手的个性和偏好设定 |

## 4. 分层记忆架构（v0.19+）

### 4.1 MemoryLayer 模型

每个工作空间可以配置多个内存层，通过 `MEMORY_LAYERS` 环境变量配置（JSON 数组）：

```rust
pub struct MemoryLayer {
    pub name: String,              // 层名称（如 "private", "shared"）
    pub scope: String,             // DB 查询的 user_id 作用域
    pub writable: bool,            // 是否可写（默认 true）
    pub sensitivity: LayerSensitivity,  // Private 或 Shared
}
```

层敏感度类型：
- `Private`：个人层（默认），仅当前用户可见
- `Shared`：共享层，多用户可见，敏感内容会被自动重定向

### 4.2 隐私分类器（PrivacyClassifier）

写入共享层时，系统自动对内容进行敏感度分类：

| 检测类型 | 示例 | 信心度 |
|----------|----|-------|
| SSN 社保号 | `123-45-6789` | 1.0 |
| 信用卡号 | `4111 1111 1111 1111` | 1.0 |
| 密码/API Key | `password`, `api_key`, `auth_token` | 1.0 |

当检测到敏感内容时，写入自动从共享层重定向到私有层，并通过 `MemoryWriteResponse` 通知前端。

还支持通过 `ConfigurablePrivacyClassifier` 使用自定义正则模式。

## 5. 安全考量

- **加密存储**：敏感文件可单独加密（通过标签标记 `sensitive`）
- **访问控制**：工具对工作空间的访问受 WASM 沙箱能力控制
- **版本保护**：删除操作先软删除，定期清理
- **备份支持**：支持导出工作空间用于备份
- **隐私重定向**：敏感内容自动从共享层重定向到私有层
- **层验证**：层名称严格验证（字母数字 + `_-`，最多 64 字符，无重复）
- **路径安全**：拒绝绝对文件系统路径并提供修正路由

## 5. 与其他子特性的关系

- **混合搜索**：工作空间是搜索的数据源
- **身份文件**：身份文件是工作空间中的特殊文件
- **代理循环**：代理循环自动读写工作空间中的上下文
- **定时任务**：定时任务可以自动维护工作空间（清理、归档等）
