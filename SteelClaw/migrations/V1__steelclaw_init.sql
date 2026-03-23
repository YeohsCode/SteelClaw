-- SteelClaw: initial schema for multi-tenant AI agent platform (PostgreSQL)
-- UUID defaults use gen_random_uuid(); pgvector is attempted but optional (no vector columns in this migration).

-- -----------------------------------------------------------------------------
-- Optional extension: pgvector (install when available; safe to skip on hosts without it)
-- -----------------------------------------------------------------------------
DO $$
BEGIN
  CREATE EXTENSION IF NOT EXISTS vector;
EXCEPTION
  WHEN OTHERS THEN
    RAISE NOTICE 'SteelClaw: pgvector extension not available (skipped): %', SQLERRM;
END;
$$;

-- -----------------------------------------------------------------------------
-- Core: users and authentication
-- -----------------------------------------------------------------------------
CREATE TABLE users (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  email TEXT NOT NULL UNIQUE,
  display_name TEXT NOT NULL DEFAULT '',
  password_hash TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'active'
    CHECK (status IN ('active', 'suspended', 'pending_verification')),
  role TEXT NOT NULL DEFAULT 'user'
    CHECK (role IN ('user', 'admin')),
  email_verified BOOLEAN NOT NULL DEFAULT false,
  last_login_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

COMMENT ON TABLE users IS 'Platform user accounts; status and role constrain auth and admin access.';

CREATE TABLE user_tokens (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id UUID NOT NULL REFERENCES users (id) ON DELETE CASCADE,
  token_hash TEXT NOT NULL UNIQUE, -- SHA-256 hex digest of refresh token material
  device_info TEXT,
  expires_at TIMESTAMPTZ NOT NULL,
  revoked BOOLEAN NOT NULL DEFAULT false,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

COMMENT ON TABLE user_tokens IS 'Opaque refresh tokens; only hashes are stored.';

CREATE TABLE user_quotas (
  user_id UUID PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
  plan TEXT NOT NULL DEFAULT 'free',
  monthly_token_limit BIGINT NOT NULL DEFAULT 1000000,
  monthly_tokens_used BIGINT NOT NULL DEFAULT 0,
  token_reset_at TIMESTAMPTZ NOT NULL DEFAULT (date_trunc('month', NOW()) + INTERVAL '1 month'),
  rpm_limit INT NOT NULL DEFAULT 60,
  tpm_limit INT NOT NULL DEFAULT 100000,
  memory_doc_limit INT NOT NULL DEFAULT 1000,
  memory_docs_used INT NOT NULL DEFAULT 0,
  max_concurrent_sandboxes INT NOT NULL DEFAULT 2,
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

COMMENT ON TABLE user_quotas IS 'Per-user limits and counters; tokens roll over on token_reset_at via reset_monthly_quotas().';

-- -----------------------------------------------------------------------------
-- Conversations and messages
-- -----------------------------------------------------------------------------
CREATE TABLE conversations (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id UUID NOT NULL REFERENCES users (id) ON DELETE CASCADE,
  title TEXT,
  model TEXT,
  system_prompt TEXT,
  archived BOOLEAN NOT NULL DEFAULT false,
  last_activity TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

COMMENT ON TABLE conversations IS 'Chat threads scoped to a user.';

CREATE TABLE conversation_messages (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  conversation_id UUID NOT NULL REFERENCES conversations (id) ON DELETE CASCADE,
  role TEXT NOT NULL
    CHECK (role IN ('user', 'assistant', 'system', 'tool')),
  content TEXT NOT NULL,
  metadata JSONB NOT NULL DEFAULT '{}',
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

COMMENT ON TABLE conversation_messages IS 'Ordered message history; metadata holds tool calls, citations, etc.';

-- -----------------------------------------------------------------------------
-- AI gateway audit and daily rollup
-- -----------------------------------------------------------------------------
CREATE TABLE ai_gateway_logs (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id UUID NOT NULL REFERENCES users (id) ON DELETE CASCADE,
  conversation_id UUID REFERENCES conversations (id) ON DELETE SET NULL,
  provider TEXT NOT NULL,
  model TEXT NOT NULL,
  request_type TEXT NOT NULL DEFAULT 'chat',
  input_tokens INT NOT NULL DEFAULT 0,
  output_tokens INT NOT NULL DEFAULT 0,
  total_tokens INT GENERATED ALWAYS AS (input_tokens + output_tokens) STORED,
  estimated_cost NUMERIC(12, 6) NOT NULL DEFAULT 0,
  latency_ms INT,
  status TEXT NOT NULL DEFAULT 'success',
  error_code TEXT,
  route_reason TEXT,
  cache_hit BOOLEAN NOT NULL DEFAULT false,
  sandbox_id UUID,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

COMMENT ON TABLE ai_gateway_logs IS 'Append-only LLM call audit trail for billing and debugging.';

CREATE TABLE ai_usage_daily (
  user_id UUID NOT NULL REFERENCES users (id),
  date DATE NOT NULL,
  provider TEXT NOT NULL,
  model TEXT NOT NULL,
  request_count INT NOT NULL DEFAULT 0,
  input_tokens BIGINT NOT NULL DEFAULT 0,
  output_tokens BIGINT NOT NULL DEFAULT 0,
  total_cost NUMERIC(12, 6) NOT NULL DEFAULT 0,
  error_count INT NOT NULL DEFAULT 0,
  PRIMARY KEY (user_id, date, provider, model)
);

COMMENT ON TABLE ai_usage_daily IS 'Aggregated usage per user, day, provider, and model.';

-- -----------------------------------------------------------------------------
-- Sandboxes
-- -----------------------------------------------------------------------------
CREATE TABLE sandbox_instances (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id UUID NOT NULL REFERENCES users (id),
  container_id TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'creating',
  host_node TEXT,
  cpu_limit TEXT NOT NULL DEFAULT '1',
  memory_limit TEXT NOT NULL DEFAULT '512Mi',
  timeout_secs INT NOT NULL DEFAULT 300,
  current_job_id UUID,
  last_activity TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  idle_since TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  stopped_at TIMESTAMPTZ
);

COMMENT ON TABLE sandbox_instances IS 'Running or historical sandbox containers keyed by orchestrator container_id.';

-- -----------------------------------------------------------------------------
-- Skills and MCP registry
-- -----------------------------------------------------------------------------
CREATE TABLE skill_registry (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  name TEXT NOT NULL UNIQUE,
  version TEXT NOT NULL DEFAULT '1.0.0',
  description TEXT NOT NULL DEFAULT '',
  author TEXT,
  content TEXT NOT NULL,
  tags TEXT[] NOT NULL DEFAULT '{}',
  category TEXT,
  visibility TEXT NOT NULL DEFAULT 'public',
  approved BOOLEAN NOT NULL DEFAULT false,
  created_by UUID REFERENCES users (id) ON DELETE SET NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

COMMENT ON TABLE skill_registry IS 'First-party and user-submitted agent skills (prompt/tool definitions).';

CREATE TABLE mcp_server_registry (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  name TEXT NOT NULL UNIQUE,
  description TEXT NOT NULL DEFAULT '',
  version TEXT NOT NULL DEFAULT '1.0.0',
  transport TEXT NOT NULL DEFAULT 'stdio',
  command TEXT,
  args TEXT[],
  url TEXT,
  env_vars JSONB NOT NULL DEFAULT '{}',
  tools JSONB NOT NULL DEFAULT '[]',
  health_status TEXT NOT NULL DEFAULT 'unknown',
  last_health_check TIMESTAMPTZ,
  visibility TEXT NOT NULL DEFAULT 'public',
  approved BOOLEAN NOT NULL DEFAULT false,
  created_by UUID REFERENCES users (id) ON DELETE SET NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

COMMENT ON TABLE mcp_server_registry IS 'Discoverable MCP server definitions (stdio, HTTP, etc.).';

CREATE TABLE user_skill_preferences (
  user_id UUID NOT NULL REFERENCES users (id) ON DELETE CASCADE,
  item_type TEXT NOT NULL
    CHECK (item_type IN ('skill', 'mcp_server')),
  item_id UUID NOT NULL,
  enabled BOOLEAN NOT NULL DEFAULT true,
  config JSONB NOT NULL DEFAULT '{}',
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  PRIMARY KEY (user_id, item_type, item_id)
);

COMMENT ON TABLE user_skill_preferences IS 'Per-user enablement and config for skills and MCP servers (item_id references skill_registry.id or mcp_server_registry.id).';

-- -----------------------------------------------------------------------------
-- Memory workspace (full documents + searchable chunks)
-- -----------------------------------------------------------------------------
CREATE TABLE memory_documents (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id UUID NOT NULL REFERENCES users (id) ON DELETE CASCADE,
  path TEXT NOT NULL,
  content TEXT NOT NULL,
  metadata JSONB NOT NULL DEFAULT '{}',
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  UNIQUE (user_id, path)
);

COMMENT ON TABLE memory_documents IS 'User-scoped memory files; path is unique per user.';

CREATE TABLE memory_chunks (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  document_id UUID NOT NULL REFERENCES memory_documents (id) ON DELETE CASCADE,
  chunk_index INT NOT NULL,
  content TEXT NOT NULL,
  content_tsv TSVECTOR GENERATED ALWAYS AS (to_tsvector('english', content)) STORED,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  UNIQUE (document_id, chunk_index)
);

COMMENT ON TABLE memory_chunks IS 'Searchable slices of memory_documents; FTS via content_tsv.';

-- -----------------------------------------------------------------------------
-- updated_at trigger helper
-- -----------------------------------------------------------------------------
CREATE OR REPLACE FUNCTION update_updated_at_column()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
  NEW.updated_at := NOW();
  RETURN NEW;
END;
$$;

COMMENT ON FUNCTION update_updated_at_column() IS 'Sets NEW.updated_at to NOW() on row UPDATE.';

CREATE TRIGGER trg_users_updated_at
  BEFORE UPDATE ON users
  FOR EACH ROW
  EXECUTE PROCEDURE update_updated_at_column();

CREATE TRIGGER trg_user_quotas_updated_at
  BEFORE UPDATE ON user_quotas
  FOR EACH ROW
  EXECUTE PROCEDURE update_updated_at_column();

CREATE TRIGGER trg_skill_registry_updated_at
  BEFORE UPDATE ON skill_registry
  FOR EACH ROW
  EXECUTE PROCEDURE update_updated_at_column();

CREATE TRIGGER trg_mcp_server_registry_updated_at
  BEFORE UPDATE ON mcp_server_registry
  FOR EACH ROW
  EXECUTE PROCEDURE update_updated_at_column();

CREATE TRIGGER trg_memory_documents_updated_at
  BEFORE UPDATE ON memory_documents
  FOR EACH ROW
  EXECUTE PROCEDURE update_updated_at_column();

-- -----------------------------------------------------------------------------
-- Usage recording: rollup + quota counters
-- -----------------------------------------------------------------------------
CREATE OR REPLACE FUNCTION record_ai_usage(
  p_user_id UUID,
  p_date DATE,
  p_provider TEXT,
  p_model TEXT,
  p_input_tokens BIGINT,
  p_output_tokens BIGINT,
  p_cost NUMERIC,
  p_is_error BOOLEAN DEFAULT false
)
RETURNS VOID
LANGUAGE plpgsql
AS $$
DECLARE
  v_delta BIGINT;
BEGIN
  v_delta := COALESCE(p_input_tokens, 0) + COALESCE(p_output_tokens, 0);

  INSERT INTO ai_usage_daily AS d (
    user_id,
    date,
    provider,
    model,
    request_count,
    input_tokens,
    output_tokens,
    total_cost,
    error_count
  )
  VALUES (
    p_user_id,
    p_date,
    p_provider,
    p_model,
    1,
    COALESCE(p_input_tokens, 0),
    COALESCE(p_output_tokens, 0),
    COALESCE(p_cost, 0),
    CASE WHEN p_is_error THEN 1 ELSE 0 END
  )
  ON CONFLICT (user_id, date, provider, model) DO UPDATE SET
    request_count = d.request_count + 1,
    input_tokens = d.input_tokens + EXCLUDED.input_tokens,
    output_tokens = d.output_tokens + EXCLUDED.output_tokens,
    total_cost = d.total_cost + EXCLUDED.total_cost,
    error_count = d.error_count + EXCLUDED.error_count;

  UPDATE user_quotas q
  SET
    monthly_tokens_used = q.monthly_tokens_used + v_delta,
    updated_at = NOW()
  WHERE q.user_id = p_user_id;
END;
$$;

COMMENT ON FUNCTION record_ai_usage(UUID, DATE, TEXT, TEXT, BIGINT, BIGINT, NUMERIC, BOOLEAN) IS
  'Upserts a row in ai_usage_daily for the bucket and increments user_quotas.monthly_tokens_used.';

-- -----------------------------------------------------------------------------
-- Monthly token quota reset (call from scheduler)
-- -----------------------------------------------------------------------------
CREATE OR REPLACE FUNCTION reset_monthly_quotas()
RETURNS INT
LANGUAGE plpgsql
AS $$
DECLARE
  v_count INT;
BEGIN
  UPDATE user_quotas q
  SET
    monthly_tokens_used = 0,
    token_reset_at = date_trunc('month', NOW()) + INTERVAL '1 month',
    updated_at = NOW()
  WHERE q.token_reset_at <= NOW();

  GET DIAGNOSTICS v_count = ROW_COUNT;
  RETURN v_count;
END;
$$;

COMMENT ON FUNCTION reset_monthly_quotas() IS
  'Zeros monthly_tokens_used and advances token_reset_at for rows whose reset time has passed; returns rows updated.';

-- -----------------------------------------------------------------------------
-- Indexes: tenant scoping, filters, time-ordered reads
-- -----------------------------------------------------------------------------
CREATE INDEX idx_users_status ON users (status);
CREATE INDEX idx_users_created_at ON users (created_at DESC);

CREATE INDEX idx_user_tokens_user_id ON user_tokens (user_id);
CREATE INDEX idx_user_tokens_expires_at ON user_tokens (expires_at);
CREATE INDEX idx_user_tokens_user_active ON user_tokens (user_id, expires_at DESC)
  WHERE revoked = false;

CREATE INDEX idx_user_quotas_token_reset_at ON user_quotas (token_reset_at);

CREATE INDEX idx_conversations_user_id ON conversations (user_id);
CREATE INDEX idx_conversations_user_last_activity ON conversations (user_id, last_activity DESC)
  WHERE archived = false;
CREATE INDEX idx_conversations_created_at ON conversations (created_at DESC);

CREATE INDEX idx_conversation_messages_conversation_id ON conversation_messages (conversation_id);
CREATE INDEX idx_conversation_messages_created_at ON conversation_messages (conversation_id, created_at);

CREATE INDEX idx_ai_gateway_logs_user_id ON ai_gateway_logs (user_id);
CREATE INDEX idx_ai_gateway_logs_user_created_at ON ai_gateway_logs (user_id, created_at DESC);
CREATE INDEX idx_ai_gateway_logs_conversation_id ON ai_gateway_logs (conversation_id)
  WHERE conversation_id IS NOT NULL;
CREATE INDEX idx_ai_gateway_logs_status ON ai_gateway_logs (status);
CREATE INDEX idx_ai_gateway_logs_created_at ON ai_gateway_logs (created_at DESC);

CREATE INDEX idx_ai_usage_daily_user_date ON ai_usage_daily (user_id, date DESC);

CREATE INDEX idx_sandbox_instances_user_id ON sandbox_instances (user_id);
CREATE INDEX idx_sandbox_instances_status ON sandbox_instances (status);
CREATE INDEX idx_sandbox_instances_user_last_activity ON sandbox_instances (user_id, last_activity DESC);

CREATE INDEX idx_skill_registry_approved ON skill_registry (approved);
CREATE INDEX idx_skill_registry_created_by ON skill_registry (created_by)
  WHERE created_by IS NOT NULL;
CREATE INDEX idx_skill_registry_created_at ON skill_registry (created_at DESC);
CREATE INDEX idx_skill_registry_tags ON skill_registry USING GIN (tags);

CREATE INDEX idx_mcp_server_registry_approved ON mcp_server_registry (approved);
CREATE INDEX idx_mcp_server_registry_health ON mcp_server_registry (health_status);
CREATE INDEX idx_mcp_server_registry_created_by ON mcp_server_registry (created_by)
  WHERE created_by IS NOT NULL;
CREATE INDEX idx_mcp_server_registry_created_at ON mcp_server_registry (created_at DESC);

CREATE INDEX idx_user_skill_preferences_user_id ON user_skill_preferences (user_id);

CREATE INDEX idx_memory_documents_user_id ON memory_documents (user_id);
CREATE INDEX idx_memory_documents_user_path ON memory_documents (user_id, path);
CREATE INDEX idx_memory_documents_created_at ON memory_documents (created_at DESC);

CREATE INDEX idx_memory_chunks_document_id ON memory_chunks (document_id);
CREATE INDEX idx_memory_chunks_content_tsv ON memory_chunks USING GIN (content_tsv);
