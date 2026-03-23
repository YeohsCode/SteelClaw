# SteelClaw — Multi-tenant Database Schema Extension

> **Base**: IronClaw migrations V1–V13 (PostgreSQL 16 + pgvector)  
> **Migration**: V14__multi_tenant.sql  
> **Date**: 2026-03-23

---

## 设计原则

1. **向后兼容**: 所有改动为 `ADD COLUMN` 或 `CREATE TABLE`，不删除现有列
2. **租户隔离**: 通过 `tenant_id` (= `user_id`) 列 + 查询级过滤实现，预留 RLS 升级路径
3. **渐进迁移**: 现有数据的 `user_id = 'default'` 保持不变，新用户使用 UUID

---

## 新增表

### users — 用户账户

```sql
CREATE TABLE users (
    id            UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    email         TEXT        NOT NULL UNIQUE,
    display_name  TEXT        NOT NULL DEFAULT '',
    password_hash TEXT        NOT NULL,
    status        TEXT        NOT NULL DEFAULT 'active',
    -- 'active', 'suspended', 'pending_verification'
    role          TEXT        NOT NULL DEFAULT 'user',
    -- 'user', 'admin'
    email_verified BOOLEAN    NOT NULL DEFAULT false,
    last_login_at TIMESTAMPTZ,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_users_email ON users (email);
CREATE INDEX idx_users_status ON users (status);

CREATE TRIGGER update_users_updated_at
    BEFORE UPDATE ON users
    FOR EACH ROW
    EXECUTE FUNCTION update_updated_at_column();
```

### user_tokens — JWT Refresh Token 管理

```sql
CREATE TABLE user_tokens (
    id            UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id       UUID        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash    TEXT        NOT NULL UNIQUE,
    -- SHA-256 of refresh token; never store raw token
    device_info   TEXT,
    -- "web", "desktop-macos", "desktop-windows" etc.
    expires_at    TIMESTAMPTZ NOT NULL,
    revoked       BOOLEAN     NOT NULL DEFAULT false,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_user_tokens_user ON user_tokens (user_id);
CREATE INDEX idx_user_tokens_hash ON user_tokens (token_hash) WHERE NOT revoked;
CREATE INDEX idx_user_tokens_expires ON user_tokens (expires_at);
```

### user_quotas — 用户配额

```sql
CREATE TABLE user_quotas (
    user_id           UUID        PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    plan              TEXT        NOT NULL DEFAULT 'free',
    -- 'free', 'pro', 'enterprise', 'custom'

    -- Token limits (per calendar month, reset on 1st)
    monthly_token_limit   BIGINT  NOT NULL DEFAULT 1000000,
    monthly_tokens_used   BIGINT  NOT NULL DEFAULT 0,
    token_reset_at        TIMESTAMPTZ NOT NULL DEFAULT date_trunc('month', NOW()) + INTERVAL '1 month',

    -- Rate limits
    rpm_limit             INT     NOT NULL DEFAULT 60,
    -- requests per minute
    tpm_limit             INT     NOT NULL DEFAULT 100000,
    -- tokens per minute

    -- Storage limits
    memory_doc_limit      INT     NOT NULL DEFAULT 1000,
    memory_docs_used      INT     NOT NULL DEFAULT 0,

    -- Concurrent sandbox limit
    max_concurrent_sandboxes INT  NOT NULL DEFAULT 2,

    updated_at            TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TRIGGER update_user_quotas_updated_at
    BEFORE UPDATE ON user_quotas
    FOR EACH ROW
    EXECUTE FUNCTION update_updated_at_column();
```

### ai_gateway_logs — LLM 调用审计日志

