# 混合搜索 (Hybrid Search)

> 全文搜索 + 向量搜索，采用倒数排名融合（Reciprocal Rank Fusion），确保精确且语义丰富的检索结果。

## 1. 功能概述

混合搜索结合了传统全文搜索（关键词匹配）和现代向量搜索（语义相似度）的优势，通过倒数排名融合（RRF）算法合并两种搜索结果，提供既精确又语义丰富的检索能力。这使得 IronClaw 能够在大量记忆中快速找到最相关的信息。

## 2. 设计目标

| 目标 | 描述 | 优先级 |
|------|------|--------|
| 双重搜索 | 同时执行全文和向量搜索 | P0 |
| RRF 融合 | 使用 RRF 算法合并排序 | P0 |
| 低延迟 | 搜索延迟 < 100ms | P1 |
| 增量索引 | 新数据实时可搜索 | P1 |
| 多语言 | 支持中英文等多语言搜索 | P2 |

## 3. 核心机制

### 3.1 搜索流程

```
用户查询: "上周讨论的 API 设计方案"
     │
     ├──────────────────────┐
     │                      │
     ▼                      ▼
┌─────────────┐      ┌─────────────┐
│  全文搜索   │      │  向量搜索   │
│             │      │             │
│ PostgreSQL  │      │  pgvector   │
│ tsvector    │      │  向量相似度 │
│             │      │             │
│ 关键词:     │      │ Embedding:  │
│ "API"       │      │ [0.12, ...]│
│ "设计"      │      │             │
│ "方案"      │      │ 语义匹配    │
└──────┬──────┘      └──────┬──────┘
       │                     │
       │  排名列表 A         │  排名列表 B
       │                     │
       └──────────┬──────────┘
                  │
         ┌────────▼────────┐
         │  RRF 融合排序    │
         │                 │
         │  score = Σ      │
         │  1/(k + rank_i) │
         └────────┬────────┘
                  │
                  ▼
         最终排序结果
```

### 3.2 全文搜索

基于 PostgreSQL 内置的全文搜索能力：

```sql
-- 全文检索索引
CREATE INDEX idx_workspace_fts ON workspace_entries
USING gin(to_tsvector('simple', content));

-- 搜索查询示例
SELECT id, path, content,
       ts_rank(to_tsvector('simple', content), query) AS rank
FROM workspace_entries,
     plainto_tsquery('simple', '上周 API 设计方案') query
WHERE to_tsvector('simple', content) @@ query
ORDER BY rank DESC
LIMIT 20;
```

**全文搜索特性：**

| 特性 | 实现 | 说明 |
|------|------|------|
| 分词 | PostgreSQL `simple` / `zhparser` | 支持中英文分词 |
| 权重 | `setweight` | 标题 > 内容 > 标签 |
| 模糊匹配 | `pg_trgm` | 支持近似字符串匹配 |
| 高亮 | `ts_headline` | 搜索结果高亮 |

### 3.3 向量搜索

基于 pgvector 的向量相似度搜索：

```sql
-- 向量索引
CREATE INDEX idx_workspace_embedding ON workspace_entries
USING ivfflat(embedding vector_cosine_ops)
WITH (lists = 100);

-- 向量搜索查询示例
SELECT id, path, content,
       1 - (embedding <=> $1::vector) AS similarity
FROM workspace_entries
WHERE embedding IS NOT NULL
ORDER BY embedding <=> $1::vector
LIMIT 20;
```

**向量搜索特性：**

| 特性 | 实现 | 说明 |
|------|------|------|
| Embedding 模型 | 可配置 | 默认使用 LLM 提供商的 embedding API |
| 向量维度 | 可配置 | 根据模型决定（如 1536、768 等） |
| 索引类型 | IVFFlat / HNSW | HNSW 更快但占更多内存 |
| 距离度量 | 余弦相似度 | `<=>` 操作符 |

### 3.4 倒数排名融合 (RRF)

