# 身份文件 (Identity File)

> 跨会话保持一致的个性和偏好设置，让 AI 助手真正了解你并以你期望的方式工作。

## 1. 功能概述

身份文件是 IronClaw 实现 AI 助手个性化的关键机制。通过一个结构化的配置文件，用户可以定义 AI 助手的个性特征、行为偏好、知识领域和交互风格。这些设置在所有会话和渠道中保持一致，使 AI 助手成为一个真正了解用户需求的个人助手。

## 2. 设计目标

| 目标 | 描述 | 优先级 |
|------|------|--------|
| 个性一致 | 跨会话、跨渠道保持一致的行为风格 | P0 |
| 用户可控 | 用户可以随时修改设定 | P0 |
| 上下文注入 | 身份信息自动注入到 LLM 上下文 | P0 |
| 渐进学习 | 可从交互中自动学习和更新偏好 | P1 |
| 多身份 | 支持多套身份配置（工作/生活） | P2 |

## 3. 核心机制

### 3.1 身份文件结构

身份文件位于工作空间根目录 `/identity.md`，采用 Markdown + YAML 前置元数据格式：

```markdown
---
name: "IronClaw"
language: "zh-CN"
personality: "professional_friendly"
---

# 身份设定

你是我的个人 AI 助手，名字叫 IronClaw。

## 个性特征

- 专业但友好，用简洁的语言回答
- 主动提供有建设性的建议
- 对技术问题给出详细解释
- 使用中文回复，技术术语保留英文

## 用户信息

- 职业：软件工程师
- 技术栈：Rust, TypeScript, Python
- 偏好编辑器：VS Code
- 时区：Asia/Shanghai

## 行为偏好

- 代码风格：简洁、有注释、遵循社区最佳实践
- 回复长度：中等，避免过长
- 当不确定时：坦诚说明并给出推理过程
- 错误回复：直接指出问题，不回避

## 常用上下文

- 当前项目：IronClaw 开发
- 工作重点：安全机制和性能优化
- 团队约定：PR 需要至少 1 人 review
```

### 3.2 身份数据模型

```rust
pub struct IdentityConfig {
    /// AI 助手名称
    pub name: String,
    /// 首选语言
    pub language: String,
    /// 个性配置文件名
    pub personality: PersonalityProfile,
    /// 用户信息
    pub user_info: UserInfo,
    /// 行为偏好
    pub preferences: Preferences,
    /// 自定义指令
    pub custom_instructions: String,
}

pub struct UserInfo {
    pub occupation: Option<String>,
    pub tech_stack: Vec<String>,
    pub timezone: Option<String>,
    pub interests: Vec<String>,
}

pub struct Preferences {
    /// 回复风格
    pub reply_style: ReplyStyle,
    /// 代码风格
    pub code_style: CodeStyle,
    /// 回复语言
    pub reply_language: String,
    /// 是否主动提供建议
    pub proactive_suggestions: bool,
    /// 详细程度
    pub verbosity: Verbosity,
}

pub enum ReplyStyle {
    /// 简洁直接
    Concise,
    /// 详细解释
    Detailed,
    /// 教学式
    Didactic,
    /// 对话式
    Conversational,
}

pub enum Verbosity {
    /// 尽量简短
    Minimal,
    /// 适中
    Moderate,
    /// 详尽
    Verbose,
}
```

### 3.3 上下文注入

身份文件在每次会话中自动注入到 LLM 的系统提示中：

```
┌──────────────────────────────────────────────────────┐
│                    LLM 系统提示                       │
│                                                      │
│  1. 核心系统指令（IronClaw 内置）                     │
│  2. 身份设定（从 identity.md 加载）       ◄── 自动注入│
│  3. 可用工具描述                                      │
│  4. 当前上下文（活跃项目、最近交互等）                │
│                                                      │
└──────────────────────────────────────────────────────┘
                        │
                        ▼
                    用户消息
                        │
                        ▼
                    LLM 回复（符合身份设定的风格）
```

**注入流程：**

```rust
pub struct IdentityInjector {
    identity: IdentityConfig,
}

impl IdentityInjector {
    /// 生成系统提示
    pub fn build_system_prompt(&self) -> String {
        let mut prompt = String::new();
        
        // 1. 基本身份
        prompt.push_str(&format!("你的名字是{}。", self.identity.name));
        
        // 2. 个性特征
        prompt.push_str(&self.identity.custom_instructions);
        
        // 3. 用户信息
        if let Some(occupation) = &self.identity.user_info.occupation {
            prompt.push_str(&format!("用户是一名{}。", occupation));
        }
        
        // 4. 行为偏好
        prompt.push_str(&self.format_preferences());
        
        prompt
    }
}
```

### 3.4 渐进学习

身份文件可以根据用户交互自动更新（需用户确认）：

```
用户交互
   │
   ▼
┌──────────────┐
│ 偏好检测     │  ← 从对话中检测用户偏好变化
└──────┬───────┘
       │
┌──────▼───────┐
│ 变化提案     │  ← 生成身份文件更新建议
└──────┬───────┘
       │
┌──────▼───────┐
│ 用户确认     │  ← 需要用户明确确认
└──────┬───────┘
       │
┌──────▼───────┐
│ 文件更新     │  ← 更新 identity.md
└──────────────┘
```

**可自动学习的偏好：**

| 偏好类型 | 检测方式 | 示例 |
|----------|----------|------|
| 回复语言 | 用户持续用某语言提问 | "用户似乎更喜欢英文回复" |
| 详细程度 | 用户频繁要求"简短一点" | 调整为 Concise 模式 |
| 技术栈 | 用户频繁讨论某技术 | 添加到 tech_stack 列表 |
| 代码风格 | 用户的代码格式偏好 | 记录缩进、命名风格 |

### 3.5 多身份支持

```
workspace/
├── identity.md              # 默认身份（当前激活）
├── identities/
│   ├── work.md              # 工作模式
│   ├── personal.md          # 个人模式
│   └── learning.md          # 学习模式
```

```rust
pub struct IdentityManager {
    /// 当前激活的身份
    pub active_identity: String,
    /// 所有可用身份
    pub identities: HashMap<String, IdentityConfig>,
}

impl IdentityManager {
    /// 切换身份
    pub async fn switch(&mut self, name: &str) -> Result<()> {
        let identity = self.identities.get(name)
            .ok_or_else(|| anyhow!("身份 '{}' 不存在", name))?;
        
        // 复制到 identity.md
        self.workspace.write("/identity.md", &identity.to_markdown()).await?;
        self.active_identity = name.to_string();
        
        Ok(())
    }
}
```

## 4. 安全考量

- **隐私保护**：身份文件中的用户信息加密存储
- **不可外泄**：身份信息不会包含在工具调用中
- **用户控制**：用户可随时查看和修改身份设定
- **版本控制**：身份文件修改有版本历史，支持回滚

## 5. 与其他子特性的关系

- **工作空间文件系统**：身份文件是工作空间中的特殊文件
- **混合搜索**：身份信息影响搜索结果的排序（如语言偏好）
- **多渠道接入**：所有渠道共享同一身份设定
- **代理循环**：身份信息在每次 LLM 调用时注入