```sql
CREATE TABLE ai_gateway_logs (
    id              UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id         UUID        NOT NULL REFERENCES users(id),
    conversation_id UUID,
    -- nullable: some calls may not be tied to a conversation

    -- Request metadata
    provider        TEXT        NOT NULL,
    -- 'openai', 'anthropic', 'gemini', etc.
    model           TEXT        NOT NULL,
    request_type    TEXT        NOT NULL DEFAULT 'chat',
    -- 'chat', 'embedding', 'image', 'transcription'

    -- Token accounting
    input_tokens    INT         NOT NULL DEFAULT 0,
    output_tokens   INT         NOT NULL DEFAULT 0,
    total_tokens    INT         GENERATED ALWAYS AS (input_tokens + output_tokens) STORED,
    estimated_cost  NUMERIC(12,6) NOT NULL DEFAULT 0,
    -- USD

    -- Performance
    latency_ms      INT,
    status          TEXT        NOT NULL DEFAULT 'success',
    -- 'success', 'error', 'rate_limited', 'quota_exceeded'
    error_code      TEXT,

    -- Routing metadata
    route_reason    TEXT,
    -- 'primary', 'fallback', 'ab_test_group_a', etc.
    cache_hit       BOOLEAN     NOT NULL DEFAULT false,

    -- Source identification
    sandbox_id      UUID,
    -- which sandbox pod made the request

    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_ai_gateway_logs_user ON ai_gateway_logs (user_id);
CREATE INDEX idx_ai_gateway_logs_created ON ai_gateway_logs (created_at DESC);
CREATE INDEX idx_ai_gateway_logs_provider ON ai_gateway_logs (provider, model);
CREATE INDEX idx_ai_gateway_logs_conversation ON ai_gateway_logs (conversation_id)
    WHERE conversation_id IS NOT NULL;
CREATE INDEX idx_ai_gateway_logs_status ON ai_gateway_logs (status)
    WHERE status != 'success';
```

### ai_usage_daily — 每日用量汇总

```sql
CREATE TABLE ai_usage_daily (
    user_id     UUID    NOT NULL REFERENCES users(id),
    date        DATE    NOT NULL,
    provider    TEXT    NOT NULL,
    model       TEXT    NOT NULL,

    request_count   INT         NOT NULL DEFAULT 0,
    input_tokens    BIGINT      NOT NULL DEFAULT 0,
    output_tokens   BIGINT      NOT NULL DEFAULT 0,
    total_cost      NUMERIC(12,6) NOT NULL DEFAULT 0,
    error_count     INT         NOT NULL DEFAULT 0,

    PRIMARY KEY (user_id, date, provider, model)
);

CREATE INDEX idx_ai_usage_daily_user_date ON ai_usage_daily (user_id, date DESC);
```

### sandbox_instances — 活跃容器实例

```sql
CREATE TABLE sandbox_instances (
    id              UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id         UUID        NOT NULL REFERENCES users(id),
    container_id    TEXT        NOT NULL,
    -- Docker container ID or K8s pod name
    status          TEXT        NOT NULL DEFAULT 'creating',
    -- 'creating', 'ready', 'busy', 'stopping', 'stopped', 'error'
    host_node       TEXT,
    -- K8s node name or Docker host

    -- Resource allocation
    cpu_limit       TEXT        NOT NULL DEFAULT '1',
    memory_limit    TEXT        NOT NULL DEFAULT '512Mi',
    timeout_secs    INT         NOT NULL DEFAULT 300,

    -- Session tracking
    current_job_id  UUID,
    last_activity   TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    idle_since      TIMESTAMPTZ,

    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    stopped_at      TIMESTAMPTZ
);

CREATE INDEX idx_sandbox_instances_user ON sandbox_instances (user_id);
CREATE INDEX idx_sandbox_instances_status ON sandbox_instances (status)
    WHERE status IN ('ready', 'busy', 'creating');
CREATE INDEX idx_sandbox_instances_idle ON sandbox_instances (idle_since)
    WHERE status = 'ready' AND idle_since IS NOT NULL;
```

### skill_registry — 已注册 Skill

```sql
CREATE TABLE skill_registry (
    id              UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    name            TEXT        NOT NULL UNIQUE,
    version         TEXT        NOT NULL DEFAULT '1.0.0',
    description     TEXT        NOT NULL DEFAULT '',
    author          TEXT,

    -- Skill content (SKILL.md format)
    content         TEXT        NOT NULL,
    -- raw SKILL.md content

    -- Metadata
    tags            TEXT[]      NOT NULL DEFAULT '{}',
    category        TEXT,
    -- 'coding', 'writing', 'research', 'automation', etc.

    -- Access control
    visibility      TEXT        NOT NULL DEFAULT 'public',
    -- 'public', 'private', 'unlisted'
    approved        BOOLEAN     NOT NULL DEFAULT false,
    -- admin approval for global availability
    created_by      UUID        REFERENCES users(id),

    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_skill_registry_name ON skill_registry (name);
CREATE INDEX idx_skill_registry_tags ON skill_registry USING GIN (tags);
CREATE INDEX idx_skill_registry_approved ON skill_registry (approved)
    WHERE approved = true;

CREATE TRIGGER update_skill_registry_updated_at
    BEFORE UPDATE ON skill_registry
    FOR EACH ROW
    EXECUTE FUNCTION update_updated_at_column();
```

### mcp_server_registry — 已注册 MCP Server