```rust
pub struct RrfFusion {
    /// 融合常数 k（默认 60，来自原始论文推荐值）
    pub k: f64,
    /// 全文搜索权重
    pub fts_weight: f64,   // 默认: 1.0
    /// 向量搜索权重
    pub vec_weight: f64,   // 默认: 1.0
}

impl RrfFusion {
    /// 计算 RRF 融合分数
    pub fn fuse(&self, results: &[SearchResult]) -> Vec<ScoredResult> {
        let mut scores: HashMap<String, f64> = HashMap::new();
        
        // 全文搜索结果的 RRF 分数
        for (rank, result) in fts_results.iter().enumerate() {
            let score = self.fts_weight / (self.k + rank as f64 + 1.0);
            *scores.entry(result.id.clone()).or_default() += score;
        }
        
        // 向量搜索结果的 RRF 分数
        for (rank, result) in vec_results.iter().enumerate() {
            let score = self.vec_weight / (self.k + rank as f64 + 1.0);
            *scores.entry(result.id.clone()).or_default() += score;
        }
        
        // 按融合分数排序
        let mut fused: Vec<_> = scores.into_iter().collect();
        fused.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        fused
    }
}
```

**RRF 公式：**

```
RRF_score(d) = Σ (weight_i / (k + rank_i(d)))

其中：
- d 为文档
- k 为融合常数（默认 60）
- rank_i(d) 为文档 d 在第 i 种搜索中的排名
- weight_i 为第 i 种搜索的权重
```

### 3.5 Embedding 管道

```
新内容写入
     │
     ▼
┌──────────────┐
│ 文本预处理   │  ← 分块、清洗、标准化
└──────┬───────┘
       │
       ▼
┌──────────────┐
│ 分块策略     │  ← 按段落/固定长度/语义边界
└──────┬───────┘
       │
       ▼
┌──────────────┐
│ Embedding    │  ← 调用 LLM 提供商 API
│ 生成         │
└──────┬───────┘
       │
       ▼
┌──────────────┐
│ 存储         │  ← 文本 + 向量 + 元数据
└──────────────┘
```

**分块策略：**

| 策略 | 描述 | 适用场景 |
|------|------|----------|
| 固定长度 | 按字符数分块（含重叠） | 通用文本 |
| 段落分块 | 按段落边界分块 | 结构化文档 |
| 语义分块 | 按语义边界分块 | 长文本 |
| 自定义 | 用户定义分块规则 | 特殊格式 |

## 4. 搜索 API

```rust
pub struct SearchQuery {
    /// 查询文本
    pub query: String,
    /// 搜索模式
    pub mode: SearchMode,
    /// 结果数量限制
    pub limit: usize,           // 默认: 10
    /// 路径过滤
    pub path_filter: Option<String>,
    /// 标签过滤
    pub tag_filter: Option<Vec<String>>,
    /// 最小相似度阈值
    pub min_score: Option<f64>, // 默认: 0.1
}

pub enum SearchMode {
    /// 仅全文搜索
    FullText,
    /// 仅向量搜索
    Vector,
    /// 混合搜索（默认）
    Hybrid { k: f64, fts_weight: f64, vec_weight: f64 },
}
```

## 5. 性能优化

| 优化措施 | 描述 | 效果 |
|----------|------|------|
| 并行搜索 | 全文和向量搜索并行执行 | 延迟降低 ~40% |
| 索引预热 | 启动时加载索引到内存 | 首次查询无冷启动 |
| 缓存 | 缓存高频查询的 embedding | 减少 API 调用 |
| 部分索引 | 仅索引最近的内容 | 减少索引大小 |

## 6. 安全考量

- **加密存储**：向量数据和文本内容均加密存储
- **权限隔离**：搜索结果受工作空间权限控制
- **无外泄**：搜索查询和结果不发送到外部服务（embedding 除外）
- **审计日志**：记录搜索查询用于隐私审计

## 7. 与其他子特性的关系

- **工作空间文件系统**：搜索的数据源来自工作空间
- **身份文件**：搜索上下文受身份文件影响（如偏好语言）
- **代理循环**：代理循环在生成回复前自动检索相关记忆
