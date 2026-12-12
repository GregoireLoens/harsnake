use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

#[derive(Debug, Clone)]
pub struct ToolResult {
    pub tool_call_id: String,
    pub content: String,
    pub is_error: bool,
}

#[derive(Debug, Clone)]
pub struct Message {
    pub role: Role,
    pub text: String,
    pub thinking: String,
    pub thinking_signature: Option<String>,
    pub provider_items: Vec<Value>,
    pub tool_calls: Vec<ToolCall>,
    pub tool_call_id: Option<String>,
    pub tool_result: Option<ToolResult>,
}

impl Message {
    pub fn system(text: impl Into<String>) -> Self {
        Self {
            role: Role::System,
            text: text.into(),
            thinking: String::new(),
            thinking_signature: None,
            provider_items: Vec::new(),
            tool_calls: Vec::new(),
            tool_call_id: None,
            tool_result: None,
        }
    }

    pub fn user(text: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            text: text.into(),
            thinking: String::new(),
            thinking_signature: None,
            provider_items: Vec::new(),
            tool_calls: Vec::new(),
            tool_call_id: None,
            tool_result: None,
        }
    }

    pub fn assistant(
        text: impl Into<String>,
        thinking: impl Into<String>,
        tool_calls: Vec<ToolCall>,
    ) -> Self {
        Self {
            role: Role::Assistant,
            text: text.into(),
            thinking: thinking.into(),
            thinking_signature: None,
            provider_items: Vec::new(),
            tool_calls,
            tool_call_id: None,
            tool_result: None,
        }
    }

    pub fn assistant_with_state(
        text: impl Into<String>,
        thinking: impl Into<String>,
        thinking_signature: Option<String>,
        provider_items: Vec<Value>,
        tool_calls: Vec<ToolCall>,
    ) -> Self {
        Self {
            role: Role::Assistant,
            text: text.into(),
            thinking: thinking.into(),
            thinking_signature,
            provider_items,
            tool_calls,
            tool_call_id: None,
            tool_result: None,
        }
    }

    pub fn tool(result: ToolResult) -> Self {
        Self {
            role: Role::Tool,
            text: result.content.clone(),
            thinking: String::new(),
            thinking_signature: None,
            provider_items: Vec::new(),
            tool_calls: Vec::new(),
            tool_call_id: Some(result.tool_call_id.clone()),
            tool_result: Some(result),
        }
    }

    pub fn estimate_tokens(&self) -> u64 {
        let chars = self.text.len()
            + self.thinking.len()
            + self
                .thinking_signature
                .as_ref()
                .map(String::len)
                .unwrap_or(0)
            + self
                .provider_items
                .iter()
                .map(|item| item.to_string().len())
                .sum::<usize>()
            + self
                .tool_calls
                .iter()
                .map(|c| c.name.len() + c.arguments.to_string().len())
                .sum::<usize>()
            + self
                .tool_result
                .as_ref()
                .map(|r| r.content.len())
                .unwrap_or(0);
        (chars as u64 / 4).max(1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    EndTurn,
    MaxTurnRequests,
    MaxTokens,
    Cancelled,
    Refusal,
    Error,
}

impl StopReason {
    pub fn as_str(self) -> &'static str {
        match self {
            StopReason::EndTurn => "end_turn",
            StopReason::MaxTurnRequests => "max_turn_requests",
            StopReason::MaxTokens => "max_tokens",
            StopReason::Cancelled => "cancelled",
            StopReason::Refusal => "refusal",
            StopReason::Error => "error",
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
    pub total: u64,
}

impl Usage {
    pub fn add(&mut self, other: Usage) {
        self.input += other.input;
        self.output += other.output;
        self.total += other.total;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinishReason {
    Stop,
    Length,
    ToolCalls,
    ContentFilter,
    Refusal,
    Error,
}