```sql
CREATE TABLE mcp_server_registry (
    id              UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    name            TEXT        NOT NULL UNIQUE,
    description     TEXT        NOT NULL DEFAULT '',
    version         TEXT        NOT NULL DEFAULT '1.0.0',

    -- Connection config
    transport       TEXT        NOT NULL DEFAULT 'stdio',
    -- 'stdio', 'sse', 'streamable_http'
    command         TEXT,
    -- for stdio: command to run
    args            TEXT[],
    -- for stdio: command arguments
    url             TEXT,
    -- for sse/http: server URL
    env_vars        JSONB       NOT NULL DEFAULT '{}',
    -- environment variables (encrypted values)

    -- Tool manifest
    tools           JSONB       NOT NULL DEFAULT '[]',
    -- cached tool list from server

    -- Health
    health_status   TEXT        NOT NULL DEFAULT 'unknown',
    -- 'healthy', 'unhealthy', 'unknown'
    last_health_check TIMESTAMPTZ,

    -- Access control
    visibility      TEXT        NOT NULL DEFAULT 'public',
    approved        BOOLEAN     NOT NULL DEFAULT false,
    created_by      UUID        REFERENCES users(id),

    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_mcp_server_registry_name ON mcp_server_registry (name);
CREATE INDEX idx_mcp_server_registry_approved ON mcp_server_registry (approved)
    WHERE approved = true;

CREATE TRIGGER update_mcp_server_registry_updated_at
    BEFORE UPDATE ON mcp_server_registry
    FOR EACH ROW
    EXECUTE FUNCTION update_updated_at_column();
```

### user_skill_preferences — 用户启用的 Skill/MCP

```sql
CREATE TABLE user_skill_preferences (
    user_id     UUID    NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    item_type   TEXT    NOT NULL,
    -- 'skill', 'mcp_server'
    item_id     UUID    NOT NULL,
    -- references skill_registry.id or mcp_server_registry.id
    enabled     BOOLEAN NOT NULL DEFAULT true,
    config      JSONB   NOT NULL DEFAULT '{}',
    -- user-specific config overrides
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),

    PRIMARY KEY (user_id, item_type, item_id)
);

CREATE INDEX idx_user_skill_prefs_user ON user_skill_preferences (user_id);
```

---

## 现有表改造

### conversations — 添加 tenant_id

```sql
-- conversations 已有 user_id 列，但值通常是 channel-specific ID。
-- 添加 tenant_id 指向 users.id 以实现统一租户隔离。
ALTER TABLE conversations
    ADD COLUMN IF NOT EXISTS tenant_id UUID REFERENCES users(id);

CREATE INDEX IF NOT EXISTS idx_conversations_tenant
    ON conversations (tenant_id);

-- 添加 title 列用于前端显示
ALTER TABLE conversations
    ADD COLUMN IF NOT EXISTS title TEXT;

-- 添加 archived 标记
ALTER TABLE conversations
    ADD COLUMN IF NOT EXISTS archived BOOLEAN NOT NULL DEFAULT false;
```

### agent_jobs — 添加 tenant_id 和 sandbox 关联

```sql
ALTER TABLE agent_jobs
    ADD COLUMN IF NOT EXISTS tenant_id UUID REFERENCES users(id);

ALTER TABLE agent_jobs
    ADD COLUMN IF NOT EXISTS sandbox_instance_id UUID REFERENCES sandbox_instances(id);

CREATE INDEX IF NOT EXISTS idx_agent_jobs_tenant
    ON agent_jobs (tenant_id);
```

### llm_calls — 关联 AI Gateway

```sql
ALTER TABLE llm_calls
    ADD COLUMN IF NOT EXISTS tenant_id UUID REFERENCES users(id);

ALTER TABLE llm_calls
    ADD COLUMN IF NOT EXISTS gateway_log_id UUID REFERENCES ai_gateway_logs(id);

CREATE INDEX IF NOT EXISTS idx_llm_calls_tenant
    ON llm_calls (tenant_id);
```

### settings — 确认已按 user_id 隔离

```sql
-- settings 表已有 (user_id, key) 主键，天然支持多租户。
-- 仅需确保新用户的 user_id 使用 users.id::text 而非 'default'。
-- 无 schema 变更需要。
```

### memory_documents — 确认已按 user_id 隔离

```sql
-- memory_documents 已有 user_id 列和 unique_path_per_user 约束。
-- 添加 tenant_id 外键以支持 JOIN 查询。
ALTER TABLE memory_documents
    ADD COLUMN IF NOT EXISTS tenant_id UUID REFERENCES users(id);

CREATE INDEX IF NOT EXISTS idx_memory_documents_tenant
    ON memory_documents (tenant_id);
```

### routines — 确认已按 user_id 隔离

```sql
-- routines 已有 user_id 列和 UNIQUE(user_id, name) 约束。
-- 添加 tenant_id 外键。
ALTER TABLE routines
    ADD COLUMN IF NOT EXISTS tenant_id UUID REFERENCES users(id);

CREATE INDEX IF NOT EXISTS idx_routines_tenant
    ON routines (tenant_id);
```

---

## 辅助函数

### 月度配额重置

```sql
CREATE OR REPLACE FUNCTION reset_monthly_quotas()
RETURNS void AS $$
BEGIN
    UPDATE user_quotas
    SET monthly_tokens_used = 0,
        token_reset_at = date_trunc('month', NOW()) + INTERVAL '1 month',
        updated_at = NOW()
    WHERE token_reset_at <= NOW();
END;
$$ LANGUAGE plpgsql;
```

### 用量汇总更新 (由 AI Gateway 调用)

```sql
CREATE OR REPLACE FUNCTION record_ai_usage(
    p_user_id UUID,
    p_provider TEXT,
    p_model TEXT,
    p_input_tokens INT,
    p_output_tokens INT,
    p_cost NUMERIC
) RETURNS void AS $$
BEGIN
    INSERT INTO ai_usage_daily (user_id, date, provider, model, request_count, input_tokens, output_tokens, total_cost)
    VALUES (p_user_id, CURRENT_DATE, p_provider, p_model, 1, p_input_tokens, p_output_tokens, p_cost)
    ON CONFLICT (user_id, date, provider, model)
    DO UPDATE SET
        request_count = ai_usage_daily.request_count + 1,
        input_tokens = ai_usage_daily.input_tokens + EXCLUDED.input_tokens,
        output_tokens = ai_usage_daily.output_tokens + EXCLUDED.output_tokens,
        total_cost = ai_usage_daily.total_cost + EXCLUDED.total_cost;

    -- Update monthly quota counter
    UPDATE user_quotas
    SET monthly_tokens_used = monthly_tokens_used + p_input_tokens + p_output_tokens,
        updated_at = NOW()
    WHERE user_id = p_user_id;
END;
$$ LANGUAGE plpgsql;
```

---

## 数据迁移策略

### 从 IronClaw 单用户迁移到 SteelClaw 多租户

1. **创建 admin 用户**: 将 IronClaw 的 `owner_id` 映射为 SteelClaw 的第一个 admin 用户
2. **回填 tenant_id**: 现有数据的 `tenant_id` 设为 admin 用户的 UUID
3. **保留兼容**: `user_id = 'default'` 的旧数据通过视图映射到 admin 用户

```sql
-- 迁移脚本示例 (在 V14 migration 中执行)
DO $$
DECLARE
    admin_id UUID;
BEGIN
    -- 创建默认 admin 用户 (密码需在应用层设置)
    INSERT INTO users (id, email, display_name, password_hash, role, email_verified)
    VALUES (gen_random_uuid(), 'admin@steelclaw.local', 'Admin', 'PLACEHOLDER', 'admin', true)
    RETURNING id INTO admin_id;

    -- 创建配额
    INSERT INTO user_quotas (user_id, plan, monthly_token_limit)
    VALUES (admin_id, 'enterprise', 999999999);

    -- 回填 tenant_id
    UPDATE conversations SET tenant_id = admin_id WHERE tenant_id IS NULL;
    UPDATE agent_jobs SET tenant_id = admin_id WHERE tenant_id IS NULL;
    UPDATE memory_documents SET tenant_id = admin_id WHERE tenant_id IS NULL;
    UPDATE routines SET tenant_id = admin_id WHERE tenant_id IS NULL;
    UPDATE llm_calls SET tenant_id = admin_id WHERE tenant_id IS NULL;
END $$;
```

---

## ER 关系图

```
users 1──* user_tokens
users 1──1 user_quotas
users 1──* conversations (via tenant_id)
users 1──* agent_jobs (via tenant_id)
users 1──* memory_documents (via tenant_id)
users 1──* routines (via tenant_id)
users 1──* ai_gateway_logs
users 1──* sandbox_instances
users 1──* user_skill_preferences

conversations 1──* conversation_messages
conversations 1──* agent_jobs
agent_jobs 1──* job_actions

ai_gateway_logs *──1 conversations (optional)
ai_usage_daily: materialized daily rollup of ai_gateway_logs

skill_registry 1──* user_skill_preferences
mcp_server_registry 1──* user_skill_preferences

sandbox_instances *──1 users
sandbox_instances 1──* agent_jobs (via sandbox_instance_id)
```
